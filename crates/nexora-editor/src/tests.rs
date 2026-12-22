#![allow(clippy::many_single_char_names, reason = "short texts of tests")]

use proptest::prelude::*;

use crate::buffer::{LineEnding, Pos};
use crate::document::{Comments, Cursor, Document, Indent, Kind, col_at};

/// A document with `|` marking the cursors, and `[` `]` a selection.
fn doc(marked: &str) -> Document {
    let mut text = String::new();
    let mut cursors = Vec::new();
    let mut anchor = None;
    let (mut line, mut col) = (0, 0);
    for c in marked.chars() {
        match c {
            '|' => cursors.push(Cursor::at(Pos::new(line, col))),
            '[' => anchor = Some(Pos::new(line, col)),
            ']' => cursors.push(Cursor::select(anchor.take().unwrap(), Pos::new(line, col))),
            _ => {
                text.push(c);
                if c == '\n' {
                    line += 1;
                    col = 0;
                } else {
                    col += c.len_utf8();
                }
            }
        }
    }
    let mut d = Document::new(&text);
    d.set_cursors(cursors);
    d
}

/// The text with the cursors marked again.
fn shown(d: &Document) -> String {
    let mut marks: Vec<(Pos, char)> = Vec::new();
    for c in d.cursors() {
        if c.has_selection() {
            marks.push((c.range().start, '['));
            marks.push((c.range().end, ']'));
        } else {
            marks.push((c.head, '|'));
        }
    }
    marks.sort_by_key(|(p, c)| (*p, *c == '['));
    let mut out = String::new();
    for (l, line) in d.buffer().lines().iter().enumerate() {
        if l > 0 {
            out.push('\n');
        }
        let mut col = 0;
        for (p, m) in marks.iter().filter(|(p, _)| p.line == l) {
            out.push_str(&line[col..p.col]);
            out.push(*m);
            col = p.col;
        }
        out.push_str(&line[col..]);
    }
    out
}

#[test]
fn typing_closes_pairs_and_steps_over_them() {
    let mut d = doc("f|");
    d.insert("(");
    assert_eq!(shown(&d), "f(|)");
    d.insert("x");
    d.insert(")");
    assert_eq!(shown(&d), "f(x)|");
    let mut q = doc("|");
    q.insert("\"");
    assert_eq!(shown(&q), "\"|\"");
    q.insert("\"");
    assert_eq!(shown(&q), "\"\"|");
    // An apostrophe stays alone.
    let mut a = doc("it|");
    a.insert("'");
    assert_eq!(shown(&a), "it'|");
    // A selection is wrapped.
    let mut w = doc("[word]");
    w.insert("(");
    assert_eq!(shown(&w), "([word])");
    // Before a word, nothing is added.
    let mut b = doc("|x");
    b.insert("(");
    assert_eq!(shown(&b), "(|x");
    // Backspace removes an empty pair.
    let mut e = doc("f(|)");
    e.backspace();
    assert_eq!(shown(&e), "f|");
}

#[test]
fn every_cursor_types() {
    let mut d = doc("a|\nb|\nc|");
    d.insert("!");
    assert_eq!(shown(&d), "a!|\nb!|\nc!|");
    d.backspace();
    assert_eq!(shown(&d), "a|\nb|\nc|");
    let mut s = doc("[one] [two]");
    s.insert("x");
    assert_eq!(shown(&s), "x| x|");
}

#[test]
fn a_new_line_keeps_the_indentation() {
    let mut d = doc("    if x {|}");
    d.newline();
    assert_eq!(shown(&d), "    if x {\n        |\n    }");
    let mut p = doc("  a|  ");
    p.newline();
    assert_eq!(shown(&p), "  a\n  |  ");
    let mut t = doc("\tx|");
    t.newline();
    assert_eq!(shown(&t), "\tx\n\t|");
}

#[test]
fn tab_and_backspace_follow_the_levels() {
    let mut d = doc("ab|");
    d.indent = Indent { tabs: false, size: 4 };
    d.tab();
    assert_eq!(shown(&d), "ab  |");
    let mut b = doc("      |x");
    b.indent = Indent { tabs: false, size: 4 };
    b.backspace();
    assert_eq!(shown(&b), "    |x");
    let mut lines = doc("[a\nb]");
    lines.tab();
    assert_eq!(shown(&lines), "[    a\n    b]");
    lines.indent_lines(false);
    assert_eq!(shown(&lines), "[a\nb]");
    let mut tabs = doc("|x");
    tabs.indent = Indent { tabs: true, size: 4 };
    tabs.tab();
    assert_eq!(shown(&tabs), "\t|x");
}

