//! What runs from the Files tab: the file shown, the commands saved for the
//! project and those found in its files, in a terminal of NEXORA (asked
//! before each run like everywhere else).

use gpui::{AppContext, Context, Entity, Pixels, Point, Window};
use nexora_i18n::{Text, msg};
use nexora_terminal::suggest::Suggestion;
use nexora_widgets::IconName;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};

use super::FilesView;
use crate::terminals::Runnable;
use crate::views::git::model::split_path;

/// The command line that runs a file, from the root of its project.
pub(super) fn file_command(path: &str) -> Option<String> {
    let windows = path.replace('/', "\\");
    let extension = path.rsplit_once('.')?.1.to_ascii_lowercase();
    let line = match extension.as_str() {
        "py" => format!("python \"{windows}\""),
        "js" | "mjs" | "cjs" => format!("node \"{windows}\""),
        "ts" | "mts" => format!("npx tsx \"{windows}\""),
        "ps1" => format!("powershell -NoProfile -File \"{windows}\""),
        "bat" | "cmd" => format!("cmd /c \"{windows}\""),
        "sh" => format!("bash \"{path}\""),
        "rb" => format!("ruby \"{windows}\""),
        "go" => format!("go run \"{windows}\""),
        "php" => format!("php \"{windows}\""),
        _ => return None,
    };
    Some(line)
}

/// Runs the file at `path`, from the root of its project.
fn file_run(path: &str) -> Option<Suggestion> {
    Some(Suggestion {
        name: split_path(path).1.to_string(),
        command: file_command(path)?,
        dir: String::new(),
        source: "file".into(),
    })
}

impl FilesView {
    pub(super) fn run_file(&self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(run) = file_run(path) {
            crate::shell::run_in_terminal(&self.project, Runnable::Detected(run), window, cx);
        }
    }

    /// Lists what can run, then opens the menu at `at`.
    pub(super) fn open_runs(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let (terminal, project) = (self.terminal.clone(), self.project.clone());
        let task = cx.background_spawn(async move {
            let saved = terminal.store().commands(&project).unwrap_or_default();
            let found = terminal.suggested_commands(&project).unwrap_or_default();
            (saved, found)
        });
        let file = self
            .active_preview()
            .map(|p| p.read(cx).path().to_string())
            .filter(|p| !p.is_empty());
        cx.spawn_in(window, async move |this, cx| {
            let (saved, found) = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let mut entries: Vec<MenuEntry> = Vec::new();
                let mut runs = Vec::new();
                let mut add = |label: Text, icon: IconName, what: Runnable, entries: &mut Vec<MenuEntry>| {
                    entries.push(
                        MenuItem::new(format!("run-{}", runs.len()), label)
                            .icon(icon)
                            .into(),
                    );
                    runs.push(what);
                };
                if let Some(run) = file.as_deref().and_then(file_run) {
                    add(
                        msg!("files-runFile", name = run.name.clone()).into(),
                        IconName::Play,
                        Runnable::Detected(run),
                        &mut entries,
                    );
                }
                if !saved.is_empty() {
                    entries.push(MenuEntry::Label(msg!("files-runSaved").into()));
                    for command in saved {
                        add(
                            Text::data(command.name),
                            IconName::SquareTerminal,
                            Runnable::Saved(command.id),
                            &mut entries,
                        );
                    }
                }
                if !found.is_empty() {
                    entries.push(MenuEntry::Label(msg!("files-runFound").into()));
                    for suggestion in found {
                        add(
                            Text::data(format!("{} · {}", suggestion.name, suggestion.source)),
                            IconName::SquareTerminal,
                            Runnable::Detected(suggestion),
                            &mut entries,
                        );
                    }
                }
                if entries.is_empty() {
                    entries.push(
                        MenuItem::new("none", msg!("files-runNothing"))
                            .disabled(true)
                            .into(),
                    );
                }
                this.runs = runs;
                this.run_menu.update(cx, |m, cx| {
                    m.set_entries(entries, cx);
                    m.open_at(at, window, cx);
                });
            });
        })
        .detach();
    }

    pub(super) fn on_run(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(what) = chosen
            .0
            .strip_prefix("run-")
            .and_then(|i| i.parse::<usize>().ok())
            .and_then(|i| self.runs.get(i).cloned())
        else {
            return;
        };
        crate::shell::run_in_terminal(&self.project, what, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::file_command;

    #[test]
    fn a_file_runs_with_its_interpreter() {
        assert_eq!(
            file_command("tools/build.py").as_deref(),
            Some(r#"python "tools\build.py""#)
        );
        assert_eq!(
            file_command("a.PS1").as_deref(),
            Some(r#"powershell -NoProfile -File "a.PS1""#)
        );
        assert_eq!(file_command("run.sh").as_deref(), Some(r#"bash "run.sh""#));
        assert_eq!(file_command("src/main.rs"), None);
        assert_eq!(file_command("Makefile"), None);
    }
}
