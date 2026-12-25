//! The screenshots of the README, on made-up projects:
//! `cargo xtask screenshots`. They show no folder and no name of the
//! computer that takes them.
#![cfg(windows)]

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use nexora_e2e::{App, Control, Key, World};
use nexora_i18n::{Msg, msg};

/// The projects: name, files, subjects of the commits.
type Demo = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
);

const ROUTER: &str = "use crate::handlers;\nuse crate::Config;\n\n/// Every route of the shop.\npub fn routes(config: &Config) -> Router {\n    Router::new()\n        .get(\"/products\", handlers::products)\n        .get(\"/products/:id\", handlers::product)\n        .post(\"/orders\", handlers::order)\n        .with(config.limits)\n}\n";

const DEMOS: [Demo; 6] = [
    (
        "boutique-api",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"boutique-api\"\nversion = \"0.4.0\"\n",
            ),
            (
                "src/main.rs",
                "mod router;\n\nfn main() {\n    router::serve();\n}\n",
            ),
            ("src/router.rs", ROUTER),
        ],
        &[
            "feat: lister les produits",
            "feat: créer une commande",
            "fix: refuser une commande vide",
            "test: couvrir les remises",
            "docs: décrire les routes",
        ],
    ),
    (
        "atelier-web",
        &[
            (
                "package.json",
                "{ \"name\": \"atelier-web\", \"version\": \"1.2.0\" }\n",
            ),
            (
                "src/app.ts",
                "export const title = 'Atelier';\nexport function start(): void {\n  console.log(title);\n}\n",
            ),
        ],
        &["feat: nouvelle page d'accueil", "style: revoir les marges"],
    ),
    (
        "moteur-cartes",
        &[(
            "main.go",
            "package main\n\nfunc main() {\n\tprintln(\"cartes\")\n}\n",
        )],
        &["feat: dessiner les tuiles", "perf: garder les tuiles proches"],
    ),
    (
        "releves-meteo",
        &[(
            "releves.py",
            "def moyenne(valeurs):\n    return sum(valeurs) / len(valeurs)\n",
        )],
        &["feat: calculer les moyennes"],
    ),
    (
        "site-photo",
        &[("index.html", "<!doctype html>\n<title>Photos</title>\n")],
        &["feat: galerie", "fix: légendes sur mobile"],
    ),
    (
        "outils-cli",
        &[
            ("Cargo.toml", "[package]\nname = \"outils-cli\"\n"),
            ("src/main.rs", "fn main() {}\n"),
        ],
        &["chore: premier outil"],
    ),
];

const TASKS: [&str; 7] = [
    "Limiter les requêtes par client !haute @boutique-api demain",
    "Écrire les tests des remises @boutique-api",
    "Relire la page d'accueil #design @atelier-web",
    "Réduire le poids des images #perf @site-photo",
    "Mettre à jour les dépendances @outils-cli",
    "Importer les relevés de novembre @releves-meteo",
    "Préparer la version 0.5 !urgente @boutique-api",
];

fn make(world: &World) {
    for (name, files, commits) in DEMOS {
        let dir = world.repository(name);
        for (file, text) in files {
            World::write(&dir, file, text);
        }
        world.git(&dir, &["add", "."]);
        let mut journal = String::new();
        for subject in commits {
            let _ = writeln!(journal, "- {subject}");
            World::write(&dir, "JOURNAL.md", &journal);
            world.git(&dir, &["add", "."]);
            world.git(&dir, &["commit", "-q", "-m", subject]);
        }
    }
    let api = world.projects().join("boutique-api");
    world.git(&api, &["branch", "remises"]);
    let changed = ROUTER.replace(
        "        .post(\"/orders\", handlers::order)\n",
        "        .post(\"/orders\", handlers::order)\n        .get(\"/orders/:id\", handlers::order_status)\n",
    );
    World::write(&api, "src/router.rs", &changed);
    World::write(&api, "src/limits.rs", "pub const PER_MINUTE: u32 = 60;\n");
}

