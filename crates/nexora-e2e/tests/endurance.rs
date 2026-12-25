//! A long session: the same work again and again, while the memory, the
//! threads and the handles of the application are watched.
//!
//! ```text
//! cargo test -p nexora-e2e --test endurance -- --ignored --nocapture
//! ```
//!
//! `NEXORA_ENDURANCE_MINUTES` gives its length (3 by default).
#![cfg(windows)]
#![allow(
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a test whose measures are the output"
)]

use std::process::Command;
use std::time::{Duration, Instant};

use nexora_e2e::{App, Control, World};
use nexora_i18n::{Msg, msg};

/// What the application uses.
#[derive(Clone, Copy, Debug)]
struct Use {
    megabytes: u64,
    handles: u64,
    threads: u64,
}

fn measure(app: &App) -> Use {
    let script = format!(
        "$p = Get-Process -Id {}; \"$($p.PrivateMemorySize64) $($p.HandleCount) $($p.Threads.Count)\"",
        app.id()
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let numbers: Vec<u64> = text.split_whitespace().map(|n| n.parse().unwrap()).collect();
    let [bytes, handles, threads] = numbers[..] else {
        panic!("not measured: {text}");
    };
    Use {
        megabytes: bytes >> 20,
        handles,
        threads,
    }
}

/// One lap: every page, every tab of a project, a terminal opened and
/// closed.
fn lap(app: &App, project: &str) {
    let link = |msg: &Msg| app.click(Control::LINK, msg);
    link(&msg!("shell-nav-dashboard"));
    link(&msg!("shell-nav-tasks"));
    link(&msg!("shell-nav-notes"));
    link(&msg!("shell-nav-snippets"));
    link(&msg!("shell-nav-environments"));
    link(&msg!("shell-nav-statistics"));
    link(&msg!("shell-nav-github"));
    link(&msg!("shell-nav-projects"));
    app.open(&app.row(project));
    for tab in [
        msg!("views-project-tabs-files"),
        msg!("views-project-tabs-git"),
        msg!("views-project-tabs-tasks"),
        msg!("views-project-tabs-notes"),
        msg!("views-project-tabs-terminals"),
    ] {
        app.click(Control::TAB, &tab);
    }
    app.click(Control::BUTTON, &msg!("terminal-new-label"));
    app.see("PowerShell");
    std::thread::sleep(Duration::from_secs(1));
    let terminal = app.elements().into_iter().rfind(|e| e.control == Control::TAB);
    app.menu_of(&terminal.expect("a terminal"));
    app.click(Control::MENU_ITEM, &msg!("terminal-tabs-close"));
    std::thread::sleep(Duration::from_millis(500));
}

#[test]
#[ignore = "opens a window for minutes"]
fn a_long_session_uses_no_more_than_a_short_one() {
    let minutes = std::env::var("NEXORA_ENDURANCE_MINUTES").map_or(3, |m| m.parse().unwrap());
    let world = World::new();
    let names = ["alpha", "beta", "gamma", "delta"];
    for name in names {
        world.repository(name);
    }
    let app = world.start();
    // The first laps fill the caches.
    for name in names.iter().cycle().take(8) {
        lap(&app, name);
    }
    let first = measure(&app);
    println!("after 8 laps: {first:?}");
    let (start, mut laps) = (Instant::now(), 8);
    let mut last = first;
    while start.elapsed() < Duration::from_mins(minutes) {
        for name in names {
            lap(&app, name);
        }
        laps += names.len();
        last = measure(&app);
        println!("after {laps} laps: {last:?}");
    }
    app.close();
    assert!(
        last.threads <= first.threads + 6,
        "threads: {first:?} then {last:?}"
    );
    assert!(
        last.handles <= first.handles + 150,
        "handles: {first:?} then {last:?}"
    );
    assert!(
        last.megabytes <= first.megabytes + 40,
        "memory: {first:?} then {last:?}"
    );
}