#[test]
fn the_indentation_is_detected() {
    let fallback = Indent::default();
    let two = Document::new("a\n  b\n    c\n  d\n");
    assert_eq!(two.indent, Indent { tabs: false, size: 2 });
    let tabs = Document::new("a\n\tb\n\t\tc\n");
    assert!(tabs.indent.tabs);
    assert_eq!(Document::new("flat\ntext").indent, fallback);
}

#[test]
fn undo_and_redo_go_word_by_word() {
    let mut d = doc("|");
    for c in "hello world".chars() {
        d.insert(&c.to_string());
    }
    assert!(d.is_modified());
    d.undo();
    assert_eq!(shown(&d), "hello|");
    d.undo();
    assert_eq!(shown(&d), "|");
    assert!(!d.is_modified());
    d.redo();
    d.redo();
    assert_eq!(shown(&d), "hello world|");
    // Saving starts a new step.
    d.mark_saved();
    d.insert("!");
    d.undo();
    assert_eq!(shown(&d), "hello world|");
    assert!(!d.is_modified());
}

#[test]
fn several_cursors_undo_together() {
    let mut d = doc("a|\nb|");
    d.insert("x");
    d.insert("y");
    assert_eq!(shown(&d), "axy|\nbxy|");
    d.undo();
    assert_eq!(shown(&d), "a|\nb|");
}

#[test]
fn lines_are_duplicated_moved_deleted_and_commented() {
    let mut d = doc("a\nb|\nc");
    d.duplicate_lines();
    assert_eq!(shown(&d), "a\nb\nb|\nc");
    d.move_lines(false);
    assert_eq!(shown(&d), "a\nb|\nb\nc");
    d.move_lines(false);
    assert_eq!(shown(&d), "b|\na\nb\nc");
    d.move_lines(false);
    assert_eq!(shown(&d), "b|\na\nb\nc");
    d.delete_lines();
    assert_eq!(shown(&d), "a|\nb\nc");
    let mut c = doc("  [x\n  y]");
    c.comments = Comments::of("rs");
    c.toggle_comment();
    assert_eq!(c.text(), "  // x\n  // y");
    c.toggle_comment();
    assert_eq!(c.text(), "  x\n  y");
    let mut h = doc("|<b>");
    h.comments = Comments::of("html");
    h.toggle_comment();
    assert_eq!(h.text(), "<!-- <b> -->");
    h.toggle_comment();
    assert_eq!(h.text(), "<b>");
}

#[test]
fn copy_cut_and_paste_follow_the_cursors() {
    let d = doc("one|\ntwo");
    assert_eq!(d.copied(), ("one\n".to_string(), true));
    let mut p = doc("x|\ny");
    p.paste("one\n", true);
    assert_eq!(shown(&p), "one\nx|\ny");
    let mut many = doc("|\n|");
    many.paste("a\nb", false);
    assert_eq!(shown(&many), "a|\nb|");
    let mut cut = doc("[ab]c");
    assert_eq!(cut.copied().0, "ab");
    cut.cut();
    assert_eq!(shown(&cut), "|c");
}

#[test]
fn cursors_move_by_words_lines_and_columns() {
    let mut d = doc("|foo_bar  baz.qux");
    d.move_word(true, false);
    assert_eq!(shown(&d), "foo_bar|  baz.qux");
    d.move_word(true, false);
    assert_eq!(shown(&d), "foo_bar  baz|.qux");
    d.move_word(false, true);
    assert_eq!(shown(&d), "foo_bar  [baz].qux");
    let mut v = doc("long line|\nab\nlong line");
    v.move_lines_by(1, false);
    assert_eq!(shown(&v), "long line\nab|\nlong line");
    v.move_lines_by(1, false);
    assert_eq!(shown(&v), "long line\nab\nlong line|");
    let mut h = doc("    x|");
    h.home(false);
    assert_eq!(shown(&h), "    |x");
    h.home(false);
    assert_eq!(shown(&h), "|    x");
    assert_eq!(col_at("\tab", 5, 4), 2);
}

#[test]
fn the_next_occurrence_gets_a_cursor() {
    let mut d = doc("let a|b = ab + ab;");
    d.add_next();
    assert_eq!(shown(&d), "let [ab] = ab + ab;");
    d.add_next();
    d.add_next();
    assert_eq!(shown(&d), "let [ab] = [ab] + [ab];");
    d.insert("x");
    assert_eq!(d.text(), "let x = x + x;");
    let mut c = doc("ab|\ncd\nef");
    c.add_cursor_vertically(true);
    c.add_cursor_vertically(true);
    assert_eq!(shown(&c), "ab|\ncd|\nef|");
    let mut r = doc("abcd\nab\nabcd");
    r.select_columns(Pos::new(0, 1), Pos::new(2, 3));
    assert_eq!(shown(&r), "a[bc]d\na[b]\na[bc]d");
}

