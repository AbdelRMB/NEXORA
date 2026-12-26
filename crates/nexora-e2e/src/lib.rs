//! Starts the real `nexora.exe` on throwaway folders and a simulated
//! GitHub, then drives it as a user of a screen reader would: elements are
//! found by their role and their name in the language of the run.
//!
//! Input is posted to the window under test only. Nothing of the user is
//! read or changed: their data, vault, Git identity and projects are out of
//! reach.

#![cfg(windows)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "a test tool: a failure stops the scenario"
)]

pub mod computer;
mod docker;
pub mod forge;

pub mod visual;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use nexora_github::fake::{self, FakeGitHub};
use nexora_i18n::{Catalog, Lang, Msg};
use nexora_platform::automation::{Automation, Window, windows_of};
pub use nexora_platform::automation::{Bounds, Control, Element, Image, Key};
use nexora_updates::catalogue::{self, Rating, Ratings};
use nexora_updates::manifest::SecretKey;

/// Longest wait for something to appear.
const PATIENCE: Duration = Duration::from_secs(25);
/// Between two looks at the window.
const LOOK: Duration = Duration::from_millis(100);

/// The languages the scenarios run in: `NEXORA_E2E_LANG` (`en`, `fr`,
/// `en-XA`), or English.
pub fn language() -> Lang {
    match std::env::var("NEXORA_E2E_LANG").as_deref() {
        Ok("fr") => Lang::Fr,
        Ok("en-XA") => Lang::Pseudo,
        _ => Lang::En,
    }
}

/// The folders, the repositories and the GitHub of a scenario.
pub struct World {
    root: PathBuf,
    /// Removes the folder at the end.
    temporary: Option<tempfile::TempDir>,
    /// The simulated GitHub.
    docker: docker::FakeDocker,
    forge: forge::FakeForge,
    pub github: FakeGitHub,
    /// The catalogue of extensions: its address and its key.
    catalogue: Option<(String, String)>,
    /// Whether the application says it comes from the Microsoft Store.
    pub store: bool,
}

impl std::fmt::Debug for World {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("World")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

/// The applications started, to tell them apart.
static RUNS: AtomicU32 = AtomicU32::new(0);

impl World {
    /// Empty folders, and a GitHub with the repository `octo/demo`.
    pub fn new() -> Self {
        let temporary = tempfile::tempdir().unwrap();
        Self::in_folder(temporary.path().to_path_buf(), Some(temporary))
    }

    /// The same, in a folder with the same name at every run: what shows
    /// its path does not change, and the times of the last hour are "now".
    /// One at a time.
    pub fn at_fixed_place() -> Self {
        Self::at(std::env::temp_dir().join("nexora-visual"))
    }

    /// In `root`, emptied first.
    pub fn at(root: PathBuf) -> Self {
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir(&root).unwrap();
        Self::in_folder(root, None)
    }

    fn in_folder(root: PathBuf, temporary: Option<tempfile::TempDir>) -> Self {
        for dir in ["data", "projects", "home"] {
            std::fs::create_dir(root.join(dir)).unwrap();
        }
        std::fs::write(
            root.join("gitconfig"),
            "[user]\n\tname = Test\n\temail = test@example.com\n[init]\n\tdefaultBranch = main\n",
        )
        .unwrap();
        let docker = docker::FakeDocker::start(&root.join("projects").join("demo").to_string_lossy());
        let mut state = fake::State::default();
        state.repos.push(fake::repository(1, "octo", "demo"));
        Self {
            root,
            temporary,
            docker,
            forge: forge::FakeForge::start(),
            catalogue: None,
            store: false,
            github: FakeGitHub::start(state),
        }
    }

    /// The folder discovery looks at.
    pub fn projects(&self) -> PathBuf {
        self.root.join("projects")
    }

    /// An empty folder: the one the application finds chosen.
    pub fn shared(&self) -> PathBuf {
        let dir = self.root.join("chosen");
        std::fs::create_dir(&dir).unwrap();
        dir
    }

