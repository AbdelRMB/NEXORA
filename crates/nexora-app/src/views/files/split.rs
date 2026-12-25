//! The files side by side: the tabs live in two panes at most, the second
//! one on the right of the first or below it. The pane last clicked or
//! typed in is the active one: the files chosen open there.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Axis, Context, Entity, EntityId, InteractiveElement, IntoElement,
    ParentElement, Styled, Subscription, Window, canvas, div, prelude::FluentBuilder,
};
use nexora_i18n::msg;
use nexora_ui::scale::logical;
use nexora_widgets::navigation::DraggedTab;
use nexora_widgets::splitter::{PanelResized, PanelSide, PanelState, Splitter};

use super::FilesView;
use super::tabs::Tab;

/// The smallest side of a pane.
const MIN: f32 = 160.0;

/// The two panes.
pub(super) struct Split {
    /// The second one is below the first, not on its right.
    pub(super) down: bool,
    /// The file shown in the pane that is not active.
    beside: Option<EntityId>,
    /// The size of the first pane.
    size: Entity<PanelState>,
    /// Its part of the place, kept when the window is resized.
    share: f32,
    /// The place both share, once drawn.
    place: Rc<Cell<f32>>,
    _resized: Subscription,
}

impl FilesView {
    /// Whether the active pane is the second one.
    pub(super) fn side(&self) -> bool {
        self.tabs.get(self.active).is_some_and(|t| t.second)
    }

    /// The place of the tab shown in a pane.
    pub(super) fn shown_in(&self, second: bool) -> Option<usize> {
        if self.side() == second {
            return (!self.tabs.is_empty()).then_some(self.active);
        }
        let beside = self.split.as_ref()?.beside?;
        self.tabs
            .iter()
            .position(|t| t.preview.entity_id() == beside && t.second == second)
    }

    /// Makes a tab the active one; that of the pane left stays on screen.
    pub(super) fn focus_tab(&mut self, index: usize) {
        let left = self
            .tabs
            .get(self.active)
            .map(|t| (t.second, t.preview.entity_id()));
        self.active = index;
        if let (Some((second, id)), Some(split)) = (left, &mut self.split)
            && self.tabs[index].second != second
        {
            split.beside = Some(id);
        }
        self.settle();
    }

    /// One pane when the other has no tab left; a file on screen in each.
    pub(super) fn settle(&mut self) {
        let side = self.side();
        let other = self.tabs.iter().rfind(|t| t.second != side);
        if let (Some(split), Some(other)) = (&mut self.split, other) {
            let shown = |t: &Tab| t.second != side && Some(t.preview.entity_id()) == split.beside;
            if !self.tabs.iter().any(shown) {
                split.beside = Some(other.preview.entity_id());
            }
            return;
        }
        self.split = None;
        for tab in &mut self.tabs {
            tab.second = false;
        }
    }

    /// Two panes, the second one below the first or on its right.
    pub(super) fn divide(&mut self, down: bool, cx: &mut Context<Self>) {
        if let Some(split) = &mut self.split {
            if split.down != down {
                split.down = down;
                split.place.set(0.0);
            }
            return;
        }
        let size = cx.new(|_| PanelState::new(420.0, MIN, 4000.0));
        let resized = cx.subscribe(&size, |this: &mut Self, _, e: &PanelResized, cx| {
            if let Some(split) = &mut this.split
                && split.place.get() > 0.0
            {
                split.share = (e.size / split.place.get()).clamp(0.1, 0.9);
                cx.notify();
            }
        });
        self.split = Some(Split {
            down,
            beside: None,
            size,
            share: 0.5,
            place: Rc::default(),
            _resized: resized,
        });
    }

    /// Splits with the active file in the second pane, or turns the panes.
    pub(super) fn split_to(&mut self, down: bool, cx: &mut Context<Self>) {
        if self.split.is_some() {
            self.divide(down, cx);
            self.persist_later(cx);
            cx.notify();
        } else if self.tabs.len() > 1 {
            self.divide(down, cx);
            self.move_tab(self.active, true, cx);
        }
    }

    /// Moves a tab to a pane, where it is shown.
    pub(super) fn move_tab(&mut self, index: usize, second: bool, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        if self.split.is_none() || tab.second == second {
            return;
        }
        tab.second = second;
        self.active = index;
        self.settle();
        self.activate(self.active, cx);
    }

    /// Both files on screen, from the ones kept.
    pub(super) fn restore_split(&mut self, down: bool, beside: Option<usize>, cx: &mut Context<Self>) {
        self.divide(down, cx);
        let beside = beside
            .and_then(|i| self.tabs.get(i))
            .map(|t| t.preview.entity_id());
        if let Some(split) = &mut self.split {
            split.beside = beside;
        }
        self.settle();
    }

    /// The files open: one pane, or two.
    pub(super) fn panes(&self, narrow: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let split = self.split.as_ref().filter(|_| !narrow);
        let Some(split) = split else {
            return self.pane(self.active, None, cx);
        };
        let first = self.pane(self.shown_in(false)?, Some(false), cx)?;
        let second = self.pane(self.shown_in(true)?, Some(true), cx)?;
        let down = split.down;
        let place = split.place.get();
        if place > 0.0 {
            let wanted = (split.share * place).clamp(MIN, (place - MIN).max(MIN));
            if (split.size.read(cx).size() - wanted).abs() > 1.0 {
                split.size.update(cx, |s, cx| s.resize(wanted, cx));
            }
        }
        let (slot, this) = (split.place.clone(), cx.entity().downgrade());
        let measure = canvas(
            move |bounds, _, cx: &mut App| {
                let size = logical(if down {
                    bounds.size.height
                } else {
                    bounds.size.width
                });
                if (slot.get() - size).abs() > 1.0 {
                    slot.set(size);
                    let this = this.clone();
                    cx.defer(move |cx| {
                        let _ = this.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, (), _, _| {},
        );
        Some(
            div()
                .relative()
                .size_full()
                .child(measure.absolute().size_full())
                .child(Splitter::new(
                    "files-panes",
                    if down { Axis::Vertical } else { Axis::Horizontal },
                    PanelSide::Start,
                    &split.size,
                    msg!("files-split-size"),
                    first,
                    second,
                ))
                .into_any_element(),
        )
    }

    /// The tabs of a pane (`None`: all of them) over the file at `index`.
    fn pane(&self, index: usize, second: Option<bool>, cx: &mut Context<Self>) -> Option<AnyElement> {
        let preview = self.tabs.get(index)?.preview.clone();
        let focus = move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            if let Some(second) = second
                && this.side() != second
                && let Some(index) = this.shown_in(second)
            {
                this.activate(index, cx);
            }
        };
        Some(
            div()
                .id(if second == Some(true) {
                    "files-pane-second"
                } else {
                    "files-pane"
                })
                .flex()
                .flex_col()
                .size_full()
                .min_h_0()
                .capture_any_mouse_down(cx.listener(move |this, _, window, cx| focus(this, window, cx)))
                .capture_key_down(cx.listener(move |this, _, window, cx| focus(this, window, cx)))
                .child(self.tab_bar(index, second, cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .when_some(second, |d, second| {
                            d.on_drop(cx.listener(move |this, dragged: &DraggedTab, _, cx| {
                                this.receive(dragged.id(), second, cx);
                            }))
                        })
                        .child(preview),
                )
                .into_any_element(),
        )
    }

    /// A tab dropped on a pane.
    pub(super) fn receive(&mut self, id: &gpui::SharedString, second: bool, cx: &mut Context<Self>) {
        if let Some(index) = self.index_of(id) {
            self.move_tab(index, second, cx);
        }
    }
}
