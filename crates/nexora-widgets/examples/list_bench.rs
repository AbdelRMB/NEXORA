//! Scrolling measure of `DataList` (MIG-131): 10 000 rows, the Down arrow
//! sent once per frame for 5 s (the list scrolls one row per frame once the
//! active row reaches the bottom), then the frame intervals printed as JSON.
//!
//! `cargo run --release -p nexora-widgets --example list_bench`

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Context, Entity, Focusable, IntoElement, Keystroke, ParentElement, Render, Styled,
    Window, WindowOptions, div, px,
};
use nexora_ui::theme::Theme;
use nexora_widgets::data::{Column, DataList, SortKey};
use nexora_widgets::{Assets, msg};

const ROWS: usize = 10_000;
const RUN: Duration = Duration::from_secs(5);

#[derive(Clone)]
struct Row {
    id: String,
    name: String,
    path: String,
    language: &'static str,
    branch: &'static str,
}

struct Bench {
    list: Entity<DataList<Row>>,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.list.clone())
    }
}

fn columns() -> Vec<Column<Row>> {
    vec![
        Column::new("name", msg!("dev-gallery-columnName"), 260.0, |r: &Row, _, _| {
            div().child(r.name.clone()).into_any_element()
        })
        .sort_by(|r| SortKey::from(r.name.clone())),
        Column::new("path", msg!("dev-gallery-columnName"), 300.0, |r: &Row, _, _| {
            div()
                .font(nexora_ui::fonts::mono())
                .child(r.path.clone())
                .into_any_element()
        }),
        Column::new(
            "language",
            msg!("dev-gallery-columnLanguage"),
            140.0,
            |r: &Row, _, _| div().child(r.language).into_any_element(),
        ),
        Column::new(
            "branch",
            msg!("dev-gallery-columnSize"),
            140.0,
            |r: &Row, _, _| div().child(r.branch).into_any_element(),
        ),
    ]
}

fn rows() -> Vec<Row> {
    const LANGUAGES: [&str; 5] = ["Rust", "Go", "TypeScript", "Python", "C#"];
    const BRANCHES: [&str; 3] = ["main", "dev", "feat/search"];
    (0..ROWS)
        .map(|i| Row {
            id: i.to_string(),
            name: format!("project-{i:05}"),
            path: format!("C:\\src\\group-{}\\project-{i:05}", i % 37),
            language: LANGUAGES[i % LANGUAGES.len()],
            branch: BRANCHES[i % BRANCHES.len()],
        })
        .collect()
}

/// Sends Down and records the time of each frame until `RUN` has passed.
fn step(started: Instant, mut frames: Vec<Instant>, window: &mut Window, cx: &mut App) {
    frames.push(Instant::now());
    if started.elapsed() >= RUN {
        report(&frames);
        cx.quit();
        return;
    }
    if let Ok(down) = Keystroke::parse("down") {
        window.dispatch_keystroke(down, cx);
    }
    window.refresh();
    window.on_next_frame(move |window, cx| step(started, frames, window, cx));
}

#[allow(clippy::print_stdout, reason = "the measure is the output")]
fn report(frames: &[Instant]) {
    let mut gaps: Vec<f64> = frames
        .windows(2)
        .map(|w| w[1].duration_since(w[0]).as_secs_f64() * 1000.0)
        .collect();
    let count = gaps.len();
    gaps.sort_by(f64::total_cmp);
    let median = gaps.get(count / 2).copied().unwrap_or(0.0);
    // A frame is dropped when its interval is longer than one and a half
    // refresh periods (the median interval is the period of the screen).
    let dropped = gaps.iter().filter(|g| **g > median * 1.5).count();
    let p99 = gaps.get(count * 99 / 100).copied().unwrap_or(0.0);
    let max = gaps.last().copied().unwrap_or(0.0);
    println!(
        "{{\"rows\":{ROWS},\"frames\":{count},\"seconds\":{},\"median_ms\":{median:.2},\"p99_ms\":{p99:.2},\"max_ms\":{max:.2},\"dropped\":{dropped}}}",
        RUN.as_secs()
    );
}

fn main() {
    gpui_platform::application()
        .with_assets(Assets)
        .run(|cx: &mut App| {
            nexora_ui::fonts::load(cx);
            cx.set_global(Theme::default());
            nexora_ui::i18n::set_language(nexora_i18n::Lang::En, cx);
            let options = WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
                    None,
                    gpui::size(px(1200.0), px(800.0)),
                    cx,
                ))),
                ..WindowOptions::default()
            };
            let opened = cx.open_window(options, |window, cx| {
                let list = cx.new(|cx| {
                    let mut list = DataList::new(
                        msg!("dev-gallery-list"),
                        columns(),
                        |r: &Row| r.id.clone().into(),
                        cx,
                    );
                    list.set_rows(rows(), cx);
                    list
                });
                let focus = list.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
                window.on_next_frame(|window, cx| step(Instant::now(), Vec::new(), window, cx));
                cx.new(|_| Bench { list })
            });
            opened.detach();
        });
}
