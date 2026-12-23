//! A shell running in a pseudo terminal. Its output is read on a thread of
//! its own and parsed there into the grid of `alacritty_terminal`; the
//! interface draws the grid and is woken at most once until it has drawn.
//! The grid keeps a bounded history, and a slow interface slows the
//! reading, then the program: memory stays bounded whatever it prints.

use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::Processor;
use nexora_core::{AppError, ErrorCode};
use nexora_process::pty::Pty;

use crate::ring::Ring;
use crate::shells::Shell;

/// Bytes read from the terminal at a time.
const READ_CHUNK: usize = 32 << 10;
/// How long a closed terminal may take to end by itself before it is killed.
pub const GRACEFUL_CLOSE: Duration = Duration::from_secs(2);

/// The size of a terminal, in cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TermSize {
    /// Columns.
    pub cols: u16,
    /// Rows.
    pub rows: u16,
}

impl Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        usize::from(self.rows)
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.rows)
    }

    fn columns(&self) -> usize {
        usize::from(self.cols)
    }
}

/// Wakes the interface when there is something new to draw.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// What the session shares with the terminal grid.
#[derive(Clone)]
pub struct Listener {
    pending: Arc<AtomicBool>,
    waker: Arc<Mutex<Option<Waker>>>,
    input: Arc<Mutex<Option<File>>>,
    title: Arc<Mutex<String>>,
    bell: Arc<AtomicBool>,
}

impl std::fmt::Debug for Listener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listener").finish_non_exhaustive()
    }
}

impl Listener {
    fn wake(&self) {
        if !self.pending.swap(true, Ordering::AcqRel) {
            let waker = self.waker.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some(waker) = waker {
                waker();
            }
        }
    }

    fn write(&self, bytes: &[u8]) -> std::io::Result<()> {
        match self.input.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            Some(input) => input.write_all(bytes),
            None => Ok(()),
        }
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => self.wake(),
            // Answers of the terminal (cursor position, attributes…).
            Event::PtyWrite(text) => {
                let _ = self.write(text.as_bytes());
            }
            Event::Title(title) => {
                *self.title.lock().unwrap_or_else(PoisonError::into_inner) =
                    title.chars().take(200).collect();
                self.wake();
            }
            Event::ResetTitle => {
                self.title.lock().unwrap_or_else(PoisonError::into_inner).clear();
                self.wake();
            }
            Event::Bell => self.bell.store(true, Ordering::Release),
            // Programs never read nor write the clipboard by themselves.
            _ => {}
        }
    }
}

/// Where a session comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    /// The project it was opened from; empty otherwise.
    pub project_id: String,
    /// Its profile; empty without one.
    pub profile_id: String,
    /// The saved command it runs, if any.
    pub command_id: String,
    /// The shell runs a command given as an argument: the exit code is
    /// the one of the command.
    pub runs_command: bool,
}

/// A shell running in a pseudo terminal.
pub struct Session {
    /// Identifier.
    pub id: String,
    /// The shell.
    pub shell: Shell,
    /// The folder it started in.
    pub dir: PathBuf,
    /// When it started (Unix milliseconds).
    pub created_at: i64,
    /// Where it comes from.
    pub origin: Origin,
    name: Mutex<String>,
    term: Arc<FairMutex<Term<Listener>>>,
    listener: Listener,
    pty: Arc<Pty>,
    history: Arc<Mutex<Ring>>,
    exit: Arc<Mutex<Option<i32>>>,
    closed: AtomicBool,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("id", &self.id)
            .field("shell", &self.shell.id)
            .finish_non_exhaustive()
    }
}

/// What a session is started with.
#[derive(Debug)]
pub struct Start {
    /// Identifier.
    pub id: String,
    /// The shell.
    pub shell: Shell,
    /// The folder.
    pub dir: PathBuf,
    /// When (Unix milliseconds).
    pub created_at: i64,
    /// Where it comes from.
    pub origin: Origin,
    /// Its name; empty uses the title of the shell.
    pub name: String,
    /// Initial size.
    pub size: TermSize,
    /// Lines of history kept by the grid.
    pub scrollback_lines: usize,
    /// Bytes of output kept to restore the content.
    pub history_bytes: usize,
    /// Output shown before the shell's own (restoration).
    pub restored: Vec<u8>,
}

/// Ends what a program killed while it ran left on in the output restored: a
/// sequence cut, a synchronised update, the alternate screen, the mouse, the
/// focus, pasting and cursor modes, colours. Without it the wheel would go to
/// a program that is no longer there.
pub const RESTORED_RESET: &str = "\x1b\\\x1b[?2026l\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1004l\x1b[?2004l\x1b[?1l\x1b>\x1b7\x1b[r\x1b8\x1b[?7h\x1b[?25h\x1b[0m\x1b[J";

