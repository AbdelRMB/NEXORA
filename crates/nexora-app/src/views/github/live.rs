//! The view on screen follows GitHub: it is read again every minute, with
//! requests that cost nothing when nothing changed (`ETag`).

use std::time::Duration;

use gpui::{Context, Render, Task, Window};

/// How often a view on screen is read again.
pub(super) const EVERY: Duration = Duration::from_mins(1);

/// A view that follows GitHub while it is on screen.
pub(super) trait Live: Render + Sized + 'static {
    /// The next read, if one is planned.
    fn next(&mut self) -> &mut Option<Task<()>>;

    /// Reads it again; what is shown stays until then.
    fn reread(&mut self, cx: &mut Context<Self>);

    /// Plans the next read. Called when it is drawn: a view that is not on
    /// screen is not drawn, and its reads stop.
    fn keep_fresh(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.next().is_some() {
            return;
        }
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                let waits = this.update_in(cx, |this, window, cx| {
                    // Nobody looks at a window behind the others.
                    if !window.is_window_active() {
                        return true;
                    }
                    *this.next() = None;
                    this.reread(cx);
                    false
                });
                if !matches!(waits, Ok(true)) {
                    break;
                }
            }
        });
        *self.next() = Some(task);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{IntoElement, TestAppContext, div};

    use super::*;

    struct Counter {
        next: Option<Task<()>>,
        reads: usize,
    }

    impl Live for Counter {
        fn next(&mut self) -> &mut Option<Task<()>> {
            &mut self.next
        }

        fn reread(&mut self, cx: &mut Context<Self>) {
            self.reads += 1;
            cx.notify();
        }
    }

    impl Render for Counter {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.keep_fresh(window, cx);
            div()
        }
    }

    #[gpui::test]
    fn a_view_on_screen_is_read_again(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| Counter { next: None, reads: 0 });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.reads), 0);
        for reads in 1..=2 {
            cx.executor().advance_clock(EVERY);
            cx.run_until_parked();
            assert_eq!(view.read_with(cx, |v, _| v.reads), reads);
        }
    }
}
