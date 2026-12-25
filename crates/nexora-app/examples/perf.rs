//! Reference data and measures of the services (`docs/PERFORMANCE.md`).
//!
//! ```text
//! cargo run --release -p nexora-app --example perf -- <folder> [folders]
//! ```
//!
//! The data is made once in `<folder>`, which must be empty or made by this
//! program: 300 repositories (one of 50,000 commits), 200 other projects,
//! 5,000 tasks, 5,000 notes and a tree of `folders` folders (200,000 by
//! default). NEXORA itself starts on it with `NEXORA_DATA_DIR=<folder>/data`.

#![allow(clippy::print_stdout, reason = "the measures are the output")]

use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nexora_app::startup::Services;
use nexora_core::AppError;
use nexora_platform::paths::AppPaths;
use nexora_process::{Cmd, Runner};

type Done<T = ()> = Result<T, Box<dyn Error>>;

const REPOS: usize = 300;
const OTHERS: usize = 200;
const COMMITS: usize = 50_000;
const ITEMS: usize = 5_000;
const WORDS: [&str; 12] = [
    "parser", "terminal", "branch", "window", "cache", "release", "error", "search", "layout", "server",
    "schema", "editor",
];

fn git(dir: &Path, args: &[&str], stdin: Vec<u8>) -> Done {
    Runner::new().run(
        Cmd::new("git")
            .args(args.iter().copied())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .dir(dir.display().to_string())
            .stdin(stdin)
            .timeout(Duration::from_mins(5)),
    )?;
    Ok(())
}

/// A repository with `commits` commits over twenty files.
fn repository(dir: &Path, commits: usize) -> Done {
    std::fs::create_dir_all(dir)?;
    git(dir, &["init", "-q", "-b", "main"], Vec::new())?;
    let mut stream = String::new();
    for n in 0..commits {
        let (word, file) = (WORDS[n % WORDS.len()], n % 20);
        let message = format!("feat({word}): change {n}");
        let body = format!("line {n}\n");
        writeln!(stream, "commit refs/heads/main")?;
        writeln!(
            stream,
            "committer Dev {} <dev{}@example.com> {} +0000",
            n % 9,
            n % 9,
            1_600_000_000 + n * 600
        )?;
        writeln!(stream, "data {}\n{message}", message.len())?;
        writeln!(stream, "M 100644 inline src/{word}{file}.rs")?;
        writeln!(stream, "data {}\n{body}", body.len())?;
    }
    git(dir, &["fast-import", "--quiet"], stream.into_bytes())?;
    git(dir, &["reset", "-q", "--hard"], Vec::new())
}

/// Gives a repository an address on GitHub, which is never contacted: no
/// account is connected.
fn on_github(dir: &Path, name: &str) -> Done {
    let url = format!("https://github.com/nexora-perf/{name}.git");
    git(dir, &["remote", "add", "origin", &url], Vec::new())
}

fn copy(from: &Path, to: &Path) -> Done {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// A tree of about `folders` folders, twelve in each, and a few files.
fn tree(root: &Path, folders: usize) -> Done {
    let mut level = vec![root.to_path_buf()];
    let mut made = 0;
    while made < folders {
        let mut next = Vec::new();
        for parent in &level {
            for (n, word) in WORDS.iter().enumerate() {
                if made >= folders {
                    return Ok(());
                }
                let dir = parent.join(format!("{word}{n}"));
                std::fs::create_dir_all(&dir)?;
                made += 1;
                next.push(dir);
            }
            std::fs::write(parent.join("readme.txt"), "text")?;
        }
        level = next;
    }
    Ok(())
}

fn services(root: &Path) -> Done<Services> {
    let data = root.join("data").display().to_string();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| data.clone()))?;
    Ok(nexora_app::startup::start(paths)?)
}

