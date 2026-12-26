//! The screenshots of the README, on made-up projects:
//! `cargo xtask screenshots`. They show no folder and no name of the
//! computer that takes them.
#![cfg(windows)]

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use nexora_e2e::{App, Control, Key, World};
use nexora_i18n::{Lang, Msg, msg};

/// The projects: name, files, subjects of the commits.
type Demo = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
);

const ROUTER: &str = "use crate::handlers;\nuse crate::Config;\n\n/// Every route of the shop.\npub fn routes(config: &Config) -> Router {\n    Router::new()\n        .get(\"/products\", handlers::products)\n        .get(\"/products/:id\", handlers::product)\n        .post(\"/orders\", handlers::order)\n        .with(config.limits)\n}\n";

const DEMOS_FR: [Demo; 6] = [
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

const DEMOS_EN: [Demo; 6] = [
    (
        "shop-api",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"shop-api\"\nversion = \"0.4.0\"\n",
            ),
            (
                "src/main.rs",
                "mod router;\n\nfn main() {\n    router::serve();\n}\n",
            ),
            ("src/router.rs", ROUTER),
        ],
        &[
            "feat: list the products",
            "feat: create an order",
            "fix: refuse an empty order",
            "test: cover the discounts",
            "docs: describe the routes",
        ],
    ),
    (
        "studio-web",
        &[
            (
                "package.json",
                "{ \"name\": \"studio-web\", \"version\": \"1.2.0\" }\n",
            ),
            (
                "src/app.ts",
                "export const title = 'Studio';\nexport function start(): void {\n  console.log(title);\n}\n",
            ),
        ],
        &["feat: new home page", "style: adjust the margins"],
    ),
    (
        "map-engine",
        &[(
            "main.go",
            "package main\n\nfunc main() {\n\tprintln(\"maps\")\n}\n",
        )],
        &["feat: draw the tiles", "perf: keep the nearby tiles"],
    ),
    (
        "weather-logs",
        &[(
            "readings.py",
            "def average(values):\n    return sum(values) / len(values)\n",
        )],
        &["feat: compute the averages"],
    ),
    (
        "photo-site",
        &[("index.html", "<!doctype html>\n<title>Photos</title>\n")],
        &["feat: gallery", "fix: captions on mobile"],
    ),
    (
        "cli-tools",
        &[
            ("Cargo.toml", "[package]\nname = \"cli-tools\"\n"),
            ("src/main.rs", "fn main() {}\n"),
        ],
        &["chore: first tool"],
    ),
];

const TASKS_FR: [&str; 7] = [
    "Limiter les requêtes par client !haute @boutique-api demain",
    "Écrire les tests des remises @boutique-api",
    "Relire la page d'accueil #design @atelier-web",
    "Réduire le poids des images #perf @site-photo",
    "Mettre à jour les dépendances @outils-cli",
    "Importer les relevés de novembre @releves-meteo",
    "Préparer la version 0.5 !urgente @boutique-api",
];

const TASKS_EN: [&str; 7] = [
    "Limit the requests per client !high @shop-api tomorrow",
    "Write the tests of the discounts @shop-api",
    "Proofread the home page #design @studio-web",
    "Make the images lighter #perf @photo-site",
    "Update the dependencies @cli-tools",
    "Import the November readings @weather-logs",
    "Prepare version 0.5 !urgent @shop-api",
];

/// What the screenshots show, in the language of the run.
struct Story {
    demos: &'static [Demo],
    tasks: &'static [&'static str],
    /// The titles of the tasks that change status: in progress, in review,
    /// backlog, done.
    moved: [&'static str; 4],
    /// The project opened, and a branch of it.
    project: &'static str,
    branch: &'static str,
    /// The names of the two saved commands.
    commands: [&'static str; 2],
}

const FRENCH: Story = Story {
    demos: &DEMOS_FR,
    tasks: &TASKS_FR,
    moved: [
        "Limiter les requêtes par client",
        "Relire la page d'accueil",
        "Importer les relevés de novembre",
        "Mettre à jour les dépendances",
    ],
    project: "boutique-api",
    branch: "remises",
    commands: ["Journal", "État"],
};

const ENGLISH: Story = Story {
    demos: &DEMOS_EN,
    tasks: &TASKS_EN,
    moved: [
        "Limit the requests per client",
        "Proofread the home page",
        "Import the November readings",
        "Update the dependencies",
    ],
    project: "shop-api",
    branch: "discounts",
    commands: ["Log", "Status"],
};

fn make(world: &World, story: &Story) {
    for (name, files, commits) in story.demos {
        let dir = world.repository(name);
        for (file, text) in *files {
            World::write(&dir, file, text);
        }
        world.git(&dir, &["add", "."]);
        let mut journal = String::new();
        for subject in *commits {
            let _ = writeln!(journal, "- {subject}");
            World::write(&dir, "JOURNAL.md", &journal);
            world.git(&dir, &["add", "."]);
            world.git(&dir, &["commit", "-q", "-m", subject]);
        }
    }
    let api = world.projects().join(story.project);
    world.git(&api, &["branch", story.branch]);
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
    let story = if nexora_e2e::language() == Lang::Fr {
        &FRENCH
    } else {
        &ENGLISH
    };
    make(&world, story);
    let app = world.start();
    let page = |nav: &Msg| app.page(nav);
    page(&msg!("shell-nav-projects"));
    for (name, ..) in story.demos {
        app.row(name);
    }
    app.click(Control::BUTTON, &msg!("ui-toast-dismiss"));

    page(&msg!("shell-nav-tasks"));
    for task in story.tasks {
        app.fill(&app.t(&msg!("tasks-new")), task);
        app.press(Key::Enter);
    }
    app.click(Control::RADIO, &msg!("tasks-mode-board"));
    let statuses = [
        msg!("tasks-status-in_progress"),
        msg!("tasks-status-review"),
        msg!("tasks-status-backlog"),
        msg!("tasks-status-done"),
    ];
    for (task, status) in story.moved.into_iter().zip(statuses) {
        app.menu_of(&app.find(Control::BUTTON, task));
        app.click(Control::MENU_ITEM, &msg!("tasks-changeStatus"));
        app.click(Control::MENU_ITEM, &status);
    }
    shot(&app, "tasks");

    page(&msg!("shell-nav-projects"));
    shot(&app, "projects");
    app.open(&app.row(story.project));
    app.click(Control::LINK, &msg!("views-project-tabs-files"));
    app.click_named(Control::TREE_ITEM, "src");
    app.click_named(Control::TREE_ITEM, "router.rs");
    shot(&app, "files");
    app.click(Control::LINK, &msg!("views-project-tabs-git"));
    app.click_named(Control::LIST_ITEM, "src/router.rs");
    shot(&app, "git");
    app.click(Control::LINK, &msg!("views-project-tabs-terminals"));
    app.click(Control::BUTTON, &msg!("terminal-new-label"));
    for (name, line) in story
        .commands
        .into_iter()
        .zip(["git log --oneline", "git status"])
    {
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
    app.type_text(story.branch);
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
