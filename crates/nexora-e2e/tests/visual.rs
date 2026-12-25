//! The main screens, in both themes, against the images accepted before:
//! `cargo xtask visual --accept`, a change, then `cargo xtask visual`. The
//! images stay on the computer: they depend on its screen and its fonts.
#![cfg(windows)]

use std::path::PathBuf;
use std::time::Duration;

use nexora_e2e::visual::{self, Difference};
use nexora_e2e::{App, Control, World};
use nexora_i18n::{Msg, msg};

/// Checks one screen at a time; what changed is told at the end.
struct Screens {
    folder: PathBuf,
    accept: bool,
    theme: &'static str,
    /// What changes at every run.
    varying: Vec<String>,
    changed: Vec<String>,
}

impl Screens {
    fn check(&mut self, app: &App, name: &str) {
        let name = format!("{name}-{}.png", self.theme);
        let image = app.settled(&self.varying);
        let accepted = self.folder.join("accepted").join(&name);
        if self.accept {
            visual::write(&accepted, &image);
            return;
        }
        let Some(before) = visual::read(&accepted) else {
            self.changed.push(format!("{name}: never accepted"));
            return;
        };
        match visual::difference(&before, &image) {
            None => {}
            Some(Difference::Size) => self
                .changed
                .push(format!("{name}: accepted with another window size")),
            Some(Difference::Pixels(count, marked)) => {
                visual::write(&self.folder.join("current").join(&name), &image);
                visual::write(&self.folder.join("changes").join(&name), &marked);
                self.changed.push(format!("{name}: {count} pixels"));
            }
        }
    }
}

#[test]
#[ignore = "opens a window: cargo xtask visual"]
fn the_main_screens_look_the_same() {
    let folder = PathBuf::from(std::env::var_os("NEXORA_VISUAL").expect("run `cargo xtask visual`"));
    for old in ["current", "changes"] {
        let _ = std::fs::remove_dir_all(folder.join(old));
    }
    let world = World::at_fixed_place();
    let demo = world.repository("demo");
    let commit = world.git(&demo, &["rev-parse", "--short=7", "HEAD"]);
    let mut screens = Screens {
        folder,
        accept: std::env::var_os("NEXORA_VISUAL_ACCEPT").is_some(),
        theme: "dark",
        varying: vec![commit],
        changed: Vec::new(),
    };
    let app = world.start();
    let page = |nav: &Msg| app.click(Control::LINK, nav);
    page(&msg!("shell-nav-projects"));
    app.row("demo");
    // The message about the project found.
    app.click(Control::BUTTON, &msg!("ui-toast-dismiss"));
    for (theme, choice) in [
        ("dark", msg!("settings-appearance-themeDark")),
        ("light", msg!("settings-appearance-themeLight")),
    ] {
        screens.theme = theme;
        page(&msg!("shell-nav-settings"));
        app.click_last(Control::LINK, &app.t(&msg!("settings-sections-appearance")));
        app.click(Control::RADIO, &choice);
        std::thread::sleep(Duration::from_millis(500));
        screens.check(&app, "settings-appearance");
        for (name, nav) in [
            ("dashboard", msg!("shell-nav-dashboard")),
            ("projects", msg!("shell-nav-projects")),
            ("github", msg!("shell-nav-github")),
            ("terminals", msg!("shell-nav-terminals")),
            ("tasks", msg!("shell-nav-tasks")),
            ("notes", msg!("shell-nav-notes")),
            ("snippets", msg!("shell-nav-snippets")),
        ] {
            page(&nav);
            screens.check(&app, name);
        }
        page(&msg!("shell-nav-projects"));
        app.open(&app.row("demo"));
        for (name, tab) in [
            ("project", msg!("views-project-tabs-overview")),
            ("project-files", msg!("views-project-tabs-files")),
            ("project-git", msg!("views-project-tabs-git")),
            ("project-settings", msg!("views-project-tabs-settings")),
        ] {
            app.click(Control::TAB, &tab);
            screens.check(&app, name);
        }
    }
    app.close();
    assert_eq!(screens.changed, Vec::<String>::new());
}