fn make(root: &Path, folders: usize) -> Done {
    let code = root.join("code");
    let model = root.join("model");
    repository(&model, 40)?;
    for n in 1..REPOS {
        let name = format!("{}-{n:03}", WORDS[n % WORDS.len()]);
        copy(&model, &code.join(&name))?;
        on_github(&code.join(&name), &name)?;
    }
    repository(&code.join("history"), COMMITS)?;
    on_github(&code.join("history"), "history")?;
    tree(&root.join("tree"), folders)?;
    let s = services(root)?;
    for n in 0..OTHERS {
        let dir = root.join("others").join(format!("site-{n:03}"));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("package.json"), format!("{{\"name\":\"site-{n}\"}}"))?;
        s.discovery.service().add_project(&dir.display().to_string())?;
    }
    for n in 0..ITEMS {
        let (a, b) = (WORDS[n % WORDS.len()], WORDS[(n / 7) % WORDS.len()]);
        s.tasks.create(&nexora_tasks::NewTask {
            title: format!("Check the {a} of the {b} ({n})"),
            ..Default::default()
        })?;
        s.notes.create(&nexora_notes::NewNote {
            title: format!("Note {n} about the {a}"),
            body: format!(
                "# {a}\n\n- [ ] look at the {b}\n\n{}",
                "Some text to read. ".repeat(20)
            ),
            ..Default::default()
        })?;
    }
    std::fs::write(root.join("ready"), "")?;
    Ok(())
}

/// The middle of eleven runs, in milliseconds.
fn median<T>(run: impl Fn() -> Result<T, AppError>) -> Done<f64> {
    let mut times = Vec::new();
    for _ in 0..11 {
        let start = Instant::now();
        let result = run()?;
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        drop(result);
    }
    times.sort_by(f64::total_cmp);
    Ok(times[5])
}

fn scan(s: &Services, folder: &Path) -> Done<(f64, i64)> {
    let start = Instant::now();
    s.discovery.scan_folder(&folder.display().to_string())?;
    while s.discovery.is_running() {
        std::thread::sleep(Duration::from_millis(5));
    }
    let time = start.elapsed().as_secs_f64() * 1000.0;
    let runs = s.discovery.service().runs(1)?;
    Ok((time, runs.first().map_or(0, |r| r.dirs_visited)))
}

fn say(name: &str, ms: f64, more: &str) {
    println!("{name:<44} {ms:>10.1} ms  {more}");
}

fn measure(root: &Path) -> Done {
    let start = Instant::now();
    let s = services(root)?;
    say(
        "start of the services",
        start.elapsed().as_secs_f64() * 1000.0,
        "",
    );
    let (time, folders) = scan(&s, &root.join("tree"))?;
    say("scan of the tree", time, &format!("{folders} folders"));
    let (time, folders) = scan(&s, &root.join("code"))?;
    say("scan of 300 repositories", time, &format!("{folders} folders"));
    let (time, folders) = scan(&s, &root.join("code"))?;
    say("second scan", time, &format!("{folders} folders"));

    let projects = s.projects.catalogue()?;
    say(
        "catalogue of the projects",
        median(|| s.projects.catalogue())?,
        &format!("{} projects", projects.len()),
    );
    let big = projects
        .iter()
        .find(|p| p.name == "history")
        .ok_or("no repository of 50,000 commits")?;
    let small = projects
        .iter()
        .find(|p| p.name == "terminal-001")
        .ok_or("no small repository")?;
    say("status of a repository", median(|| s.git.status(&small.id))?, "");
    say(
        "Git view of a repository",
        median(|| s.git.details(&small.id))?,
        "",
    );
    say("status, 50,000 commits", median(|| s.git.status(&big.id))?, "");
    let page = nexora_git::LogOptions {
        all: true,
        graph: true,
        max: 200,
        ..Default::default()
    };
    say(
        "first page of the graph, 50,000 commits",
        median(|| s.git.log(&big.id, &page))?,
        "",
    );
    let start = Instant::now();
    s.git.refresh()?;
    std::thread::sleep(Duration::from_millis(20));
    while s
        .jobs
        .list()
        .iter()
        .any(|j| matches!(j.state, nexora_jobs::State::Queued | nexora_jobs::State::Running))
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    say(
        "status of every repository",
        start.elapsed().as_secs_f64() * 1000.0,
        "",
    );
    say("catalogue of 5,000 tasks", median(|| s.tasks.catalogue())?, "");
    say("catalogue of 5,000 notes", median(|| s.notes.catalogue())?, "");
    say(
        "search in everything",
        median(|| s.search.search("terminal", &[], 20))?,
        "",
    );
    Ok(())
}

fn main() -> Done {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().ok_or("give a folder for the data")?);
    let folders = args.next().map_or(Ok(200_000), |n| n.parse())?;
    if !root.join("ready").exists() {
        if root.exists() && std::fs::read_dir(&root)?.next().is_some() {
            return Err("the folder is not empty".into());
        }
        let start = Instant::now();
        make(&root, folders)?;
        println!("data made in {} s", start.elapsed().as_secs());
    }
    measure(&root)
}