    /// A repository of another site than GitHub: the folder the application
    /// finds chosen.
    pub fn elsewhere(&self, name: &str, url: &str) {
        let dir = self.repository(name);
        self.git(&dir, &["remote", "set-url", "origin", url]);
        std::fs::rename(dir, self.root.join("chosen")).unwrap();
    }

    /// Compiles the example of extension (`sdk/hello`) and signs it: the
    /// file the application finds chosen.
    pub fn extension(&self) {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
        let cargo = |args: &[&str]| {
            let status = Command::new("cargo")
                .args(args)
                .current_dir(project)
                .status()
                .unwrap();
            assert!(status.success(), "cargo {args:?}: {status}");
        };
        let sdk = ["--release", "--locked", "--target", "wasm32-unknown-unknown"];
        cargo(&[&["build", "--manifest-path", "sdk/Cargo.toml"], sdk.as_slice()].concat());
        let (key, file) = (self.root.join("author.key"), self.root.join("chosen"));
        let (key, file) = (key.to_str().unwrap(), file.to_str().unwrap());
        let tool = [
            "run",
            "--locked",
            "--package",
            "nexora-plugins",
            "--example",
            "dwx",
            "--",
        ];
        cargo(&[tool.as_slice(), &["keygen", key]].concat());
        let code = "sdk/target/wasm32-unknown-unknown/release/hello.wasm";
        let pack = ["pack", "sdk/hello/manifest.json", code, key, file];
        cargo(&[tool.as_slice(), &pack].concat());
    }

    /// Compiles the extensions of `sdk/extensions` and serves their
    /// catalogue, signed with a key of the tests. The accounts of the site
    /// rated the first one.
    pub fn catalogue(&mut self) {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
        let (key, folder) = (self.root.join("catalogue.key"), self.root.join("catalogue"));
        let secret = "07".repeat(32);
        std::fs::write(&key, &secret).unwrap();
        // The one that runs these tests: `cargo run` would build it again,
        // and Windows refuses to replace a program that runs.
        let made = Command::new(executable().with_file_name("xtask.exe"))
            .args(["extensions", "--key"])
            .arg(key)
            .arg("--out")
            .arg(&folder)
            .current_dir(project)
            .output()
            .unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let said = String::from_utf8_lossy(&made.stdout).into_owned();
        let public = said.lines().find_map(|l| l.strip_prefix("public key: ")).unwrap();
        let secret = SecretKey::from_hex(&secret).unwrap();
        let rating = Rating {
            tenths: 45,
            count: 12,
        };
        let ratings = Ratings::from([("app.nexora.todos".to_string(), rating)]);
        let community = catalogue::sign_rated(Vec::new(), ratings, &secret).unwrap();
        std::fs::write(folder.join(catalogue::COMMUNITY_FILE), community).unwrap();
        self.catalogue = Some((serve(folder), public.to_string()));
    }

    /// Makes a SQLite file with a few customers and orders.
    pub fn database(&self, file: &Path) {
        let conn = rusqlite::Connection::open(file).unwrap();
        conn.execute_batch(
            "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, city TEXT, note TEXT);
             INSERT INTO customers (name, city) VALUES
                 ('Ada Lovelace', 'London'), ('Blaise Pascal', 'Paris'), ('Grace Hopper', 'New York');
             CREATE TABLE orders (id INTEGER PRIMARY KEY, customer INTEGER, total REAL);
             CREATE VIEW customers_of_paris AS SELECT * FROM customers WHERE city = 'Paris';",
        )
        .unwrap();
    }