#[test]
fn brackets_are_matched() {
    // `[` and `]` mark selections here: braces stand for them.
    let d = doc("f(|a{b}) {}");
    assert_eq!(d.matching_bracket(), Some((Pos::new(0, 1), Pos::new(0, 6))));
    let e = doc("f(a{b})| {}");
    assert_eq!(e.matching_bracket(), Some((Pos::new(0, 6), Pos::new(0, 1))));
    let inner = doc("f(a{|b}) {}");
    assert_eq!(inner.matching_bracket(), Some((Pos::new(0, 3), Pos::new(0, 5))));
    assert_eq!(doc("x|y").matching_bracket(), None);
}

#[test]
fn a_reload_is_saved_and_can_be_undone() {
    let mut d = Document::new("a\r\nb\r\n");
    d.insert("x");
    d.reload("new\r\ntext\r\n");
    assert_eq!(d.text(), "new\r\ntext\r\n");
    assert!(!d.is_modified());
    d.undo();
    assert_eq!(d.text(), "xa\r\nb\r\n");
    let mut e = Document::new("a\nb");
    e.set_ending(LineEnding::CrLf);
    assert!(e.is_modified());
    assert_eq!(e.text(), "a\r\nb");
}

#[test]
fn a_text_is_dragged_elsewhere_or_copied() {
    let mut d = Document::new("one two\nthree");
    let two = Pos::new(0, 4)..Pos::new(0, 7);
    assert!(
        !d.move_text(two.clone(), Pos::new(0, 5), false),
        "dropped on itself"
    );
    assert!(d.move_text(two.clone(), Pos::new(1, 5), false));
    assert_eq!(d.text(), "one \nthreetwo");
    assert_eq!(d.main().range(), Pos::new(1, 5)..Pos::new(1, 8));
    d.undo();
    assert_eq!(d.text(), "one two\nthree");
    assert!(d.move_text(two, Pos::new(0, 0), true));
    assert_eq!(d.text(), "twoone two\nthree");
    assert_eq!(d.main().range(), Pos::new(0, 0)..Pos::new(0, 3));
}

#[test]
fn changes_restored_are_not_saved_and_can_be_undone() {
    let mut d = Document::new("a\r\nb\r\n");
    d.restore("a\r\nb\r\nc\r\n");
    assert_eq!(d.text(), "a\r\nb\r\nc\r\n");
    assert!(d.is_modified());
    d.undo();
    assert_eq!(d.text(), "a\r\nb\r\n");
    assert!(!d.is_modified());
}

#[test]
fn a_word_is_selected_and_lines_one_by_one() {
    let d = doc("hé_llo world");
    assert_eq!(d.word_at(Pos::new(0, 3)), Pos::new(0, 0)..Pos::new(0, 7));
    let mut l = doc("a|\nb\nc");
    l.select_line();
    assert_eq!(shown(&l), "[a\n]b\nc");
    l.select_line();
    assert_eq!(shown(&l), "[a\nb\n]c");
}

fn command() -> impl Strategy<Value = u8> {
    0u8..14
}

fn run(d: &mut Document, c: u8, text: &str) {
    match c {
        0 => d.insert(text),
        1 => d.newline(),
        2 => d.backspace(),
        3 => d.delete(),
        4 => d.tab(),
        5 => d.duplicate_lines(),
        6 => d.move_lines(true),
        7 => d.delete_lines(),
        8 => d.paste(text, false),
        9 => d.move_char(true, true),
        10 => d.add_cursor_vertically(true),
        11 => d.move_lines_by(-1, false),
        12 => d.delete_word(false),
        _ => d.toggle_comment(),
    }
}

proptest! {
    #[test]
    fn fuzz_everything_undone_gives_the_text_back(
        start in "[a-c( \n]{0,20}",
        steps in proptest::collection::vec((command(), "[a-b(\"\n]{1,3}"), 0..25),
    ) {
        let mut d = Document::new(&start);
        d.comments = Comments::of("rs");
        let mut texts = vec![d.text()];
        for (c, text) in &steps {
            run(&mut d, *c, text);
            for cursor in d.cursors() {
                prop_assert_eq!(d.buffer().clip(cursor.head), cursor.head);
            }
            texts.push(d.text());
        }
        let after = d.text();
        while d.undo() {}
        prop_assert_eq!(d.text(), start.clone());
        prop_assert!(!d.is_modified());
        while d.redo() {}
        prop_assert_eq!(d.text(), after);
        let _ = Kind::Other;
        let _ = texts;
    }
}
