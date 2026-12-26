//! The actions on projects run from a view (the list, the project view):
//! background work with its toast, confirmations, folder prompts, and the
//! entries of the project menu.

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, AppContext, Context, Entity, Subscription, Window};
use nexora_core::AppError;
use nexora_i18n::{Lang, Msg, Text, format, msg};
use nexora_projects::Project;
use nexora_ui::i18n::{language, t};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::name_dialog::{NameDialog, NameSpec, Named};
use crate::discovery::{MoveProgress, MoveReport, MoveStep};
use crate::projects::{Projects, UserStatus};

/// A view that runs project actions.
pub(crate) trait ActionHost: Sized + 'static {
    /// The actions.
    fn projects(&self) -> &Projects;
    /// Shows or drops the confirmation in progress.
    fn set_confirm(&mut self, dialog: Option<Entity<ConfirmDialog>>);
    /// Keeps a subscription for the life of the view.
    fn keep(&mut self, subscription: Subscription);
    /// Shows or drops the name dialog in progress.
    fn set_naming(&mut self, dialog: Option<Entity<NameDialog>>);
    /// The window shell (to open a terminal).
    fn shell(&self) -> gpui::WeakEntity<crate::shell::Shell>;
}

/// Opens a terminal in the folder of `project`, where the terminals are
/// shown.
pub(crate) fn open_terminal<V: ActionHost>(
    view: &V,
    project: &Project,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let (dir, id) = (std::path::PathBuf::from(&project.path), project.id.clone());
    if let Some(shell) = view.shell().upgrade() {
        shell.update(cx, |s, cx| s.open_terminal_in(dir, id, window, cx));
    }
}

pub(crate) fn ids_of(projects: &[Rc<Project>]) -> Vec<String> {
    projects.iter().map(|p| p.id.clone()).collect()
}

/// Runs `work` in the background, then shows its error or `done`.
pub(crate) fn run<V: ActionHost>(
    view: &V,
    work: impl FnOnce(Projects) -> Result<(), AppError> + Send + 'static,
    done: Option<Msg>,
    cx: &mut Context<V>,
) {
    let actions = view.projects().clone();
    let task = cx.background_spawn(async move { work(actions) });
    cx.spawn(async move |_, cx| {
        let result = task.await;
        cx.update(|cx| match result {
            Ok(()) => {
                if let Some(done) = done {
                    Toasts::success(done, ToastOptions::default(), cx);
                }
            }
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
        });
    })
    .detach();
}

/// Shows projects in the file explorer.
pub(crate) fn reveal<V: ActionHost>(view: &V, ids: Vec<String>, cx: &mut Context<V>) {
    run(
        view,
        move |a| ids.iter().try_for_each(|id| a.reveal(id)),
        None,
        cx,
    );
}

/// Pins or unpins projects.
pub(crate) fn set_favorites<V: ActionHost>(
    view: &V,
    projects: &[Rc<Project>],
    favorite: bool,
    cx: &mut Context<V>,
) {
    let ids = ids_of(projects);
    run(view, move |a| a.set_favorites(&ids, favorite), None, cx);
}

/// Gives a status to projects.
pub(crate) fn set_status<V: ActionHost>(
    view: &V,
    projects: &[Rc<Project>],
    status: UserStatus,
    cx: &mut Context<V>,
) {
    let ids = ids_of(projects);
    let count = ids.len();
    let done = match status {
        UserStatus::Active => msg!("projects-statusDone-active", count = count),
        UserStatus::Archived => msg!("projects-statusDone-archived", count = count),
        UserStatus::Hidden => msg!("projects-statusDone-hidden", count = count),
    };
    run(view, move |a| a.set_status(&ids, status), Some(done), cx);
}

/// Gives a tag to projects, or takes it away.
pub(crate) fn set_tag<V: ActionHost>(
    view: &V,
    projects: &[Rc<Project>],
    tag: String,
    add: bool,
    cx: &mut Context<V>,
) {
    let ids = ids_of(projects);
    run(view, move |a| a.set_tag(&ids, &tag, add), None, cx);
}