fn shot(app: &App, name: &str) {
    std::thread::sleep(Duration::from_millis(900));
    app.shot(name);
}

#[test]
#[ignore = "opens a window: cargo xtask screenshots"]
fn the_readme_shows_the_application() {
    // Paths are on screen: none of them may hold the name of the account.
    let root = PathBuf::from(std::env::var_os("PUBLIC").unwrap()).join("nexora-demo");
    let world = World::at(root.clone());
    make(&world);
    let app = world.start();
    let page = |nav: &Msg| app.click(Control::LINK, nav);
    page(&msg!("shell-nav-projects"));
    for (name, ..) in DEMOS {
        app.row(name);
    }
    app.click(Control::BUTTON, &msg!("ui-toast-dismiss"));

    page(&msg!("shell-nav-tasks"));
    for task in TASKS {
        app.fill(&app.t(&msg!("tasks-new")), task);
        app.press(Key::Enter);
    }
    app.click(Control::RADIO, &msg!("tasks-mode-board"));
    for (task, status) in [
        (
            "Limiter les requêtes par client",
            msg!("tasks-status-in_progress"),
        ),
        ("Relire la page d'accueil", msg!("tasks-status-review")),
        ("Importer les relevés de novembre", msg!("tasks-status-backlog")),
        ("Mettre à jour les dépendances", msg!("tasks-status-done")),
    ] {
        app.menu_of(&app.find(Control::BUTTON, task));
        app.click(Control::MENU_ITEM, &msg!("tasks-changeStatus"));
        app.click(Control::MENU_ITEM, &status);
    }
    shot(&app, "tasks");

    page(&msg!("shell-nav-projects"));
    shot(&app, "projects");
    app.open(&app.row("boutique-api"));
    app.click(Control::TAB, &msg!("views-project-tabs-files"));
    app.click_named(Control::TREE_ITEM, "src");
    app.click_named(Control::TREE_ITEM, "router.rs");
    shot(&app, "files");
    app.click(Control::TAB, &msg!("views-project-tabs-git"));
    app.click_named(Control::LIST_ITEM, "src/router.rs");
    shot(&app, "git");
    app.click(Control::TAB, &msg!("views-project-tabs-terminals"));
    app.click(Control::BUTTON, &msg!("terminal-new-label"));
    for (name, line) in [("Journal", "git log --oneline"), ("État", "git status")] {
        app.click(Control::RADIO, &msg!("terminal-project-commands"));
        app.click(Control::BUTTON, &msg!("terminal-commands-new"));
        app.fill(&app.t(&msg!("terminal-commands-name")), name);
        app.fill(&app.t(&msg!("terminal-commands-command")), line);
        app.click(Control::BUTTON, &msg!("terminal-commands-save"));
        app.click(Control::BUTTON, &msg!("terminal-commands-run", name = name));
        app.click(Control::RADIO, &msg!("terminal-consent-activeTerminal"));
        app.click(Control::BUTTON, &msg!("terminal-consent-run"));
        std::thread::sleep(Duration::from_millis(1500));
    }
    app.click(Control::RADIO, &msg!("terminal-project-terminals"));
    shot(&app, "terminals");

    page(&msg!("shell-nav-dashboard"));
    shot(&app, "dashboard");
    app.click(Control::BUTTON, &msg!("shell-palette-trigger"));
    app.type_text("remises");
    shot(&app, "palette");
    app.press(Key::Escape);

    page(&msg!("shell-nav-settings"));
    app.click_last(Control::LINK, &app.t(&msg!("settings-sections-appearance")));
    app.click(Control::RADIO, &msg!("settings-appearance-themeLight"));
    page(&msg!("shell-nav-projects"));
    shot(&app, "light");
    app.close();
    let _ = std::fs::remove_dir_all(root);
}