impl Session {
    /// Starts reading `pty`, then calls `on_exit` with the exit code.
    #[must_use]
    pub fn new(start: Start, pty: Pty, on_exit: impl FnOnce(&Arc<Self>, i32) + Send + 'static) -> Arc<Self> {
        let listener = Listener {
            pending: Arc::new(AtomicBool::new(false)),
            waker: Arc::new(Mutex::new(None)),
            input: Arc::new(Mutex::new(pty.take_input())),
            title: Arc::new(Mutex::new(String::new())),
            bell: Arc::new(AtomicBool::new(false)),
        };
        let config = Config {
            scrolling_history: start.scrollback_lines,
            ..Config::default()
        };
        let mut grid = Term::new(config, &start.size, listener.clone());
        let mut history = Ring::new(start.history_bytes);
        if !start.restored.is_empty() {
            Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new()
                .advance(&mut grid, &start.restored);
            history.write(&start.restored);
        }
        let term = Arc::new(FairMutex::new(grid));
        let output = pty.take_output();
        let session = Arc::new(Self {
            id: start.id,
            shell: start.shell,
            dir: start.dir,
            created_at: start.created_at,
            origin: start.origin,
            name: Mutex::new(start.name),
            term,
            listener,
            pty: Arc::new(pty),
            history: Arc::new(Mutex::new(history)),
            exit: Arc::new(Mutex::new(None)),
            closed: AtomicBool::new(false),
        });
        let reader = output.map(|output| {
            let s = session.clone();
            std::thread::Builder::new()
                .name("terminal-read".into())
                .spawn(move || s.read(output))
        });
        let s = session.clone();
        let _ = std::thread::Builder::new()
            .name("terminal-wait".into())
            .spawn(move || {
                let code = s.pty.wait();
                // The console is closed: the reader drains the last output.
                if let Some(Ok(reader)) = reader {
                    let _ = reader.join();
                }
                *s.exit.lock().unwrap_or_else(PoisonError::into_inner) = Some(code);
                tracing::info!(session = %s.id, exit_code = code, "terminal ended");
                on_exit(&s, code);
                s.listener.wake();
            });
        session
    }