/// Opens a confirmation; `then` runs once confirmed, with the state of its
/// two checkboxes.
pub(crate) fn confirm<V: ActionHost>(
    view: &mut V,
    spec: Confirmation,
    window: &mut Window,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, [bool; 2], &mut Context<V>) + 'static,
) {
    let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
    let mut then = Some(then);
    view.keep(cx.subscribe(
        &dialog,
        move |this: &mut V, dialog, outcome: &ConfirmOutcome, cx| {
            this.set_confirm(None);
            if *outcome == ConfirmOutcome::Confirmed {
                let dialog = dialog.read(cx);
                let checked = [dialog.option_checked(), dialog.other_checked()];
                if let Some(then) = then.take() {
                    then(this, checked, cx);
                }
            }
            cx.notify();
        },
    ));
    view.set_confirm(Some(dialog));
    cx.notify();
}

/// "Remove from NEXORA": the folders stay on the disk.
pub(crate) fn ask_remove<V: ActionHost>(
    view: &mut V,
    projects: &[Rc<Project>],
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let count = projects.len();
    let title = match projects.first() {
        Some(p) if count == 1 => msg!("projects-remove-titleOne", name = p.title().to_string()),
        _ => msg!("projects-remove-titleMany", count = count),
    };
    let mut spec = Confirmation::new(title, msg!("projects-remove-confirm"));
    spec.danger = false;
    spec.description = Some(msg!("projects-remove-description", count = count).into());
    spec.consequences = vec![
        msg!("projects-remove-files").into(),
        msg!("projects-remove-later").into(),
    ];
    spec.option = Some((msg!("projects-remove-forget", count = count).into(), true));
    spec.other = Some((msg!("projects-remove-content", count = count).into(), false));
    let ids = ids_of(projects);
    confirm(view, spec, window, cx, move |this, [forget, content], cx| {
        run(
            this,
            move |a| a.remove(&ids, forget, content),
            Some(msg!("projects-remove-done", count = count)),
            cx,
        );
    });
}

/// "Delete from this computer": the folder goes to the recycle bin once
/// its name is typed.
pub(crate) fn ask_delete<V: ActionHost>(
    view: &mut V,
    project: &Project,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let mut spec = Confirmation::new(
        msg!("projects-delete-title", name = project.title().to_string()),
        msg!("projects-delete-confirm"),
    );
    spec.description = Some(Text::data(project.path.clone()));
    spec.consequences = vec![
        msg!("projects-delete-recycleBin").into(),
        msg!("projects-delete-localWork").into(),
        msg!("projects-delete-github").into(),
    ];
    spec.confirmation_text = Some(project.name.clone().into());
    let (id, name) = (project.id.clone(), project.title().to_string());
    confirm(view, spec, window, cx, move |this, _, cx| {
        run(
            this,
            move |a| a.delete_from_disk(&id),
            Some(msg!("projects-delete-done", name = name)),
            cx,
        );
    });
}

/// The confirmation of a move of `projects` (name, folder) to `folder`.
pub(crate) fn move_confirmation(projects: &[(String, String)], folder: &Path) -> Confirmation {
    let title = match projects {
        [(name, _)] => msg!("projects-move-titleOne", name = name.clone()),
        _ => msg!("projects-move-titleMany", count = projects.len()),
    };
    let mut spec = Confirmation::new(title, msg!("projects-move-confirm"));
    spec.danger = false;
    let target = match projects {
        [(_, path)] => folder.join(Path::new(path).file_name().unwrap_or_default()),
        _ => folder.to_path_buf(),
    };
    spec.description = Some(msg!("projects-move-to", folder = target.display().to_string()).into());
    spec.consequences = vec![
        msg!("projects-move-links").into(),
        msg!("projects-move-close").into(),
        msg!("projects-move-otherDrive").into(),
    ];
    spec
}

/// How often the progress of a move is drawn.
const MOVE_REFRESH: Duration = Duration::from_millis(100);

