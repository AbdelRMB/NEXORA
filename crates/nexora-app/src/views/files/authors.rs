//! Who last changed the line of the cursor, told after it.

use gpui::{AppContext, Context};
use nexora_i18n::msg;
use nexora_settings::definitions as keys;
use nexora_widgets::editor::Note;

use super::preview::{FilePreview, PreviewEvent};
use crate::views::blame::Origin;

/// The blame of the file on the disk, found again in the text typed.
pub(super) struct Authors {
    /// The lines on the disk.
    lines: Vec<String>,
    origins: Vec<Origin>,
    /// Lines the same at the start of the text and at its end.
    same: (usize, usize),
    now: usize,
}

fn bare(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

impl Authors {
    fn new(text: &str, origins: Vec<Origin>) -> Self {
        Self {
            lines: text.split('\n').map(|l| bare(l).to_string()).collect(),
            origins,
            same: (0, 0),
            now: 0,
        }
    }

    /// Compares the lines on the disk with those of the text.
    fn follow(&mut self, text: &[String]) {
        let alike = |(a, b): &(&String, &String)| a.as_str() == bare(b);
        let start = self.lines.iter().zip(text).take_while(alike).count();
        let room = self.lines.len().min(text.len()) - start;
        let end = self.lines.iter().rev().zip(text.iter().rev());
        self.same = (start, end.take(room).take_while(alike).count());
        self.now = text.len();
    }

    /// The commit of `line` (from 0); `None` when it was typed since.
    fn at(&self, line: usize) -> Option<&Origin> {
        let old = if line < self.same.0 {
            line
        } else if line < self.now && line >= self.now - self.same.1 {
            self.lines.len() - (self.now - line)
        } else {
            return None;
        };
        let number = u32::try_from(old + 1).ok()?;
        let next = self.origins.partition_point(|o| o.start <= number);
        self.origins.get(next.checked_sub(1)?)
    }
}

impl FilePreview {
    /// Reads who changed each line, when the settings ask.
    pub(super) fn read_authors(&mut self, cx: &mut Context<Self>) {
        self.authors_on = self.settings.bool(keys::EDITOR_INLINE_BLAME);
        if !self.authors_on || self.committed.is_none() {
            self.authors = None;
            self.tell_author(cx);
            return;
        }
        let (files, project, path) = (self.files.clone(), self.project.clone(), self.path.clone());
        let asked = path.clone();
        let task = cx.background_spawn(async move {
            let (text, ranges) = files.blame(&project, &asked).ok()?;
            Some(Authors::new(&text, ranges.into_iter().map(Into::into).collect()))
        });
        self.reading_authors = Some(cx.spawn(async move |this, cx| {
            let authors = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.path == path {
                    this.authors = authors;
                    this.follow_authors(cx);
                }
            });
        }));
    }

    /// The text changed.
    pub(super) fn follow_authors(&mut self, cx: &mut Context<Self>) {
        if let Some(authors) = &mut self.authors {
            authors.follow(self.editor.read(cx).lines());
        }
        self.tell_author(cx);
    }

    /// The commit of the line of the cursor.
    fn origin_here(&self, cx: &gpui::App) -> Option<&Origin> {
        let line = self.editor.read(cx).position().0.checked_sub(1)?;
        self.authors.as_ref()?.at(line).filter(|o| !o.commit.is_empty())
    }

    /// Tells the problem of the line of the cursor after it, or its commit.
    pub(super) fn tell_author(&self, cx: &mut Context<Self>) {
        if let Some(problem) = self.problem_here(cx) {
            let note = Note {
                text: super::assist::first_line(&problem.message).into(),
                level: Some(super::assist::level(problem.severity)),
            };
            self.editor.update(cx, |e, cx| e.set_note(Some(note), cx));
            return;
        }
        let note = self.origin_here(cx).map(|o| {
            let format = nexora_ui::i18n::Format::of(cx);
            let when = format.relative(o.at, nexora_widgets::data::now_millis());
            let text = nexora_ui::i18n::t(
                &msg!(
                    "files-blame-inline",
                    author = o.author.to_string(),
                    when = when,
                    title = o.title.to_string()
                ),
                cx,
            );
            Note { text, level: None }
        });
        self.editor.update(cx, |e, cx| e.set_note(note, cx));
    }

    /// Shows the commit of the line of the cursor.
    pub(super) fn open_author(&self, cx: &mut Context<Self>) {
        if self.problem_here(cx).is_some() {
            cx.emit(PreviewEvent::Problems);
            return;
        }
        if let Some(commit) = self.origin_here(cx).map(|o| o.commit.clone()) {
            cx.emit(PreviewEvent::Commit(commit));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_typed_since_have_no_author() {
        let origin = |start, name: &str| Origin {
            start,
            commit: name.into(),
            title: "".into(),
            author: "".into(),
            at: 0,
        };
        let mut authors = Authors::new("a\r\nb\r\nc\r\n", vec![origin(1, "one"), origin(3, "two")]);
        let mut told = |text: &str| {
            let lines: Vec<String> = text.split('\n').map(ToString::to_string).collect();
            authors.follow(&lines);
            (0..lines.len())
                .map(|i| authors.at(i).map_or("-", |o| o.commit.as_str()).to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(told("a\nb\nc\n"), ["one", "one", "two", "two"]);
        assert_eq!(told("a\nnew\nb\nc\n"), ["one", "-", "one", "two", "two"]);
        assert_eq!(told("a\nc\n"), ["one", "two", "two"]);
        assert_eq!(told("a\na\nb\nc\n"), ["one", "-", "one", "two", "two"]);
        assert_eq!(told("x"), ["-"]);
    }
}