    /// Writes a file of a repository, with its folders.
    pub fn write(dir: &Path, file: &str, text: &str) {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Runs git in `dir` with the identity of the test; its output.
    pub fn git(&self, dir: &Path, args: &[&str]) -> String {
        let out = self
            .isolated(&mut Command::new("git"))
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git is needed");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A repository with one commit, linked to `octo/<name>`.
    pub fn repository(&self, name: &str) -> PathBuf {
        let dir = self.projects().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("README.md"), format!("# {name}\n")).unwrap();
        self.git(&dir, &["init", "-q", "-b", "main"]);
        self.git(&dir, &["add", "."]);
        self.git(&dir, &["commit", "-q", "-m", "first"]);
        let url = format!("https://github.com/octo/{name}.git");
        self.git(&dir, &["remote", "add", "origin", &url]);
        dir
    }

    /// The wiki of `octo/demo` with these pages: a bare repository that Git
    /// finds at the address of GitHub.
    pub fn wiki(&self, pages: &[(&str, &str)]) -> PathBuf {
        let (dir, bare) = (self.root.join("wiki"), self.root.join("demo.wiki.git"));
        std::fs::create_dir(&dir).unwrap();
        self.git(&dir, &["init", "-q", "-b", "master"]);
        for (file, text) in pages {
            Self::write(&dir, file, text);
        }
        self.git(&dir, &["add", "."]);
        self.git(&dir, &["commit", "-q", "-m", "Pages"]);
        self.git(&dir, &["clone", "-q", "--bare", ".", &bare.to_string_lossy()]);
        let config = self.root.join("gitconfig");
        let mut text = std::fs::read_to_string(&config).unwrap();
        let path = bare.to_string_lossy().replace('\\', "/");
        write!(
            text,
            "[url \"{path}\"]\n\tinsteadOf = https://github.com/octo/demo.wiki.git\n"
        )
        .unwrap();
        std::fs::write(config, text).unwrap();
        bare
    }

    fn isolated<'a>(&self, command: &'a mut Command) -> &'a mut Command {
        command
            .env("GIT_CONFIG_GLOBAL", self.root.join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            // Nothing is fetched nor pushed: the network of git is cut.
            .env("GIT_ALLOW_PROTOCOL", "file")
    }

    /// Starts the application on this world, and waits for its window.
    pub fn start(&self) -> App {
        self.start_with(&[])
    }

    /// [`start`](Self::start), with arguments.
    pub fn start_with(&self, args: &[&str]) -> App {
        // Before the application: a failure here leaves no window behind.
        let automation = Automation::new().unwrap();
        let run = format!("{}-{}", std::process::id(), RUNS.fetch_add(1, Ordering::Relaxed));
        let child = self
            .application(&run, args)
            .spawn()
            .expect("cannot start nexora.exe");
        let start = Instant::now();
        let mut app = App {
            child,
            run,
            window: None,
            automation,
            catalog: Catalog::new(language()),
        };
        while app.window.is_none() {
            assert!(start.elapsed() < PATIENCE, "no window");
            if let Some(status) = app.child.try_wait().unwrap() {
                panic!("nexora.exe ended at once: {status}");
            }
            app.window = windows_of(app.child.id()).first().copied();
            std::thread::sleep(LOOK);
        }
        app
    }

    /// Starts the application again while `app` runs, as Windows does for a
    /// link: it must end at once.
    pub fn start_again(&self, app: &App, args: &[&str]) {
        let status = self.application(&app.run, args).status().unwrap();
        assert!(status.success(), "second start: {status}");
    }