/// The title, the details and the filled fraction shown for `step`.
fn describe_move(step: &MoveStep, lang: Lang) -> (Msg, Msg, Option<f64>) {
    let title = if step.count > 1 {
        msg!(
            "projects-move-runningMany",
            name = step.name.clone(),
            index = step.index,
            count = step.count
        )
    } else {
        msg!("projects-move-running", name = step.name.clone())
    };
    if step.total == 0 {
        return (title, msg!("projects-move-preparing"), None);
    }
    if step.done >= step.total {
        return (title, msg!("projects-move-finishing"), Some(1.0));
    }
    let details = msg!(
        "projects-move-copied",
        done = format::bytes(step.done, lang),
        total = format::bytes(step.total, lang),
        percent = step.done.saturating_mul(100) / step.total
    );
    #[allow(clippy::cast_precision_loss, reason = "a fraction to draw")]
    let fraction = step.done as f64 / step.total as f64;
    (title, details, Some(fraction))
}

/// Moves projects to the folder of the repositories, with a progress bar in
/// the corner of the window, then says what was done.
pub(crate) fn run_move(projects: Projects, ids: Vec<String>, cx: &mut App) {
    let progress = MoveProgress::default();
    let shown = progress.clone();
    let task = cx.background_spawn(async move { projects.move_to_folder(&ids, &progress) });
    let toast = Toasts::progress(msg!("projects-move-preparing"), ToastOptions::default(), cx);
    let drawing = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(MOVE_REFRESH).await;
            let step = shown.step();
            if step.name.is_empty() {
                continue;
            }
            cx.update(|cx| {
                let (title, details, fraction) = describe_move(&step, language(cx));
                Toasts::progress_update(toast, fraction, Some(title.into()), cx);
                Toasts::describe(toast, Some(details.into()), cx);
            });
        }
    });
    cx.spawn(async move |cx| {
        let result = task.await;
        drop(drawing);
        cx.update(|cx| {
            Toasts::dismiss(toast, cx);
            announce_move(result, cx);
        });
    })
    .detach();
}

/// Says what a move did.
fn announce_move(result: Result<MoveReport, AppError>, cx: &mut App) {
    let report = match result {
        Ok(report) => report,
        Err(e) => {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            return;
        }
    };
    if report.moved > 0 {
        Toasts::success(
            msg!("projects-move-done", count = report.moved),
            ToastOptions::default(),
            cx,
        );
    }
    if report.left > 0 {
        Toasts::info(
            msg!("projects-move-left", count = report.left),
            ToastOptions::default(),
            cx,
        );
    }
    if let Some(e) = report.error {
        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
    }
}

/// "Move to the repositories folder", for the projects outside it.
fn ask_move<V: ActionHost>(view: &mut V, projects: &[Rc<Project>], window: &mut Window, cx: &mut Context<V>) {
    let folder = view.projects().repositories_folder();
    let moving: Vec<&Rc<Project>> = projects
        .iter()
        .filter(|p| super::menus::outside(&folder, &p.path))
        .collect();
    let named: Vec<(String, String)> = moving
        .iter()
        .map(|p| (p.title().to_string(), p.path.clone()))
        .collect();
    let ids: Vec<String> = moving.iter().map(|p| p.id.clone()).collect();
    let spec = move_confirmation(&named, &folder);
    confirm(view, spec, window, cx, move |this, _, cx| {
        run_move(this.projects().clone(), ids, cx);
    });
}

/// Asks for a folder, then `then` with its path.
pub(crate) fn choose_folder<V: 'static>(
    prompt: &Msg,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, String, &mut Context<V>) + 'static,
) {
    if let Some(folder) = crate::startup::e2e_pick() {
        let folder = folder.to_string_lossy().into_owned();
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |this, cx| then(this, folder, cx));
        })
        .detach();
        return;
    }
    let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(t(prompt, cx)),
    });
    cx.spawn(async move |this, cx| {
        let Ok(Ok(Some(paths))) = paths.await else {
            return;
        };
        let Some(path) = paths.into_iter().next() else {
            return;
        };
        let _ = this.update(cx, |this, cx| then(this, path.to_string_lossy().into_owned(), cx));
    })
    .detach();
}

/// Points a missing project to the folder it moved to.
pub(crate) fn locate<V: ActionHost>(project: &Project, cx: &mut Context<V>) {
    let id = project.id.clone();
    let prompt = msg!("projects-locate-dialog", name = project.title().to_string());
    choose_folder(&prompt, cx, move |this: &mut V, path, cx| {
        run(
            this,
            move |a| a.relocate(&id, &path),
            Some(msg!("projects-locate-done")),
            cx,
        );
    });
}

