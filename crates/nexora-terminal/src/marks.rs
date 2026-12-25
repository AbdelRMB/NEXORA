//! What a shell says of its commands, once its integration is on: the
//! prompt, the start and the end of each command with its exit code, the
//! current folder. It is written in the output as sequences a terminal does
//! not show (`OSC 133` or `OSC 633`), read here on the way to the grid.
//!
//! The output of any program can hold such sequences: they only draw marks
//! and name a folder that must exist.

use std::collections::VecDeque;
use std::path::PathBuf;

/// Commands remembered by a terminal.
pub const MAX_COMMANDS: usize = 500;
/// The longest sequence read.
const MAX_SEQUENCE: usize = 4096;
/// The longest text kept of a command, in characters.
pub const MAX_TEXT: usize = 200;

/// A sequence of the shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The prompt is written: what follows is typed.
    Prompt,
    /// The command starts.
    Start,
    /// It ended, with its exit code when the shell gives one.
    End(Option<i32>),
    /// The current folder.
    Folder(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Text,
    /// After ESC.
    Escape,
    /// In `ESC ] …`.
    Command,
    /// After an ESC in it: `ESC \` ends it.
    CommandEscape,
}

/// Finds the marks in the output, whatever the pieces it is read in.
#[derive(Debug, Default)]
pub struct Scanner {
    state: State,
    sequence: Vec<u8>,
    too_long: bool,
}

impl Scanner {
    /// The marks of `chunk`, each with the offset just after it.
    pub fn scan(&mut self, chunk: &[u8]) -> Vec<(usize, Mark)> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < chunk.len() {
            let byte = chunk[i];
            match self.state {
                State::Text => {
                    // Most of the output: straight to the next sequence.
                    let Some(next) = chunk[i..].iter().position(|b| *b == 0x1b) else {
                        break;
                    };
                    i += next;
                    self.state = State::Escape;
                }
                State::Escape => {
                    self.state = match byte {
                        b']' => {
                            self.sequence.clear();
                            self.too_long = false;
                            State::Command
                        }
                        0x1b => State::Escape,
                        _ => State::Text,
                    };
                }
                State::Command => match byte {
                    0x07 => self.end(i + 1, &mut out),
                    0x1b => self.state = State::CommandEscape,
                    _ if self.sequence.len() < MAX_SEQUENCE => self.sequence.push(byte),
                    _ => self.too_long = true,
                },
                State::CommandEscape => {
                    if byte == b'\\' {
                        self.end(i + 1, &mut out);
                    } else {
                        self.state = if byte == b']' {
                            self.sequence.clear();
                            self.too_long = false;
                            State::Command
                        } else {
                            State::Text
                        };
                    }
                }
            }
            i += 1;
        }
        out
    }

    fn end(&mut self, at: usize, out: &mut Vec<(usize, Mark)>) {
        self.state = State::Text;
        if !self.too_long
            && let Some(mark) = parse(&self.sequence)
        {
            out.push((at, mark));
        }
    }
}

fn parse(sequence: &[u8]) -> Option<Mark> {
    let text = std::str::from_utf8(sequence).ok()?;
    let rest = text.strip_prefix("133;").or_else(|| text.strip_prefix("633;"))?;
    let (kind, data) = rest.split_once(';').unwrap_or((rest, ""));
    match kind {
        "B" => Some(Mark::Prompt),
        "C" => Some(Mark::Start),
        "D" => Some(Mark::End(data.split(';').next().and_then(|c| c.parse().ok()))),
        "P" => data
            .strip_prefix("Cwd=")
            .filter(|f| !f.is_empty() && !f.chars().any(char::is_control))
            .map(|f| Mark::Folder(f.to_string())),
        _ => None,
    }
}

/// A command run in the shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// Its number, written in the grid at the start of its line.
    pub id: u32,
    /// What was typed, its first line; empty until it starts.
    pub text: String,
    /// The column it starts at.
    pub column: usize,
    /// When it started (Unix milliseconds).
    pub started: Option<i64>,
    /// When it ended.
    pub ended: Option<i64>,
    /// Its exit code, when the shell gives one.
    pub exit: Option<i32>,
}

impl Command {
    /// It was typed and started.
    #[must_use]
    pub fn ran(&self) -> bool {
        self.started.is_some()
    }

    /// How long it ran, in milliseconds.
    #[must_use]
    pub fn duration(&self) -> Option<i64> {
        Some(self.ended? - self.started?)
    }

    /// The program: the only word that leaves the terminal (what follows it
    /// can hold a password).
    #[must_use]
    pub fn program(&self) -> String {
        let word = self
            .text
            .split_whitespace()
            .find(|w| !w.contains('=') && !matches!(*w, "&" | "sudo"))
            .unwrap_or_default()
            .trim_matches(['"', '\'']);
        let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
        name.chars().filter(|c| !c.is_control()).take(40).collect()
    }
}

/// The commands of a terminal and its folder.
#[derive(Debug, Default)]
pub struct Commands {
    list: VecDeque<Command>,
    next: u32,
    folder: Option<PathBuf>,
}