    fn application(&self, run: &str, args: &[&str]) -> Command {
        let root = &self.root;
        let mut command = Command::new(executable());
        if self.temporary.is_none() {
            command.env("NEXORA_E2E_STILL", "1");
        }
        self.isolated(&mut command)
            .args(args)
            .current_dir(root)
            .env("NEXORA_E2E", run)
            .env("NEXORA_E2E_GITHUB", self.github.url())
            .env("NEXORA_E2E_REGISTRY", self.github.url())
            .env("NEXORA_E2E_DOCKER", self.docker.port().to_string())
            .env(
                "NEXORA_E2E_KUBECTL",
                executable().with_file_name("fake-kubectl.exe"),
            )
            .env("NEXORA_E2E_FORGE", self.forge.url())
            .env("NEXORA_E2E_PICK", root.join("chosen"))
            .env("NEXORA_E2E_LANGUAGE", language().tag())
            .env("NEXORA_E2E_WSL", "Ubuntu")
            .env("NEXORA_DATA_DIR", root.join("data"))
            .env("NEXORA_DISCOVERY_ROOTS", self.projects())
            .env("USERPROFILE", root.join("home"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if self.store {
            command.env("NEXORA_E2E_STORE", "1");
        }
        if let Some((url, key)) = &self.catalogue {
            command
                .env("NEXORA_E2E_CATALOGUE", url)
                .env("NEXORA_E2E_CATALOGUE_KEY", key);
        }
        command
    }
}

/// Serves the files of `folder` on a port of this computer: its address.
fn serve(folder: PathBuf) -> String {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let first = lines.next().and_then(Result::ok).unwrap_or_default();
            for line in lines.map_while(Result::ok) {
                if line.is_empty() {
                    break;
                }
            }
            let name = first
                .split(' ')
                .nth(1)
                .unwrap_or_default()
                .trim_start_matches('/');
            let (status, body) =
                std::fs::read(folder.join(name)).map_or((404, Vec::new()), |body| (200, body));
            let head = format!(
                "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            // An answer cut short is one the application gave up.
            let _ = stream
                .write_all(head.as_bytes())
                .and_then(|()| stream.write_all(&body));
        }
    });
    url
}

/// The program built by `cargo xtask e2e`.
fn executable() -> PathBuf {
    std::env::var_os("NEXORA_E2E_EXE").map_or_else(
        || {
            // target/debug/deps/<this test>
            let test = std::env::current_exe().unwrap();
            let target = test
                .ancestors()
                .find(|d| d.join("nexora.exe").is_file())
                .expect("run `cargo xtask e2e`");
            target.join("nexora.exe")
        },
        PathBuf::from,
    )
}

/// The running application; killed when dropped.
#[derive(Debug)]
pub struct App {
    child: Child,
    /// The name of the run, which its second starts share.
    run: String,
    window: Option<Window>,
    automation: Automation,
    catalog: Catalog,
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl App {
    fn window(&self) -> Window {
        self.window.expect("started")
    }

    /// Its process.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Drives the other window, once there are two.
    pub fn switch_window(&mut self) {
        let start = Instant::now();
        loop {
            let current = self.window();
            let other = windows_of(self.child.id()).into_iter().find(|w| *w != current);
            if other.is_some() {
                self.window = other;
                return;
            }
            assert!(start.elapsed() < PATIENCE, "no other window");
            std::thread::sleep(LOOK);
        }
    }

    /// Asks the window to close, as its button does.
    pub fn ask_close(&self) {
        self.window().close();
    }

    /// Clicks an entry of the sidebar; from a project, the global view
    /// comes first.
    pub fn page(&self, nav: &Msg) {
        let back = self.t(&nexora_i18n::msg!("shell-project-global"));
        let inside = self
            .elements()
            .into_iter()
            .find(|e| e.control == Control::BUTTON && e.name == back);
        if let Some(button) = inside {
            self.click_on(&button);
            self.gone(&back);
        }
        self.click(Control::LINK, nav);
    }

    /// Closes the window driven, and drives the one left.
    pub fn close_window(&mut self) {
        let closing = self.window();
        self.switch_window();
        closing.close();
        let start = Instant::now();
        while windows_of(self.child.id()).contains(&closing) {
            assert!(start.elapsed() < PATIENCE, "the window does not close");
            std::thread::sleep(LOOK);
        }
    }

    /// The text of a message in the language of the run.
    pub fn t(&self, msg: &Msg) -> String {
        self.catalog.format(msg)
    }

    /// Every element on screen.
    pub fn elements(&self) -> Vec<Element> {
        self.automation.elements(self.window()).unwrap_or_default()
    }

    /// Looks until `test` gives something; fails with what is on screen.
    pub fn until<T>(&self, what: &str, test: impl Fn(&[Element]) -> Option<T>) -> T {
        self.until_within(what, PATIENCE, test)
    }

    fn until_within<T>(&self, what: &str, patience: Duration, test: impl Fn(&[Element]) -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            let elements = self.elements();
            if let Some(found) = test(&elements) {
                return found;
            }
            assert!(
                start.elapsed() < patience,
                "not found: {what}\n{}",
                describe(&elements)
            );
            std::thread::sleep(LOOK);
        }
    }

