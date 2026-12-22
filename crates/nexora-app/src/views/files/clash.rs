//! Conflicts of a merge resolved in the editor: the blocks between
//! `<<<<<<<` and `>>>>>>>` are found in the text typed, one side or both is
//! kept (Ctrl+Z gives the block back), and the file is marked resolved once
//! no block is left and it is saved.

use std::ops::Range;

use gpui::{AppContext, Context, IntoElement, ParentElement, Styled, div};
use nexora_i18n::msg;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::preview::FilePreview;

/// A block in conflict, in lines from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Clash {
    /// From its `<<<<<<<` line to the line after `>>>>>>>`.
    pub(super) lines: Range<usize>,
    /// Our lines.
    pub(super) ours: Range<usize>,
    /// Their lines.
    pub(super) theirs: Range<usize>,
}

/// What to keep of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Keep {
    Ours,
    Theirs,
    Both,
}

fn starts(line: &str, sign: char) -> bool {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let marker: String = std::iter::repeat_n(sign, 7).collect();
    line.strip_prefix(&marker)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// The blocks in conflict of `lines`; markers that do not match are left.
pub(super) fn clashes(lines: &[String]) -> Vec<Clash> {
    let mut found = Vec::new();
    let mut i = 0;
    'blocks: while i < lines.len() {
        if !starts(&lines[i], '<') {
            i += 1;
            continue;
        }
        let start = i;
        let (mut ours_end, mut middle) = (None, None);
        let mut j = i + 1;
        while j < lines.len() {
            let line = &lines[j];
            if starts(line, '<') {
                i = j;
                continue 'blocks;
            } else if starts(line, '|') && ours_end.is_none() {
                ours_end = Some(j);
            } else if starts(line, '=') && middle.is_none() {
                middle = Some(j);
                ours_end.get_or_insert(j);
            } else if starts(line, '>')
                && let (Some(ours_end), Some(middle)) = (ours_end, middle)
            {
                found.push(Clash {
                    lines: start..j + 1,
                    ours: start + 1..ours_end,
                    theirs: middle + 1..j,
                });
                i = j + 1;
                continue 'blocks;
            }
            j += 1;
        }
        break;
    }
    found
}

/// The lines that replace `clash`.
pub(super) fn kept(lines: &[String], clash: &Clash, keep: Keep) -> Vec<String> {
    let side = |range: &Range<usize>| lines[range.clone()].to_vec();
    match keep {
        Keep::Ours => side(&clash.ours),
        Keep::Theirs => side(&clash.theirs),
        Keep::Both => [side(&clash.ours), side(&clash.theirs)].concat(),
    }
}

impl FilePreview {
    /// The block at the cursor, or the next one, or the first.
    fn clash_at(&self, cx: &gpui::App) -> Option<Clash> {
        let line = self.cursor(cx).0.saturating_sub(1);
        self.clashes
            .iter()
            .find(|c| c.lines.end > line)
            .or_else(|| self.clashes.first())
            .cloned()
    }

    /// Keeps a side of the block at the cursor.
    fn keep(&mut self, keep: Keep, cx: &mut Context<Self>) {
        let Some(clash) = self.clash_at(cx) else { return };
        let lines = kept(self.editor.read(cx).lines(), &clash, keep);
        self.editor
            .update(cx, |e, cx| e.replace_lines(clash.lines.clone(), &lines, cx));
        self.find_clashes(cx);
        self.next_clash(Some(clash.lines.start), cx);
    }

    /// The cursor on the next block.
    fn next_clash(&mut self, from: Option<usize>, cx: &mut Context<Self>) {
        let line = from.unwrap_or_else(|| self.cursor(cx).0);
        let next = self
            .clashes
            .iter()
            .find(|c| c.lines.start >= line)
            .or_else(|| self.clashes.first())
            .map(|c| c.lines.start);
        if let Some(start) = next {
            self.editor.update(cx, |e, cx| e.go_to(start + 1, 1, cx));
        }
        cx.notify();
    }

