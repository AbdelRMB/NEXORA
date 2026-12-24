//! The text selected last, wherever it is: an editor or a terminal says how
//! to read its selection when it is used, and a command reads it later,
//! when the focus has moved (to the palette, for instance).

use std::rc::Rc;

use gpui::App;

/// Text selected somewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selected {
    /// The text.
    pub text: String,
    /// The language it is written in (an extension or a name); empty when
    /// it is not known.
    pub language: String,
}

type Read = Rc<dyn Fn(&App) -> Option<Selected>>;

struct Source(Read);

impl gpui::Global for Source {}

/// The place used last reads its selection with `read`.
pub fn used(read: impl Fn(&App) -> Option<Selected> + 'static, cx: &mut App) {
    cx.set_global(Source(Rc::new(read)));
}

/// The text selected in the place used last, unless it is blank or the
/// place is gone.
#[must_use]
pub fn last(cx: &App) -> Option<Selected> {
    let read = cx.try_global::<Source>()?.0.clone();
    read(cx).filter(|s| !s.text.trim().is_empty())
}