/// Runs the entry `id` of the menu of `targets` (see
/// [`super::menus::project_entries`]).
pub(crate) fn choose<V: ActionHost>(
    view: &mut V,
    id: &str,
    targets: &[Rc<Project>],
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let Some(first) = targets.first().cloned() else {
        return;
    };
    match id {
        "locate" => locate(&first, cx),
        "explorer" => reveal(view, ids_of(targets), cx),
        "terminal" => open_terminal(view, &first, window, cx),
        "window" => {
            if let (Some(shell), Ok(id)) = (view.shell().upgrade(), uuid::Uuid::parse_str(&first.id)) {
                let services = shell.read(cx).services().clone();
                crate::windows::open_project(services, id, cx);
            }
        }
        "favorite" => {
            let all = targets.iter().all(|p| p.favorite);
            set_favorites(view, targets, !all, cx);
        }
        "restore" => set_status(view, targets, UserStatus::Active, cx),
        "archive" => set_status(view, targets, UserStatus::Archived, cx),
        "hide" => set_status(view, targets, UserStatus::Hidden, cx),
        "exclude" => {
            let id = first.id.clone();
            run(
                view,
                move |a| a.exclude(&id),
                Some(msg!("projects-exclude-done")),
                cx,
            );
        }
        "move" => ask_move(view, targets, window, cx),
        "new-tag" => ask_new_tag(view, targets, window, cx),
        "remove" => ask_remove(view, targets, window, cx),
        "delete" => ask_delete(view, &first, window, cx),
        other => {
            if let Some(tag) = other.strip_prefix("tag:") {
                let add = !targets.iter().all(|p| p.tags.iter().any(|t| t.id == tag));
                set_tag(view, targets, tag.to_string(), add, cx);
            }
        }
    }
}

/// Asks for a name; `then` runs with it once confirmed.
pub(crate) fn ask_name<V: ActionHost>(
    view: &mut V,
    spec: NameSpec,
    window: &mut Window,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, String, &mut Context<V>) + 'static,
) {
    let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
    let mut then = Some(then);
    view.keep(cx.subscribe(&dialog, move |this: &mut V, _, named: &Named, cx| {
        this.set_naming(None);
        if let (Some(name), Some(then)) = (named.0.clone(), then.take()) {
            then(this, name, cx);
        }
        cx.notify();
    }));
    view.set_naming(Some(dialog));
    cx.notify();
}

/// Longest tag name typed in the dialog.
const MAX_TAG_NAME: usize = 40;

/// Creates a tag and gives it to the projects.
pub(crate) fn ask_new_tag<V: ActionHost>(
    view: &mut V,
    projects: &[Rc<Project>],
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let spec = NameSpec {
        title: msg!("projects-tags-newTitle"),
        description: None,
        label: msg!("projects-tags-name"),
        confirm: msg!("projects-tags-create"),
        max: MAX_TAG_NAME,
        note: None,
        option: None,
        check: None,
    };
    let ids = ids_of(projects);
    ask_name(view, spec, window, cx, move |this, name, cx| {
        run(this, move |a| a.create_tag(&name, &ids).map(|_| ()), None, cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_tells_where_it_is() {
        let mut step = MoveStep {
            name: "app".into(),
            index: 1,
            count: 1,
            ..MoveStep::default()
        };
        let (title, details, fraction) = describe_move(&step, Lang::En);
        assert_eq!(title.key(), "projects-move-running");
        assert_eq!((details.key(), fraction), ("projects-move-preparing", None));
        (step.count, step.done, step.total) = (3, 1024, 4096);
        let (title, details, fraction) = describe_move(&step, Lang::En);
        assert_eq!(title.key(), "projects-move-runningMany");
        assert_eq!((details.key(), fraction), ("projects-move-copied", Some(0.25)));
        step.done = 4096;
        let (_, details, fraction) = describe_move(&step, Lang::En);
        assert_eq!((details.key(), fraction), ("projects-move-finishing", Some(1.0)));
    }
}
