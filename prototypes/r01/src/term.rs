//! Terminal sessions: ConPTY and VT parsing by `alacritty_terminal` (its own
//! reader thread); the grid is drawn by GPUI as one coloured text line per row.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use alacritty_terminal::{
    event::{Event as TermEvent, EventListener, Notify, OnResize, WindowSize},
    event_loop::{EventLoop as PtyLoop, EventLoopSender, Msg, Notifier},
    grid::{Dimensions, Scroll},
    sync::FairMutex,
    term::{Config, Term, cell::Flags, color::Colors},
    tty,
    vte::ansi::{Color as AnsiColor, NamedColor, Rgb},
};
use futures::channel::mpsc::UnboundedSender;
use gpui::{Font, FontWeight, Hsla, Rgba, SharedString, StyledText, TextRun, font, rgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: usize,
    pub lines: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// Receives the events of the terminal thread and wakes the interface, at
/// most once until the interface has drawn.
#[derive(Clone)]
pub struct Listener {
    index: usize,
    wake: UnboundedSender<usize>,
    pending: Arc<AtomicBool>,
    sender: Arc<OnceLock<EventLoopSender>>,
}

impl EventListener for Listener {
    fn send_event(&self, event: TermEvent) {
        match event {
            TermEvent::Wakeup => {
                if !self.pending.swap(true, Ordering::AcqRel) {
                    let _ = self.wake.unbounded_send(self.index);
                }
            }
            TermEvent::PtyWrite(text) => {
                if let Some(sender) = self.sender.get() {
                    let _ = sender.send(Msg::Input(Cow::Owned(text.into_bytes())));
                }
            }
            _ => {}
        }
    }
}

pub struct Session {
    pub term: Arc<FairMutex<Term<Listener>>>,
    notifier: Notifier,
    pub pending: Arc<AtomicBool>,
    pub size: Size,
}

impl Session {
    pub fn spawn(
        index: usize,
        wake: UnboundedSender<usize>,
        size: Size,
        cell: (u16, u16),
    ) -> Result<Self, String> {
        let pending = Arc::new(AtomicBool::new(false));
        let sender = Arc::new(OnceLock::new());
        let listener = Listener {
            index,
            wake,
            pending: pending.clone(),
            sender: sender.clone(),
        };
        let term = Arc::new(FairMutex::new(Term::new(
            Config::default(),
            &size,
            listener.clone(),
        )));
        let options = tty::Options {
            shell: Some(tty::Shell::new("pwsh.exe".into(), vec!["-NoLogo".into()])),
            working_directory: std::env::var_os("USERPROFILE").map(Into::into),
            drain_on_exit: false,
            env: HashMap::new(),
            escape_args: true,
        };
        let pty = tty::new(&options, window_size(size, cell), index as u64).map_err(|e| e.to_string())?;
        let pty_loop = PtyLoop::new(term.clone(), listener, pty, false, false).map_err(|e| e.to_string())?;
        let channel = pty_loop.channel();
        let _ = sender.set(channel.clone());
        pty_loop.spawn();
        Ok(Self {
            term,
            notifier: Notifier(channel),
            pending,
            size,
        })
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        self.term.lock().scroll_display(Scroll::Bottom);
        self.notifier.notify(bytes);
    }

    pub fn resize(&mut self, size: Size, cell: (u16, u16)) {
        if size == self.size {
            return;
        }
        self.size = size;
        self.term.lock().resize(size);
        self.notifier.on_resize(window_size(size, cell));
    }

    /// Text of the visible lines (used to find the end of a benchmark).
    pub fn screen_text(&self) -> String {
        let term = self.term.lock();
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

    /// One styled text per visible line, and the cursor (line, column).
    pub fn lines(&self, mono: &Font) -> (Vec<StyledText>, (usize, usize)) {
        let term = self.term.lock();
        let content = term.renderable_content();
        let offset = content.display_offset as i32;
        let mut lines: Vec<(String, Vec<TextRun>)> = vec![(String::new(), Vec::new()); self.size.lines];
        for cell in content.display_iter {
            let row = cell.point.line.0 + offset;
            let Some((text, runs)) = usize::try_from(row).ok().and_then(|r| lines.get_mut(r)) else {
                continue;
            };
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            let mut fg = color(cell.fg, content.colors);
            let mut bg = color(cell.bg, content.colors);
            if cell.flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            let background =
                (bg != color(AnsiColor::Named(NamedColor::Background), content.colors)).then_some(bg);
            let bold = cell.flags.contains(Flags::BOLD);
            let c = if cell.c == '\0' { ' ' } else { cell.c };
            let len = c.len_utf8();
            text.push(c);
            match runs.last_mut() {
                Some(run)
                    if run.color == fg
                        && run.background_color == background
                        && (run.font.weight == FontWeight::BOLD) == bold =>
                {
                    run.len += len;
                }
                _ => {
                    let mut f = mono.clone();
                    if bold {
                        f.weight = FontWeight::BOLD;
                    }
                    runs.push(TextRun {
                        len,
                        font: f,
                        color: fg,
                        background_color: background,
                        underline: None,
                        strikethrough: None,
                    });
                }
            }
        }
        let cursor = content.cursor.point;
        let styled = lines
            .into_iter()
            .map(|(text, runs)| StyledText::new(SharedString::from(text)).with_runs(runs))
            .collect();
        (
            styled,
            (
                usize::try_from(cursor.line.0 + offset).unwrap_or(0),
                cursor.column.0,
            ),
        )
    }
}

pub fn mono_font() -> Font {
    font("Cascadia Mono")
}

fn window_size(size: Size, cell: (u16, u16)) -> WindowSize {
    WindowSize {
        num_lines: size.lines as u16,
        num_cols: size.cols as u16,
        cell_width: cell.0,
        cell_height: cell.1,
    }
}

const BASE16: [u32; 16] = [
    0x1d2027, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf, 0x5c6370, 0xf07a84,
    0xa8d389, 0xf0cf8b, 0x7ebcff, 0xd690eb, 0x6ecbd6, 0xf1f3f5,
];
const FOREGROUND: u32 = 0xd7dae0;
pub const BACKGROUND: u32 = 0x14161b;

fn hex(c: u32) -> Hsla {
    rgb(c).into()
}

fn from_rgb(r: u8, g: u8, b: u8) -> Hsla {
    Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: 1.0,
    }
    .into()
}

fn indexed(i: u8) -> Hsla {
    match i {
        0..=15 => hex(BASE16[usize::from(i)]),
        16..=231 => {
            let i = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            from_rgb(level(i / 36), level((i / 6) % 6), level(i % 6))
        }
        _ => {
            let v = 8 + (i - 232) * 10;
            from_rgb(v, v, v)
        }
    }
}

fn color(c: AnsiColor, overrides: &Colors) -> Hsla {
    match c {
        AnsiColor::Spec(Rgb { r, g, b }) => from_rgb(r, g, b),
        AnsiColor::Indexed(i) => indexed(i),
        AnsiColor::Named(n) => {
            if let Some(Rgb { r, g, b }) = overrides[n] {
                return from_rgb(r, g, b);
            }
            match n {
                NamedColor::Foreground | NamedColor::BrightForeground => hex(FOREGROUND),
                NamedColor::Background => hex(BACKGROUND),
                NamedColor::Cursor => hex(0x7ebcff),
                other => {
                    let i = other as usize;
                    if i < 16 { hex(BASE16[i]) } else { hex(FOREGROUND) }
                }
            }
        }
    }
}