    /// Reads the blocks of the text again.
    pub(super) fn find_clashes(&mut self, cx: &mut Context<Self>) {
        if self.editing.is_none() {
            self.clashes.clear();
            return;
        }
        self.clashes = clashes(self.editor.read(cx).lines());
        if !self.clashes.is_empty() {
            self.had_clashes = true;
        }
    }

    /// The file saved without blocks: Git counts it resolved.
    fn mark_resolved(&mut self, cx: &mut Context<Self>) {
        let (files, project, path) = (self.files.clone(), self.project.clone(), self.path.clone());
        let task = cx.background_spawn(async move { files.mark_resolved(&project, &path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.had_clashes = false;
                        Toasts::success(msg!("files-clash-resolved"), ToastOptions::default(), cx);
                    }
                    Err(e) => crate::views::tasks::detail::failed(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn clash_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if self.clashes.is_empty() && !self.had_clashes {
            return None;
        }
        let bar = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.warning.alpha(0.12))
            .child(
                Icon::new(IconName::Merge)
                    .size(IconSize::Sm)
                    .color(theme.palette.warning),
            );
        let small = |id: &'static str, label| {
            Button::new(id, label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
        };
        let bar = if self.clashes.is_empty() {
            let modified = self.is_modified(cx);
            bar.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(text_px(text::SM.size))
                    .child(t(&msg!("files-clash-none"), cx)),
            )
            .child(
                Button::new(
                    "file-clash-resolved",
                    if modified {
                        msg!("files-clash-saveFirst")
                    } else {
                        msg!("files-clash-markResolved")
                    },
                )
                .size(ButtonSize::Sm)
                .disabled(modified)
                .on_click(cx.listener(|this, _, _, cx| this.mark_resolved(cx))),
            )
        } else {
            bar.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(text_px(text::SM.size))
                    .child(t(&msg!("files-clash-count", count = self.clashes.len()), cx)),
            )
            .child(
                small("file-clash-ours", msg!("files-clash-ours"))
                    .on_click(cx.listener(|this, _, _, cx| this.keep(Keep::Ours, cx))),
            )
            .child(
                small("file-clash-theirs", msg!("files-clash-theirs"))
                    .on_click(cx.listener(|this, _, _, cx| this.keep(Keep::Theirs, cx))),
            )
            .child(
                small("file-clash-both", msg!("files-clash-both"))
                    .on_click(cx.listener(|this, _, _, cx| this.keep(Keep::Both, cx))),
            )
            .child(
                Button::new("file-clash-next", msg!("files-clash-next"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let line = this.cursor(cx).0;
                        this.next_clash(Some(line), cx);
                    })),
            )
        };
        Some(bar.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.split('\n').map(String::from).collect()
    }

    #[test]
    fn blocks_are_found_and_resolved() {
        let text = lines(
            "a\n<<<<<<< HEAD\nmine\n=======\ntheirs\n>>>>>>> feature\nb\n<<<<<<< HEAD\nx\n||||||| base\no\n=======\ny\n>>>>>>> f\r\n<<<<<<< lone",
        );
        let found = clashes(&text);
        assert_eq!(
            found,
            [
                Clash {
                    lines: 1..6,
                    ours: 2..3,
                    theirs: 4..5
                },
                Clash {
                    lines: 7..14,
                    ours: 8..9,
                    theirs: 12..13
                },
            ]
        );
        assert_eq!(kept(&text, &found[0], Keep::Ours), ["mine"]);
        assert_eq!(kept(&text, &found[0], Keep::Theirs), ["theirs"]);
        assert_eq!(kept(&text, &found[1], Keep::Both), ["x", "y"]);
        assert_eq!(clashes(&lines("<<<<<<<<< not\n=======\n>>>>>>> x")), []);
    }
}