    /// The enabled element of `control` named `name`, once it is in the
    /// window and no longer moves.
    pub fn find(&self, control: Control, name: &str) -> Element {
        let window = self.window().bounds();
        let last = std::cell::Cell::new(None);
        self.until(&format!("{control:?} {name:?}"), |list| {
            let found = list
                .iter()
                .find(|e| e.control == control && e.enabled && e.name == name && centre_in(e.bounds, window));
            let before = last.replace(found.map(|e| e.bounds));
            found.filter(|e| before == Some(e.bounds)).cloned()
        })
    }

    /// Waits for a text anywhere: a name, or the value of a field.
    pub fn see(&self, text: &str) {
        self.until(&format!("text {text:?}"), |list| {
            list.iter()
                .any(|e| e.name.contains(text) || e.value.contains(text))
                .then_some(())
        });
    }

    /// Waits for a text as long as `patience`: a program of another author
    /// works.
    pub fn see_within(&self, text: &str, patience: Duration) {
        self.until_within(&format!("text {text:?}"), patience, |list| {
            list.iter().any(|e| e.name.contains(text)).then_some(())
        });
    }

    /// Waits until nothing shows `text`.
    pub fn gone(&self, text: &str) {
        self.until(&format!("{text:?} gone"), |list| {
            (!list.is_empty() && !list.iter().any(|e| e.name.contains(text))).then_some(())
        });
    }

    /// Clicks the middle of an element.
    pub fn click_on(&self, e: &Element) {
        let b = e.bounds;
        self.window()
            .click(i32::midpoint(b.left, b.right), i32::midpoint(b.top, b.bottom));
        std::thread::sleep(LOOK);
    }

    /// Clicks the element of `control` named by `msg`.
    pub fn click(&self, control: Control, msg: &Msg) {
        self.click_named(control, &self.t(msg));
    }

    /// Clicks the element of `control` named `name`.
    pub fn click_named(&self, control: Control, name: &str) {
        self.click_on(&self.find(control, name));
    }

    /// Clicks the last element of `control` named `name`: that of the page
    /// when the sidebar has one of the same name.
    pub fn click_last(&self, control: Control, name: &str) {
        self.find(control, name);
        let last = self
            .elements()
            .into_iter()
            .rfind(|e| e.control == control && e.name == name);
        self.click_on(&last.expect("found just above"));
    }

    /// Clicks the button `name` on the line of `row`.
    pub fn click_beside(&self, row: &str, name: &str) {
        let line = self.until(&format!("line {row:?}"), |list| {
            list.iter().find(|e| e.name == row).cloned()
        });
        let middle = i32::midpoint(line.bounds.top, line.bounds.bottom);
        let button = self.until(&format!("button {name:?} of {row:?}"), |list| {
            list.iter()
                .find(|e| {
                    e.control == Control::BUTTON
                        && e.name == name
                        && (e.bounds.top..e.bounds.bottom).contains(&middle)
                })
                .cloned()
        });
        self.click_on(&button);
    }

    /// The row of a table that holds `name`, once it is there.
    pub fn row(&self, name: &str) -> Element {
        self.until(&format!("row {name:?}"), |list| {
            list.iter()
                .find(|e| e.control == Control::ROW && e.name == name)
                .cloned()
        })
    }

    /// Double-clicks the left end of an element (the name of a row).
    pub fn open(&self, e: &Element) {
        let b = e.bounds;
        for _ in 0..2 {
            self.window().click(b.left + 60, i32::midpoint(b.top, b.bottom));
        }
        std::thread::sleep(LOOK);
    }

    /// Types in the field named `name`, and waits for the text to be there.
    pub fn fill(&self, name: &str, text: &str) {
        self.click_named(Control::EDIT, name);
        self.window().text(text);
        self.until(&format!("{text:?} typed in {name:?}"), |list| {
            list.iter()
                .any(|e| e.control == Control::EDIT && e.name == name && e.value.contains(text))
                .then_some(())
        });
    }

