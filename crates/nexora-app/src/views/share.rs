//! The entries of a menu that share a thing with a team, or stop.

use gpui::App;
use nexora_i18n::{Msg, msg};
use nexora_widgets::IconName;
use nexora_widgets::menu::{MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};

use crate::sync::{Shared, Sync};

/// One entry for each team; nothing without a team.
pub(crate) fn entries(sync: &Sync, what: Shared, id: &str) -> Vec<MenuEntry> {
    let teams = sync.teams(what, id).unwrap_or_default();
    teams
        .into_iter()
        .map(|(team, on)| {
            let (action, label) = if on {
                ("unshare", msg!("sync-unshare", name = team.name))
            } else {
                ("share", msg!("sync-share", name = team.name))
            };
            MenuItem::new(format!("{action}:{}", team.id), label)
                .icon(IconName::Users)
                .into()
        })
        .collect()
}

/// Does what an entry of [`entries`] says; `false` when it is another one.
pub(crate) fn chosen(sync: &Sync, what: Shared, id: &str, action: &str, cx: &App) -> bool {
    let (space, on) = match action.split_once(':') {
        Some(("share", space)) => (space.to_string(), true),
        Some(("unshare", space)) => (space.to_string(), false),
        _ => return false,
    };
    let (sync, id) = (sync.clone(), id.to_string());
    let task = cx
        .background_executor()
        .spawn(async move { sync.share(&space, what, &id, on) });
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| match result {
            Ok(()) if on => Toasts::success(msg!("sync-shared"), ToastOptions::default(), cx),
            Ok(()) => Toasts::success(msg!("sync-unshared"), ToastOptions::default(), cx),
            Err(e) => Toasts::error(Msg::error(&e), ToastOptions::default(), cx),
        });
    })
    .detach();
    true
}
