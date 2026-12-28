//! Pages without waiting: what is already on this computer is shown in the
//! first frame, then brought up to date behind it.

use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{AppContext, Context, Global, Task, Window};
use nexora_core::{AppError, ErrorCode};

use crate::github::{GitHubService, KeptAnswer};

/// How long a page may hold its first frame for what is on this computer:
/// long enough for the database, too short to be felt.
const FIRST_FRAME: Duration = Duration::from_millis(40);

/// The answers remembered at most.
const MAX_REMEMBERED: usize = 200;

type Pending<T> = Pin<Box<dyn Future<Output = T>>>;

/// Holds the frame for `task`, a moment at most.
fn hold<T: 'static>(task: Task<T>, cx: &gpui::App) -> Result<T, Pending<T>> {
    cx.foreground_executor()
        .block_with_timeout(FIRST_FRAME, task)
        .map_err(|rest| Box::pin(rest) as Pending<T>)
}

/// Gives the result of `task`, a quick read, to `then`: at once when `first`
/// (nothing is shown yet) and it comes in time, later otherwise.
pub(crate) fn settle<V: 'static, T: 'static>(
    view: &mut V,
    task: Task<T>,
    first: bool,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, T, &mut Context<V>) + 'static,
) {
    let pending: Pending<T> = if first {
        match hold(task, cx) {
            Ok(value) => {
                then(view, value, cx);
                cx.notify();
                return;
            }
            Err(rest) => rest,
        }
    } else {
        Box::pin(task)
    };
    cx.spawn(async move |this, cx| {
        let value = pending.await;
        let _ = this.update(cx, |this, cx| {
            then(this, value, cx);
            cx.notify();
        });
    })
    .detach();
}

/// Like [`settle`], for what needs the window.
pub(crate) fn settle_in<V: 'static, T: 'static>(
    view: &mut V,
    task: Task<T>,
    first: bool,
    window: &mut Window,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) {
    let pending: Pending<T> = if first {
        match hold(task, cx) {
            Ok(value) => {
                then(view, value, window, cx);
                cx.notify();
                return;
            }
            Err(rest) => rest,
        }
    } else {
        Box::pin(task)
    };
    cx.spawn_in(window, async move |this, cx| {
        let value = pending.await;
        let _ = this.update_in(cx, |this, window, cx| {
            then(this, value, window, cx);
            cx.notify();
        });
    })
    .detach();
}

/// GitHub could not answer now: what is shown is still the best known.
fn passing(e: &AppError) -> bool {
    matches!(
        e.code(),
        ErrorCode::GitHubOffline | ErrorCode::GitHubUnavailable | ErrorCode::GitHubRateLimited
    )
}

/// Reads something of GitHub for a page. When `first` (nothing is shown
/// yet), what was read the last time is given to `then` at once, however old;
/// GitHub is then asked, and `then` gets its answer.
pub(crate) fn github<V: 'static, T: Send + 'static>(
    view: &mut V,
    github: &GitHubService,
    first: bool,
    cx: &mut Context<V>,
    read: impl Fn(&GitHubService) -> Result<T, AppError> + Send + Sync + 'static,
    then: impl Fn(&mut V, Result<T, AppError>, &mut Context<V>) + 'static,
) {
    let read = Arc::new(read);
    if !first {
        ask(github.clone(), read, false, cx, then);
        return;
    }
    let (service, reader) = (github.clone(), read.clone());
    let task = cx.background_spawn(async move { service.kept(|g| reader(g)) });
    let service = github.clone();
    settle(view, task, true, cx, move |view, kept, cx| {
        let whole = kept.as_ref().is_some_and(|k| k.whole);
        if let Some(KeptAnswer { value, fresh, .. }) = kept {
            then(view, Ok(value), cx);
            if fresh {
                return;
            }
        }
        ask(service, read, whole, cx, then);
    });
}

/// Asks GitHub; `shown`: a failure that will pass leaves what is shown.
fn ask<V: 'static, T: Send + 'static>(
    service: GitHubService,
    read: Arc<impl Fn(&GitHubService) -> Result<T, AppError> + Send + Sync + 'static>,
    shown: bool,
    cx: &mut Context<V>,
    then: impl Fn(&mut V, Result<T, AppError>, &mut Context<V>) + 'static,
) {
    let task = cx.background_spawn(async move { read(&service) });
    cx.spawn(async move |this, cx| {
        let result = task.await;
        if shown && result.as_ref().is_err_and(passing) {
            return;
        }
        let _ = this.update(cx, |this, cx| {
            then(this, result, cx);
            cx.notify();
        });
    })
    .detach();
}