    /// Types where the focus is.
    pub fn type_text(&self, text: &str) {
        self.window().text(text);
        std::thread::sleep(LOOK);
    }

    /// Presses a key.
    pub fn press(&self, key: Key) {
        self.window().key(key);
        std::thread::sleep(LOOK);
    }

    /// Moves the pointer to a place of an element, from its corner.
    pub fn hover(&self, e: &Element, x: i32, y: i32) {
        self.window().hover(e.bounds.left + x, e.bounds.top + y);
        std::thread::sleep(LOOK);
    }

    /// Clicks an element with the right button.
    pub fn menu_of(&self, e: &Element) {
        let b = e.bounds;
        self.window()
            .right_click(i32::midpoint(b.left, b.right), i32::midpoint(b.top, b.bottom));
        std::thread::sleep(LOOK);
    }

    /// Turns the wheel in the middle of the window, down when `notches` is
    /// negative.
    pub fn scroll(&self, notches: i16) {
        let b = self.window().bounds();
        self.window().wheel(
            i32::midpoint(b.left, b.right),
            i32::midpoint(b.top, b.bottom),
            notches,
        );
        std::thread::sleep(LOOK);
    }

    /// Scrolls to the end of the page until the element named by `msg` stays
    /// on screen: a page can still grow after it is opened.
    pub fn scroll_to(&self, control: Control, msg: &Msg) -> Element {
        let (name, window) = (self.t(msg), self.window().bounds());
        let last = std::cell::Cell::new(None);
        self.until(&format!("{control:?} {name:?} at the end"), |list| {
            let shown = list
                .iter()
                .find(|e| e.control == control && e.name == name && centre_in(e.bounds, window));
            if shown.is_none() {
                self.scroll(-250);
            }
            let before = last.replace(shown.map(|e| e.bounds));
            shown.filter(|e| before == Some(e.bounds)).cloned()
        })
    }

    /// Writes what the window shows in `<name>.png`, in the folder of
    /// `NEXORA_E2E_SHOTS`; nothing without it.
    pub fn shot(&self, name: &str) {
        let Some(folder) = std::env::var_os("NEXORA_E2E_SHOTS").map(PathBuf::from) else {
            return;
        };
        // The animations and the last reads end.
        std::thread::sleep(Duration::from_millis(500));
        let image = self.window().capture().expect("the window is not drawn");
        visual::write(&folder.join(format!("{name}-{}.png", language().tag())), &image);
    }

    /// What the window shows once nothing moves, without the elements that
    /// hold one of the texts `varying`.
    pub fn settled(&self, varying: &[String]) -> Image {
        let start = Instant::now();
        let mut last = None;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            let image = self.window().capture().expect("the window is not drawn");
            if last.as_ref() == Some(&image) || start.elapsed() > PATIENCE {
                let mut image = image;
                let areas: Vec<Bounds> = self
                    .elements()
                    .into_iter()
                    .filter(|e| varying.iter().any(|v| e.name.contains(v)))
                    .map(|e| e.bounds)
                    .collect();
                visual::hide(&mut image, &areas);
                return image;
            }
            last = Some(image);
        }
    }

    /// Closes the window, and waits for the process to end by itself; the
    /// terminals still open are given up.
    pub fn close(mut self) {
        self.window().close();
        let start = Instant::now();
        let quit = self.t(&nexora_i18n::msg!("terminal-close-quit"));
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "ended with {status}");
                return;
            }
            assert!(start.elapsed() < PATIENCE, "the application does not end");
            let asked = self
                .elements()
                .into_iter()
                .find(|e| e.control == Control::BUTTON && e.name == quit);
            if let Some(button) = asked {
                self.click_on(&button);
            }
            std::thread::sleep(LOOK);
        }
    }

    /// What is wrong with the texts on screen: the key of a message shown
    /// instead of its text, or a text that is cut.
    pub fn text_problems(&self) -> Vec<String> {
        text_problems(&self.catalog, &self.elements(), self.window().bounds())
    }
}

