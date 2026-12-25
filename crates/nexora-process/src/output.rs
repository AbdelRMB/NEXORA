//! Capture and decoding of the output of a command.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::LineHandler;

/// Character encoding of a program's output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encoding {
    /// Invalid sequences become U+FFFD.
    #[default]
    Utf8,
    /// `wsl.exe` and some Windows tools (`cmd /u`).
    Utf16Le,
    /// Bytes kept as they are (binary output such as a Git object); no line
    /// handler is called.
    Raw,
}

/// An output stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// The outcome of a finished command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    /// Exit code; -1 when the process was killed.
    pub exit_code: i32,
    /// Bytes of the standard output (at most the limit of the command).
    pub stdout: Vec<u8>,
    /// Bytes of the standard error.
    pub stderr: Vec<u8>,
    /// Encoding used by [`Output::stdout_text`] and [`Output::stderr_text`].
    pub encoding: Encoding,
    /// Run time.
    pub duration: Duration,
}

impl Output {
    /// The standard output as text.
    #[must_use]
    pub fn stdout_text(&self) -> String {
        decode(&self.stdout, self.encoding)
    }

    /// The standard error as text.
    #[must_use]
    pub fn stderr_text(&self) -> String {
        decode(&self.stderr, self.encoding)
    }
}

/// Decodes bytes in `encoding`.
#[must_use]
pub fn decode(bytes: &[u8], encoding: Encoding) -> String {
    match encoding {
        Encoding::Utf16Le => {
            let bytes = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            String::from_utf16_lossy(&units)
        }
        Encoding::Utf8 | Encoding::Raw => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Splits on `\n`, `\r\n` and a lone `\r`: progress meters (`git fetch`)
/// rewrite their line with `\r`.
#[derive(Default)]
pub(crate) struct LineSplitter {
    pending: Vec<u8>,
}

impl LineSplitter {
    pub(crate) fn write(&mut self, data: &[u8], mut emit: impl FnMut(&str)) {
        self.pending.extend_from_slice(data);
        loop {
            let Some(i) = self.pending.iter().position(|&b| b == b'\r' || b == b'\n') else {
                return;
            };
            let mut next = i + 1;
            if self.pending[i] == b'\r' {
                match self.pending.get(i + 1) {
                    None => return, // "\r\n" may be split across two reads
                    Some(b'\n') => next += 1,
                    Some(_) => {}
                }
            }
            emit(&String::from_utf8_lossy(&self.pending[..i]));
            self.pending.drain(..next);
        }
    }

    pub(crate) fn flush(&mut self, mut emit: impl FnMut(&str)) {
        if !self.pending.is_empty() {
            emit(&String::from_utf8_lossy(&self.pending));
            self.pending.clear();
        }
    }
}

/// Reads the lines of `pipe` to its end.
pub(crate) fn follow(mut pipe: impl Read, mut emit: impl FnMut(&str)) {
    let mut splitter = LineSplitter::default();
    let mut buf = vec![0_u8; 8 * 1024];
    while let Ok(n @ 1..) = pipe.read(&mut buf) {
        splitter.write(&buf[..n], &mut emit);
    }
    splitter.flush(emit);
}

/// Reads `pipe` to its end, keeping at most `max` bytes. Beyond, sets
/// `overflow` (the runner then stops the command) and keeps reading to
/// release the pipe.
pub(crate) fn capture(
    pipe: Option<Box<dyn Read + Send>>,
    stream: Stream,
    max: usize,
    overflow: &AtomicBool,
    lines: Option<&Arc<Mutex<LineHandler>>>,
) -> Vec<u8> {
    let Some(mut pipe) = pipe else { return Vec::new() };
    let mut kept = Vec::new();
    let mut splitter = LineSplitter::default();
    let mut buf = vec![0_u8; 32 * 1024];
    let mut emit = |line: &str| {
        if let Some(handler) = lines {
            (handler.lock().unwrap_or_else(PoisonError::into_inner))(stream, line);
        }
    };
    loop {
        let n = match pipe.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let chunk = &buf[..n];
        if lines.is_some() {
            splitter.write(chunk, &mut emit);
        }
        let room = max.saturating_sub(kept.len());
        if chunk.len() > room {
            kept.extend_from_slice(&chunk[..room]);
            overflow.store(true, Ordering::Release);
        } else {
            kept.extend_from_slice(chunk);
        }
    }
    if lines.is_some() {
        splitter.flush(&mut emit);
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(parts: &[&[u8]]) -> Vec<String> {
        let mut out = Vec::new();
        let mut splitter = LineSplitter::default();
        for part in parts {
            splitter.write(part, |l| out.push(l.to_string()));
        }
        splitter.flush(|l| out.push(l.to_string()));
        out
    }

    #[test]
    fn splits_every_line_ending() {
        assert_eq!(split(&[b"a\nb\r\nc\rd"]), ["a", "b", "c", "d"]);
        assert_eq!(
            split(&[b"a\r", b"\nb"]),
            ["a", "b"],
            "\\r\\n split across two reads"
        );
        assert_eq!(split(&[b"10%\r20%\r", b"done\n"]), ["10%", "20%", "done"]);
    }

    #[test]
    fn decodes_utf16_and_invalid_utf8() {
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("héllo".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode(&utf16, Encoding::Utf16Le), "héllo");
        assert_eq!(decode(b"a\xffb", Encoding::Utf8), "a\u{FFFD}b");
    }
}