impl Commands {
    /// The commands, oldest first; the last one may only be a prompt.
    pub fn list(&self) -> impl DoubleEndedIterator<Item = &Command> {
        self.list.iter()
    }

    /// The command numbered `id`.
    #[must_use]
    pub fn get(&self, id: u32) -> Option<&Command> {
        let first = self.list.front()?.id;
        self.list.get(usize::try_from(id.checked_sub(first)?).ok()?)
    }

    /// The folder the shell said it is in.
    #[must_use]
    pub fn folder(&self) -> Option<&PathBuf> {
        self.folder.as_ref()
    }

    pub(crate) fn set_folder(&mut self, folder: PathBuf) {
        self.folder = Some(folder);
    }

    /// A prompt is written, the command starts at `column`; its number.
    pub(crate) fn prompt(&mut self, column: usize) -> u32 {
        // A prompt drawn again (nothing was typed): the same command.
        if let Some(last) = self.list.back_mut()
            && !last.ran()
        {
            last.column = column;
            return last.id;
        }
        let id = self.next;
        self.next += 1;
        if self.list.len() == MAX_COMMANDS {
            self.list.pop_front();
        }
        self.list.push_back(Command {
            id,
            text: String::new(),
            column,
            started: None,
            ended: None,
            exit: None,
        });
        id
    }

    /// The prompt waiting for a command.
    pub(crate) fn waiting(&self) -> Option<&Command> {
        self.list.back().filter(|c| !c.ran())
    }

    pub(crate) fn start(&mut self, text: &str, now: i64) {
        if let Some(last) = self.list.back_mut()
            && !last.ran()
            && !text.trim().is_empty()
        {
            last.text = text.trim().chars().take(MAX_TEXT).collect();
            last.started = Some(now);
        }
    }

    /// The command ended; it, once.
    pub(crate) fn end(&mut self, exit: Option<i32>, now: i64) -> Option<Command> {
        let last = self.list.back_mut()?;
        if !last.ran() || last.ended.is_some() {
            return None;
        }
        last.ended = Some(now);
        last.exit = exit;
        Some(last.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_found_in_any_pieces() {
        let output =
            b"a\x1b]0;title\x07\x1b]633;D;3\x07\x1b]133;A\x07PS>\x1b]133;B\x1b\\ls\x1b[0m\x1b]133;C\x07";
        let expected = [Mark::End(Some(3)), Mark::Prompt, Mark::Start];
        let whole: Vec<Mark> = Scanner::default().scan(output).into_iter().map(|m| m.1).collect();
        assert_eq!(whole, expected);
        let mut scanner = Scanner::default();
        let bytes: Vec<Mark> = output
            .iter()
            .flat_map(|b| scanner.scan(&[*b]))
            .map(|m| m.1)
            .collect();
        assert_eq!(bytes, expected);
        let (at, _) = Scanner::default().scan(b"\x1b]133;C\x07out")[0];
        assert_eq!(at, 8);
    }

    #[test]
    fn odd_sequences_are_left_alone() {
        let mut long = b"\x1b]633;P;Cwd=".to_vec();
        long.extend(std::iter::repeat_n(b'a', 10_000));
        long.push(7);
        assert_eq!(Scanner::default().scan(&long), []);
        assert_eq!(
            Scanner::default().scan(b"\x1b]633;P;Cwd=\x01\x07\x1b]633;Z\x07"),
            []
        );
        assert_eq!(
            Scanner::default().scan(b"\x1b]633;P;Cwd=C:/a b\x07"),
            [(19, Mark::Folder("C:/a b".into()))]
        );
        assert_eq!(Scanner::default().scan(b"\x1b]133;D\x07"), [(8, Mark::End(None))]);
    }

    #[test]
    fn a_command_goes_from_its_prompt_to_its_end() {
        let mut c = Commands::default();
        assert_eq!(c.end(Some(0), 1), None);
        assert_eq!(c.prompt(4), 0);
        assert_eq!(c.prompt(4), 0, "nothing typed: the same prompt");
        c.start("  ", 5);
        assert!(c.waiting().is_some(), "an empty line runs nothing");
        c.start("cargo build", 10);
        let done = c.end(Some(101), 40_010).unwrap();
        assert_eq!((done.duration(), done.exit), (Some(40_000), Some(101)));
        assert_eq!(c.end(Some(0), 50_000), None, "ended once");
        for i in 1..=600 {
            assert_eq!(c.prompt(0), i);
            c.start("x", 1);
        }
        assert!(c.get(0).is_none());
        assert_eq!(c.get(600).unwrap().id, 600);
        assert_eq!(c.list().count(), MAX_COMMANDS);
    }

    #[test]
    fn only_the_program_is_named() {
        let program = |text: &str| {
            Command {
                id: 0,
                text: text.into(),
                column: 0,
                started: None,
                ended: None,
                exit: None,
            }
            .program()
        };
        assert_eq!(program("cargo build --token abc"), "cargo");
        assert_eq!(program("TOKEN=abc sudo /usr/bin/make all"), "make");
        assert_eq!(program("& \"C:\\tools\\run.exe\" secret"), "run.exe");
        assert_eq!(program(""), "");
    }
}