    fn read(&self, mut output: File) {
        let mut parser: Processor = Processor::new();
        let mut buf = vec![0u8; READ_CHUNK];
        loop {
            let n = match output.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(n) => n,
            };
            let chunk = &buf[..n];
            self.history
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .write(chunk);
            {
                let mut term = self.term.lock();
                parser.advance(&mut *term, chunk);
            }
            self.listener.wake();
        }
    }

    /// The grid, locked by the interface to draw it.
    #[must_use]
    pub fn term(&self) -> &Arc<FairMutex<Term<Listener>>> {
        &self.term
    }

    /// The function that wakes the interface; replaces the previous one.
    pub fn set_waker(&self, waker: Option<Waker>) {
        *self.listener.waker.lock().unwrap_or_else(PoisonError::into_inner) = waker;
        self.listener.pending.store(false, Ordering::Release);
    }

    /// The interface has drawn: the next output wakes it again.
    pub fn drawn(&self) {
        self.listener.pending.store(false, Ordering::Release);
    }

    /// Whether the bell rang since the last call.
    pub fn take_bell(&self) -> bool {
        self.listener.bell.swap(false, Ordering::AcqRel)
    }

    /// The name given by the user, or else the title set by the shell.
    #[must_use]
    pub fn title(&self) -> String {
        let name = self.name.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if name.is_empty() {
            self.listener
                .title
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        } else {
            name
        }
    }

    /// The name given by the user (empty: none).
    #[must_use]
    pub fn name(&self) -> String {
        self.name.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Renames the session; empty goes back to the title of the shell.
    pub fn rename(&self, name: &str) {
        *self.name.lock().unwrap_or_else(PoisonError::into_inner) = name.trim().chars().take(100).collect();
    }

    /// Sends keyboard input to the shell; dropped after its end.
    ///
    /// # Errors
    ///
    /// `PROCESS_FAILED`.
    pub fn write(&self, bytes: &[u8]) -> Result<(), AppError> {
        if self.exit_code().is_some() {
            return Ok(());
        }
        self.listener
            .write(bytes)
            .map_err(|e| AppError::new(ErrorCode::ProcessFailed).with_cause(e))
    }

    /// Changes the size of the terminal and of its grid.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PROCESS_FAILED`.
    pub fn resize(&self, size: TermSize) -> Result<(), AppError> {
        if !nexora_process::pty::valid_size(size.cols, size.rows) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "size"));
        }
        self.term.lock().resize(size);
        if self.exit_code().is_some() {
            return Ok(());
        }
        self.pty.resize(size.cols, size.rows)
    }

    /// The exit code, once the shell has ended.
    #[must_use]
    pub fn exit_code(&self) -> Option<i32> {
        *self.exit.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether a program runs in the shell, and the name of the most
    /// recently started one (an approximation of the foreground program).
    #[must_use]
    pub fn activity(&self) -> Option<String> {
        if self.exit_code().is_some() {
            return None;
        }
        let programs = nexora_platform::procs::descendants(self.pty.pid()).ok()?;
        let newest = programs.last()?;
        let name = newest.name.as_str();
        let stem = name
            .len()
            .checked_sub(4)
            .filter(|&i| name.get(i..).is_some_and(|e| e.eq_ignore_ascii_case(".exe")))
            .and_then(|i| name.get(..i))
            .unwrap_or(name);
        Some(stem.to_string())
    }

    /// The output kept, oldest first, to restore the content.
    #[must_use]
    pub fn history(&self) -> Vec<u8> {
        self.history
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .bytes()
    }

    /// Whether [`Session::close`] was called.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Ends the shell and every program it started: the console is closed
    /// first (`CTRL_CLOSE_EVENT`), then whatever still runs after
    /// [`GRACEFUL_CLOSE`] is killed. Returns at once.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        self.set_waker(None);
        let pty = self.pty.clone();
        let _ = std::thread::Builder::new()
            .name("terminal-close".into())
            .spawn(move || {
                pty.close_console();
                if !pty.ended_within(GRACEFUL_CLOSE) {
                    pty.kill();
                }
            });
    }
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::mpsc;

    use nexora_process::pty::PtyCmd;

    use super::*;
    use crate::shells::ShellKind;

    fn cmd_shell() -> Shell {
        let root = std::env::var("SystemRoot").unwrap();
        Shell {
            id: "cmd".into(),
            kind: ShellKind::Cmd,
            path: format!(r"{root}\System32\cmd.exe").into(),
            args: Vec::new(),
            distro: String::new(),
            default: true,
            error: None,
        }
    }

    fn screen(session: &Session) -> String {
        let term = session.term().lock();
        let mut out = String::new();
        let mut line = None;
        for cell in term.renderable_content().display_iter {
            if line != Some(cell.point.line) {
                out.push('\n');
                line = Some(cell.point.line);
            }
            out.push(cell.c);
        }
        out
    }

    #[test]
    fn a_program_killed_leaves_no_mode_in_a_terminal_restored() {
        let mut term = Term::new(
            Config::default(),
            &TermSize { cols: 80, rows: 24 },
            alacritty_terminal::event::VoidListener,
        );
        let before = *term.mode();
        let mut parser = Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new();
        // Claude Code, stopped in the middle of a frame.
        let left = "PS> claude\r\n\x1b[?2004h\x1b[?1004h\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h\x1b[?25l\x1b[?2026hframe\x1b]0;tit";
        parser.advance(&mut term, format!("{left}{RESTORED_RESET}\r\nend").as_bytes());
        assert_eq!(*term.mode(), before);
        let text: String = term.renderable_content().display_iter.map(|c| c.c).collect();
        assert!(text.contains("claude") && text.contains("end"), "{text}");
        assert!(!text.contains("frame"), "{text}");
    }

    #[test]
    fn a_shell_runs_reads_input_and_ends_with_its_code() {
        let shell = cmd_shell();
        let size = TermSize { cols: 80, rows: 24 };
        let pty = PtyCmd {
            program: shell.path.clone(),
            args: vec!["/q".into(), "/k".into(), "prompt $g".into()],
            dir: std::env::temp_dir(),
            env: BTreeMap::new(),
            cols: size.cols,
            rows: size.rows,
        }
        .start()
        .unwrap();
        let (tx, rx) = mpsc::channel();
        let session = Session::new(
            Start {
                id: "t1".into(),
                shell,
                dir: std::env::temp_dir(),
                created_at: 0,
                origin: Origin::default(),
                name: String::new(),
                size,
                scrollback_lines: 1000,
                history_bytes: 1 << 16,
                restored: b"earlier-output\r\n".to_vec(),
            },
            pty,
            move |_, code| {
                let _ = tx.send(code);
            },
        );
        let (wake_tx, wake_rx) = mpsc::channel();
        session.set_waker(Some(Arc::new(move || {
            let _ = wake_tx.send(());
        })));
        assert!(
            screen(&session).contains("earlier-output"),
            "restored output first"
        );
        session.write(b"echo nexora-session\r\n").unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !screen(&session).contains("nexora-session\n") && std::time::Instant::now() < deadline {
            let _ = wake_rx.recv_timeout(Duration::from_millis(100));
            session.drawn();
        }
        assert!(
            screen(&session).contains("nexora-session"),
            "{}",
            screen(&session)
        );
        session.resize(TermSize { cols: 100, rows: 30 }).unwrap();
        assert_eq!(session.term().lock().columns(), 100);
        session.write(b"exit 3\r\n").unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), 3);
        assert_eq!(session.exit_code(), Some(3));
        let history = String::from_utf8_lossy(&session.history()).into_owned();
        assert!(history.starts_with("earlier-output") && history.contains("nexora-session"));
        assert!(session.activity().is_none());
        session.close();
    }
}