/// Like [`github`], for what needs the window.
pub(crate) fn github_in<V: 'static, T: Send + 'static>(
    view: &mut V,
    github: &GitHubService,
    first: bool,
    window: &mut Window,
    cx: &mut Context<V>,
    read: impl Fn(&GitHubService) -> Result<T, AppError> + Send + Sync + 'static,
    then: impl Fn(&mut V, Result<T, AppError>, &mut Window, &mut Context<V>) + 'static,
) {
    let read = Arc::new(read);
    if !first {
        ask_in(github.clone(), read, false, window, cx, then);
        return;
    }
    let (service, reader) = (github.clone(), read.clone());
    let task = cx.background_spawn(async move { service.kept(|g| reader(g)) });
    let service = github.clone();
    settle_in(view, task, true, window, cx, move |view, kept, window, cx| {
        let whole = kept.as_ref().is_some_and(|k| k.whole);
        if let Some(KeptAnswer { value, fresh, .. }) = kept {
            then(view, Ok(value), window, cx);
            if fresh {
                return;
            }
        }
        ask_in(service, read, whole, window, cx, then);
    });
}

/// Like [`ask`], for what needs the window.
fn ask_in<V: 'static, T: Send + 'static>(
    service: GitHubService,
    read: Arc<impl Fn(&GitHubService) -> Result<T, AppError> + Send + Sync + 'static>,
    shown: bool,
    window: &mut Window,
    cx: &mut Context<V>,
    then: impl Fn(&mut V, Result<T, AppError>, &mut Window, &mut Context<V>) + 'static,
) {
    let task = cx.background_spawn(async move { read(&service) });
    cx.spawn_in(window, async move |this, cx| {
        let result = task.await;
        if shown && result.as_ref().is_err_and(passing) {
            return;
        }
        let _ = this.update_in(cx, |this, window, cx| {
            then(this, result, window, cx);
            cx.notify();
        });
    })
    .detach();
}

/// The last answer of the slow local reads (Git, Docker…), by page: shown
/// again at once when the page comes back.
#[derive(Default)]
struct Remembered(HashMap<String, Rc<dyn Any>>);

impl Global for Remembered {}

/// What was last remembered as `key`.
pub(crate) fn recall<T: 'static>(key: &str, cx: &mut gpui::App) -> Option<Rc<T>> {
    let kept = cx.default_global::<Remembered>().0.get(key)?.clone();
    kept.downcast().ok()
}

/// Remembers `value` as `key`.
pub(crate) fn remember<T: 'static>(key: String, value: Rc<T>, cx: &mut gpui::App) {
    let kept = &mut cx.default_global::<Remembered>().0;
    if kept.len() >= MAX_REMEMBERED && !kept.contains_key(&key) {
        kept.clear();
    }
    kept.insert(key, value);
}

#[cfg(test)]
mod tests {
    use gpui::{IntoElement, Render, TestAppContext, div};

    use super::*;

    struct Page {
        shown: Option<u32>,
        reads: usize,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    #[gpui::test]
    fn a_quick_read_is_given_once(cx: &mut TestAppContext) {
        let (page, cx) = cx.add_window_view(|_, _| Page {
            shown: None,
            reads: 0,
        });
        for (first, value) in [(true, 1), (false, 2)] {
            page.update(cx, |page, cx| {
                let task = cx.background_spawn(async move { value });
                settle(page, task, first, cx, |page, value, _| {
                    page.shown = Some(value);
                    page.reads += 1;
                });
            });
            cx.run_until_parked();
            assert_eq!(page.read_with(cx, |p, _| p.shown), Some(value));
        }
        assert_eq!(page.read_with(cx, |p, _| p.reads), 2);
    }

    #[gpui::test]
    fn what_is_ready_is_in_the_first_frame(cx: &mut TestAppContext) {
        let (page, cx) = cx.add_window_view(|_, _| Page {
            shown: None,
            reads: 0,
        });
        page.update(cx, |page, cx| {
            settle(page, Task::ready(7), true, cx, |page, value, _| {
                page.shown = Some(value);
            });
            // Before anything else runs.
            assert_eq!(page.shown, Some(7));
        });
    }

    #[gpui::test]
    fn an_answer_is_remembered_by_its_key(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert!(recall::<u32>("git/a", cx).is_none());
            remember("git/a".into(), Rc::new(3_u32), cx);
            assert_eq!(recall::<u32>("git/a", cx).as_deref(), Some(&3));
            // Another key, or another kind, is not it.
            assert!(recall::<u32>("git/b", cx).is_none());
            assert!(recall::<String>("git/a", cx).is_none());
        });
    }
}
