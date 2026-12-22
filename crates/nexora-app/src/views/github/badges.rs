//! The badges of a GitHub repository: sync state and access.

use std::time::SystemTime;

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, div,
};
use nexora_core::clock::unix_millis;
use nexora_github::RunState;
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{StatusText, Tone};
use nexora_widgets::tooltip::tooltip;
use nexora_widgets::{Icon, IconSize};

use super::actions::{state_label, state_look};

use crate::github::{Level, Repo, SyncSource, SyncState};

/// The message and tone of a sync state.
pub(crate) fn sync_badge(repo: &Repo) -> (Msg, Tone) {
    let (id, tone) = match repo.sync {
        SyncState::Synced => ("SYNCED", Tone::Success),
        SyncState::Ahead => ("AHEAD", Tone::Info),
        SyncState::Behind => ("BEHIND", Tone::Warning),
        SyncState::Diverged => ("DIVERGED", Tone::Danger),
        SyncState::RemoteChangedSinceFetch => ("REMOTE_CHANGED_SINCE_FETCH", Tone::Warning),
        SyncState::NoUpstream => ("NO_UPSTREAM", Tone::Neutral),
        SyncState::Detached => ("DETACHED", Tone::Neutral),
        SyncState::Unknown => ("UNKNOWN", Tone::Neutral),
    };
    (
        Msg::dynamic(nexora_i18n::msg_prefix!("github-sync-"), id).arg("count", repo.remote_behind),
        tone,
    )
}

/// The message and tone of the access to a repository.
pub(crate) fn access_badge(repo: &Repo) -> (Msg, Tone) {
    match repo.level {
        Level::Accessible => (msg!("github-access-accessible"), Tone::Success),
        Level::Remote => (msg!("github-access-unverified"), Tone::Neutral),
        Level::Unavailable => {
            const KNOWN: [&str; 6] = [
                "archived",
                "forbidden",
                "network",
                "not_found",
                "org_restricted",
                "unknown",
            ];
            let msg = if KNOWN.contains(&repo.access.as_str()) {
                Msg::dynamic(nexora_i18n::msg_prefix!("github-access-"), &repo.access)
            } else {
                msg!("github-access-unavailable")
            };
            (msg, Tone::Danger)
        }
    }
}

/// Where the last runs of the current branch stand: an icon that says it.
pub(crate) fn ci(id: gpui::ElementId, state: RunState, cx: &App) -> impl IntoElement + use<> {
    let (icon, color) = state_look(state, cx.global::<Theme>());
    let state = t(&state_label(state), cx).to_string();
    let label = t(&msg!("github-ci-label", state = state), cx);
    div()
        .id(id)
        .flex_none()
        .accessible(Role::Image, label.clone())
        .tooltip(tooltip(Text::data(label), None))
        .child(Icon::new(icon).size(IconSize::Sm).color(color))
}

/// Where the sync state comes from, and when.
pub(crate) fn sync_source(repo: &Repo, cx: &App) -> String {
    let now = unix_millis(SystemTime::now());
    let format = Format::of(cx);
    match repo.sync_source {
        SyncSource::GitHub => format!(
            "{} {}",
            t(&msg!("github-sync-verified"), cx),
            format.relative(repo.verified_at, now)
        ),
        SyncSource::Fetch if repo.fetched_at > 0 => format!(
            "{} {}",
            t(&msg!("github-sync-fromFetch"), cx),
            format.relative(repo.fetched_at, now)
        ),
        SyncSource::Fetch => t(&msg!("github-sync-neverFetched"), cx).to_string(),
    }
}

/// The sync badge, the changes, and optionally the source.
pub(crate) fn sync(repo: &Repo, with_source: bool, cx: &App) -> impl IntoElement {
    let theme = cx.global::<Theme>();
    let (label, tone) = sync_badge(repo);
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .min_w_0()
                .gap(px(12.0))
                .child(StatusText::new(tone, label))
                .when(repo.changes > 0, |d| {
                    d.child(StatusText::new(
                        Tone::Warning,
                        msg!("github-sync-changes", count = repo.changes),
                    ))
                }),
        )
        .when(with_source, |d| {
            d.child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .truncate()
                    .child(sync_source(repo, cx)),
            )
        })
}

use gpui::prelude::FluentBuilder;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_badges_follow_the_state_and_the_access() {
        let mut repo = Repo {
            sync: SyncState::RemoteChangedSinceFetch,
            remote_behind: 2,
            ..Repo::default()
        };
        let (label, tone) = sync_badge(&repo);
        assert_eq!(label, msg!("github-sync-REMOTE_CHANGED_SINCE_FETCH", count = 2));
        assert_eq!(tone, Tone::Warning);
        repo.level = Level::Unavailable;
        repo.access = "org_restricted".into();
        assert_eq!(
            access_badge(&repo),
            (msg!("github-access-org_restricted"), Tone::Danger)
        );
        repo.access = "weird".into();
        assert_eq!(access_badge(&repo).0, msg!("github-access-unavailable"));
        repo.level = Level::Accessible;
        assert_eq!(access_badge(&repo).1, Tone::Success);
    }
}