/// What is on screen, for the message of a failure.
fn describe(elements: &[Element]) -> String {
    let mut out = String::new();
    for e in elements.iter().filter(|e| !e.name.is_empty()) {
        let _ = writeln!(
            out,
            "  {} {:?} {:?} {:?}{}",
            e.control.0,
            e.name,
            e.value,
            e.bounds,
            if e.enabled { "" } else { " disabled" }
        );
    }
    out
}

/// Whether `text` looks like the key of a message (`git-commit-button`).
fn looks_like_key(text: &str) -> bool {
    let mut parts = text.split('-');
    parts
        .next()
        .is_some_and(|area| AREAS.contains(&area) && text.len() > area.len())
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The first part of every key: the names of the catalogues.
const AREAS: [&str; 17] = [
    "commands",
    "common",
    "dev",
    "discovery",
    "files",
    "git",
    "github",
    "notes",
    "notifications",
    "projects",
    "settings",
    "shell",
    "snippets",
    "tasks",
    "terminal",
    "ui",
    "views",
];

/// The middle of `b` is in `window`.
fn centre_in(b: Bounds, window: Bounds) -> bool {
    let (x, y) = (i32::midpoint(b.left, b.right), i32::midpoint(b.top, b.bottom));
    (window.left..window.right).contains(&x) && (window.top..window.bottom).contains(&y)
}

/// Whether the text of a control cannot fit in it. The drawn text is not in
/// the accessibility tree, only its box: a letter of the interface is at
/// least 4 pixels wide on average. Controls that only show an icon (as wide
/// as tall) and those of several lines are left out.
fn is_cut(e: &Element) -> bool {
    const LABELLED: [Control; 3] = [Control::BUTTON, Control::RADIO, Control::TAB];
    let (width, height) = (e.bounds.right - e.bounds.left, e.bounds.bottom - e.bounds.top);
    let letters = i32::try_from(e.name.chars().count()).unwrap_or(i32::MAX);
    LABELLED.contains(&e.control)
        && height > 0
        && height <= 32
        && width > height * 3 / 2
        && width < letters.saturating_mul(4)
}

/// Raw keys, texts cut and controls that leave the window on the right.
fn text_problems(catalog: &Catalog, elements: &[Element], window: Bounds) -> Vec<String> {
    let mut out = BTreeSet::new();
    for e in elements {
        if catalog.has(&e.name) || looks_like_key(&e.name) {
            out.insert(format!("raw key: {}", e.name));
        }
        if is_cut(e) {
            out.insert(format!("cut: {:?} {:?}", e.name, e.bounds));
        }
        if e.control == Control::BUTTON && e.bounds.left < window.right && e.bounds.right > window.right + 1 {
            out.insert(format!("out of the window: {:?} {:?}", e.name, e.bounds));
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(name: &str, width: i32) -> Element {
        Element {
            control: Control::BUTTON,
            name: name.into(),
            value: String::new(),
            bounds: Bounds {
                left: 0,
                top: 0,
                right: width,
                bottom: 28,
            },
            enabled: true,
            focused: false,
        }
    }

    #[test]
    fn raw_keys_and_cut_texts_are_found() {
        let window = Bounds {
            left: 0,
            top: 0,
            right: 400,
            bottom: 300,
        };
        let catalog = Catalog::new(Lang::En);
        let problems = |e: Element| text_problems(&catalog, &[e], window);
        assert_eq!(problems(element("Save", 60)), Vec::<String>::new());
        assert_eq!(
            problems(element("Close the panel", 28)),
            Vec::<String>::new(),
            "an icon"
        );
        assert_eq!(problems(element("git-commit-button", 200)).len(), 1);
        assert_eq!(problems(element("tasks-neverWritten", 200)).len(), 1);
        assert_eq!(
            problems(element("feat/zoom-in", 200)),
            Vec::<String>::new(),
            "a branch"
        );
        assert_eq!(problems(element("Write the message of this commit", 60)).len(), 1);
        assert_eq!(problems(element("Save", 500)).len(), 1, "leaves the window");
    }
}
