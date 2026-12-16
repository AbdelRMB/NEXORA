//! Throwaway prototype of phase R01 (ROADMAP_MIGRATION.md) on GPUI
//! (ADR-0012): proves the go / no-go criteria before the migration goes on.
//! `cargo run -p proto-r01 --release -- --measure` runs the automatic
//! measures and writes a JSON report; without argument, try it by hand.
//!
//! Keys: Tab / Shift+Tab move the focus (F6 also leaves the terminal),
//! F7 shows the next terminal.

// Throwaway code: the product crates keep the strict workspace rules.
#![allow(unsafe_code)]
#![allow(clippy::all)]
#![allow(
    clippy::pedantic,
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::undocumented_unsafe_blocks,
    missing_debug_implementations,
    unused_qualifications
)]

mod input;
mod sys;
mod term;

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt;
use gpui::{
    Animation, AnimationExt, App, Bounds, Context, Entity, FocusHandle, Focusable, Font, KeyBinding,
    KeyDownEvent, Role, ScrollStrategy, SharedString, StyleRefinement, UniformListScrollHandle, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, actions, div, linear_color_stop,
    linear_gradient, point, prelude::*, px, rgb, rgba, size, uniform_list,
};

use crate::input::TextInput;
use crate::term::Session;

actions!(proto, [FocusNext, FocusPrev, NextTerminal]);

const LIST_W: f32 = 430.0;
const ROW_H: f32 = 30.0;
const HEADER_H: f32 = 56.0;
const DEMO_H: f32 = 150.0;
const GAP: f32 = 16.0;
const FONT_SIZE: f32 = 13.0;
const TARGET_PROJECTS: usize = 10_000;

fn stage(name: &str) {
    if std::env::args().any(|a| a == "--measure") {
        let (private, ws) = sys::memory();
        let age = sys::cpu_and_age().1;
        println!(
            "stage {name}: {:.0} ms, private {:.1} MB, working set {:.1} MB",
            age.as_secs_f64() * 1000.0,
            private as f64 / 1048576.0,
            ws as f64 / 1048576.0
        );
    }
}

fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn card() -> gpui::Div {
    div()
        .rounded_xl()
        .bg(rgba(0x1b1e26f2))
        .border_1()
        .border_color(rgba(0xffffff1f))
        .shadow_lg()
}

// ---------------------------------------------------------------- data

struct Projects {
    all: Vec<(SharedString, SharedString)>,
    from_db: usize,
}

impl Projects {
    fn load() -> Self {
        let mut all = Vec::with_capacity(TARGET_PROJECTS);
        let path = std::env::var_os("APPDATA").map(|d| {
            std::path::PathBuf::from(d)
                .join("NEXORA")
                .join("data")
                .join("nexora.db")
        });
        if let Some(path) = path.filter(|p| p.is_file()) {
            let flags =
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
            if let Ok(db) = rusqlite::Connection::open_with_flags(path, flags) {
                if let Ok(mut stmt) = db.prepare(
                    "SELECT COALESCE(display_name, name), path FROM projects ORDER BY name COLLATE NOCASE",
                ) {
                    if let Ok(rows) =
                        stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                    {
                        all.extend(rows.flatten().map(|(n, p)| (n.into(), p.into())));
                    }
                }
            }
        }
        let from_db = all.len();
        let words = [
            "atlas", "nebula", "orbit", "quartz", "harbor", "pixel", "ember", "lumen", "vertex", "cobalt",
        ];
        let mut i = 0;
        while all.len() < TARGET_PROJECTS {
            let name = format!("{}-{}-{:04}", words[i % 10], words[(i / 10) % 10], i);
            let path = format!(r"C:\code\demo\{}\{name}", words[(i / 7) % 10]);
            all.push((name.into(), path.into()));
            i += 1;
        }
        Self { all, from_db }
    }
}

// ---------------------------------------------------------------- terminal view

/// The terminals: an entity of their own, drawn from cache unless their
/// output changed, so that the rest of the window never redraws them.
struct TermView {
    sessions: Vec<Session>,
    active: usize,
    cell: (f32, f32),
    mono: Font,
    focus: FocusHandle,
    pending_key: Option<(Instant, bool)>,
    latencies: Vec<f64>,
    wakes: u64,
    renders: u64,
    throughput_start: Option<Instant>,
    throughput: Option<Duration>,
}

impl TermView {
    fn on_wake(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(s) = self.sessions.get(i) {
            s.pending.store(false, std::sync::atomic::Ordering::Release);
        }
        self.wakes += 1;
        if i == 0 {
            if let Some((_, echoed)) = &mut self.pending_key {
                *echoed = true;
            }
            if self.throughput_start.is_some()
                && self.throughput.is_none()
                && self.sessions[0].screen_text().contains("R01DONE")
            {
                self.throughput = self.throughput_start.map(|t| t.elapsed());
            }
        }
        if i == self.active {
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.key == "f6" {
            window.focus_next(cx);
            cx.stop_propagation();
            return;
        }
        let bytes: Vec<u8> = match k.key.as_str() {
            "enter" => b"\r".to_vec(),
            "backspace" => b"\x7f".to_vec(),
            "tab" if k.modifiers.shift => b"\x1b[Z".to_vec(),
            "tab" => b"\t".to_vec(),
            "escape" => b"\x1b".to_vec(),
            "up" => b"\x1b[A".to_vec(),
            "down" => b"\x1b[B".to_vec(),
            "right" => b"\x1b[C".to_vec(),
            "left" => b"\x1b[D".to_vec(),
            "home" => b"\x1b[H".to_vec(),
            "end" => b"\x1b[F".to_vec(),
            "delete" => b"\x1b[3~".to_vec(),
            "pageup" => b"\x1b[5~".to_vec(),
            "pagedown" => b"\x1b[6~".to_vec(),
            key if k.modifiers.control && !k.modifiers.alt && key.len() == 1 => {
                let ch = key.chars().next().unwrap_or(' ').to_ascii_uppercase();
                if ch.is_ascii_uppercase() || "[\\]^_".contains(ch) {
                    vec![ch as u8 - b'@']
                } else {
                    return;
                }
            }
            _ => match &k.key_char {
                Some(text) => text.as_bytes().to_vec(),
                None => return,
            },
        };
        if let Some(s) = self.sessions.get(self.active) {
            s.write(bytes);
        }
        cx.stop_propagation();
    }

    fn grid(&self, window: &Window) -> term::Size {
        let vs = window.viewport_size();
        let w = f32::from(vs.width) - LIST_W - GAP * 3.0 - 24.0;
        let h = f32::from(vs.height) - HEADER_H - DEMO_H - GAP * 3.0 - 20.0;
        term::Size {
            cols: ((w / self.cell.0).floor() as usize).max(20),
            lines: ((h / self.cell.1).floor() as usize).max(5),
        }
    }

    fn cell_px(&self, window: &Window) -> (u16, u16) {
        let s = window.scale_factor();
        ((self.cell.0 * s) as u16, (self.cell.1 * s) as u16)
    }
}

impl Render for TermView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let (grid, cell) = (self.grid(window), self.cell_px(window));
        for s in &mut self.sessions {
            s.resize(grid, cell);
        }
        // Latency: measured at the frame after the one that shows the echo.
        if let Some((t0, true)) = self.pending_key {
            self.pending_key = None;
            cx.on_next_frame(window, move |t, _, _| {
                t.latencies.push(t0.elapsed().as_secs_f64() * 1000.0)
            });
        }
        let (lines, cursor) = self
            .sessions
            .get(self.active)
            .map_or((Vec::new(), (0, 0)), |s| s.lines(&self.mono));
        let (cw, ch) = self.cell;
        let focused = self.focus.is_focused(window);
        card()
            .id("terminal")
            .key_context("Terminal")
            .track_focus(&self.focus)
            .tab_stop(true)
            .role(Role::Terminal)
            .aria_label("Terminal")
            .focus(|s| s.border_color(rgb(0x7e8cff)))
            .on_key_down(cx.listener(Self::key))
            .on_click(cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)))
            .size_full()
            .p_2()
            .overflow_hidden()
            .bg(rgb(term::BACKGROUND))
            .font(self.mono.clone())
            .text_size(px(FONT_SIZE))
            .line_height(px(ch))
            .child(
                div()
                    .relative()
                    .children(
                        lines
                            .into_iter()
                            .map(move |line| div().h(px(ch)).whitespace_nowrap().child(line)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(cursor.1 as f32 * cw))
                            .top(px(cursor.0 as f32 * ch))
                            .w(px(cw))
                            .h(px(ch))
                            .when(focused, |el| el.bg(rgba(0x7ebcffc8)))
                            .when(!focused, |el| el.border_1().border_color(rgba(0x7ebcff5a))),
                    ),
            )
    }
}

// ---------------------------------------------------------------- measures

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Off,
    Idle,
    Scroll,
    Latency,
    Throughput,
}

#[derive(Default)]
struct Measures {
    first_frame: Option<Duration>,
    renders: u64,
    refresh_hz: f64,
    idle_cpu_percent: f64,
    idle_renders: u64,
    idle_wakes: u64,
    idle_private: usize,
    idle_working_set: usize,
    scroll_frames: u64,
    scroll_dropped: u64,
    last_frame: Option<Instant>,
}

// ---------------------------------------------------------------- main view

struct Proto {
    input: Entity<TextInput>,
    projects: Arc<Projects>,
    filtered: Arc<Vec<u32>>,
    selected: usize,
    scroll: UniformListScrollHandle,
    list_focus: FocusHandle,
    button_focus: FocusHandle,
    term: Entity<TermView>,
    wake_tx: futures::channel::mpsc::UnboundedSender<usize>,
    measure: bool,
    phase: Phase,
    m: Measures,
    scroll_y: f32,
}

impl Proto {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new("Rechercher parmi 10 000 projets…", cx));
        cx.subscribe(&input, |this: &mut Self, input, _: &input::Changed, cx| {
            let query = input.read(cx).content.to_lowercase();
            this.filtered = Arc::new(
                this.projects
                    .all
                    .iter()
                    .enumerate()
                    .filter(|(_, (n, p))| {
                        query.is_empty()
                            || n.to_lowercase().contains(&query)
                            || p.to_lowercase().contains(&query)
                    })
                    .map(|(i, _)| i as u32)
                    .collect(),
            );
            this.selected = 0;
            this.scroll.scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        })
        .detach();

        let projects = Arc::new(Projects::load());
        let filtered = Arc::new((0..projects.all.len() as u32).collect::<Vec<_>>());
        let mono = term::mono_font();
        let font_id = window.text_system().resolve_font(&mono);
        let cw = window
            .text_system()
            .advance(font_id, px(FONT_SIZE), 'M')
            .map_or(8.0, |s| f32::from(s.width));
        let cell = (cw, (FONT_SIZE * 1.35).round());

        let term = cx.new(|cx| TermView {
            sessions: Vec::new(),
            active: 0,
            cell,
            mono,
            focus: cx.focus_handle(),
            pending_key: None,
            latencies: Vec::new(),
            wakes: 0,
            renders: 0,
            throughput_start: None,
            throughput: None,
        });
        // Terminal output wakes the terminal view only (one message until it draws).
        let (wake_tx, mut wake_rx) = futures::channel::mpsc::unbounded::<usize>();
        let weak_term = term.downgrade();
        cx.spawn(async move |_, cx| {
            while let Some(i) = wake_rx.next().await {
                if weak_term.update(cx, |t, cx| t.on_wake(i, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        window.focus(&input.focus_handle(cx), cx);
        Self {
            input,
            projects,
            filtered,
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            list_focus: cx.focus_handle(),
            button_focus: cx.focus_handle(),
            term,
            wake_tx,
            measure: std::env::args().any(|a| a == "--measure"),
            phase: Phase::Off,
            m: Measures {
                refresh_hz: sys::refresh_hz(),
                ..Default::default()
            },
            scroll_y: 0.0,
        }
    }

    fn spawn_terminals(&mut self, window: &Window, cx: &mut Context<Self>) {
        let count = std::env::var("NEXORA_R01_TERMS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(3);
        let wake = self.wake_tx.clone();
        self.term.update(cx, |t, cx| {
            let (grid, cell) = (t.grid(window), t.cell_px(window));
            for i in 0..count {
                match Session::spawn(i, wake.clone(), grid, cell) {
                    Ok(s) => t.sessions.push(s),
                    Err(e) => eprintln!("terminal {i}: {e}"),
                }
            }
            cx.notify();
        });
        stage("terminals");
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.filtered.is_empty() {
            return;
        }
        self.selected = index.min(self.filtered.len() - 1);
        self.scroll.scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn run_button(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.term.update(cx, |t, _| {
            if let Some(s) = t.sessions.get(t.active) {
                s.write(&b"Get-ChildItem\r"[..]);
            }
            t.focus.clone()
        });
        window.focus(&focus, cx);
    }

    fn list_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let page = 15;
        let last = self.filtered.len().saturating_sub(1);
        let to = match event.keystroke.key.as_str() {
            "down" => self.selected + 1,
            "up" => self.selected.saturating_sub(1),
            "pagedown" => self.selected + page,
            "pageup" => self.selected.saturating_sub(page),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        self.select(to.min(last), cx);
        cx.stop_propagation();
    }

    // ------------------------------------------------------------ automatic measures

    fn start_measures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let executor = cx.background_executor().clone();
            executor.timer(Duration::from_secs(4)).await;
            let (cpu0, renders0, wakes0, t0) = this.update(cx, |p, cx| {
                p.phase = Phase::Idle;
                println!("idle: 30 s without input");
                let t = p.term.read(cx);
                (
                    sys::cpu_and_age().0,
                    p.m.renders + t.renders,
                    t.wakes,
                    Instant::now(),
                )
            })?;
            executor.timer(Duration::from_secs(30)).await;
            this.update(cx, |p, cx| {
                let (wakes, term_renders) = {
                    let t = p.term.read(cx);
                    (t.wakes, t.renders)
                };
                let m = &mut p.m;
                m.idle_cpu_percent =
                    (sys::cpu_and_age().0 - cpu0).as_secs_f64() / t0.elapsed().as_secs_f64() * 100.0;
                m.idle_renders = m.renders + term_renders - renders0;
                m.idle_wakes = wakes - wakes0;
                (m.idle_private, m.idle_working_set) = sys::memory();
                m.last_frame = None;
                p.phase = Phase::Scroll;
                println!("scroll: 5 s");
                cx.notify();
            })?;
            executor.timer(Duration::from_secs(5)).await;
            let has_terminal = this.update(cx, |p, cx| {
                p.phase = Phase::Latency;
                p.scroll_y = 0.0;
                p.scroll
                    .0
                    .borrow()
                    .base_handle
                    .set_offset(point(px(0.0), px(0.0)));
                cx.notify();
                !p.term.read(cx).sessions.is_empty()
            })?;
            if has_terminal {
                println!("latency: 40 keys");
                for _ in 0..40 {
                    this.update(cx, |p, cx| {
                        p.term.update(cx, |t, _| {
                            t.pending_key = Some((Instant::now(), false));
                            t.sessions[0].write(&b"x"[..]);
                        });
                    })?;
                    executor.timer(Duration::from_millis(80)).await;
                }
                this.update(cx, |p, cx| {
                    p.phase = Phase::Throughput;
                    p.term.update(cx, |t, _| {
                        t.sessions[0].write(&b"\x1b"[..]);
                        let path = std::env::temp_dir().join("nexora-r01-throughput.txt");
                        let line = format!("{:0>99}\n", "");
                        let body: String = (0..100_000).map(|i| format!("{i:06} {}", &line[7..])).collect();
                        let _ = std::fs::write(&path, body);
                        let command = format!(
                            "cmd /c type \"{}\"; Write-Output ('R01' + 'DONE')\r",
                            path.display()
                        );
                        t.throughput_start = Some(Instant::now());
                        t.sessions[0].write(command.into_bytes());
                    });
                    println!("throughput: 10 MB");
                })?;
                let started = Instant::now();
                loop {
                    executor.timer(Duration::from_millis(50)).await;
                    let done = this.update(cx, |p, cx| p.term.read(cx).throughput.is_some())?;
                    if done || started.elapsed() > Duration::from_secs(120) {
                        break;
                    }
                }
            }
            this.update(cx, |p, cx| {
                p.report(cx);
                cx.quit();
            })?;
            anyhow::Ok(())
        })
        .detach();
    }

    fn report(&self, cx: &App) {
        let (private, ws) = sys::memory();
        let m = &self.m;
        let t = self.term.read(cx);
        let throughput_s = t.throughput.map_or(0.0, |d| d.as_secs_f64());
        let report = format!(
            "{{\n  \"renderer\": \"GPUI (Direct3D 11)\",\n  \"refresh_hz\": {:.0},\n  \"projects\": {},\n  \"projects_from_db\": {},\n  \"terminals\": {},\n  \"first_frame_ms\": {:.0},\n  \"idle_cpu_percent_of_one_core\": {:.3},\n  \"idle_renders\": {},\n  \"idle_terminal_wakes\": {},\n  \"idle_private_mb\": {:.1},\n  \"idle_working_set_mb\": {:.1},\n  \"scroll_frames\": {},\n  \"scroll_dropped\": {},\n  \"latency_ms_median\": {:.2},\n  \"latency_ms_p99\": {:.2},\n  \"latency_ms_max\": {:.2},\n  \"throughput_s\": {:.2},\n  \"throughput_mb_s\": {:.2},\n  \"final_private_mb\": {:.1},\n  \"final_working_set_mb\": {:.1}\n}}\n",
            m.refresh_hz,
            self.projects.all.len(),
            self.projects.from_db,
            t.sessions.len(),
            m.first_frame.map_or(0.0, |d| d.as_secs_f64() * 1000.0),
            m.idle_cpu_percent,
            m.idle_renders,
            m.idle_wakes,
            m.idle_private as f64 / 1048576.0,
            m.idle_working_set as f64 / 1048576.0,
            m.scroll_frames,
            m.scroll_dropped,
            percentile(&t.latencies, 0.5),
            percentile(&t.latencies, 0.99),
            percentile(&t.latencies, 1.0),
            throughput_s,
            if throughput_s > 0.0 {
                10.0 / throughput_s
            } else {
                0.0
            },
            private as f64 / 1048576.0,
            ws as f64 / 1048576.0,
        );
        print!("{report}");
        let path = std::env::var_os("NEXORA_R01_REPORT")
            .map_or_else(|| std::env::temp_dir().join("nexora-r01-report.json"), Into::into);
        let _ = std::fs::write(&path, report);
        println!("report: {}", path.display());
    }

    // ------------------------------------------------------------ frame hooks

    fn frame_hooks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.m.renders += 1;
        if self.m.first_frame.is_none() {
            self.m.first_frame = Some(Duration::ZERO);
            cx.on_next_frame(window, |p, window, cx| {
                p.m.first_frame = Some(sys::cpu_and_age().1);
                stage("first frame");
                p.spawn_terminals(window, cx);
                if p.measure {
                    p.start_measures(window, cx);
                }
            });
        }
        // Scroll benchmark: one row per frame.
        if self.phase == Phase::Scroll {
            let now = Instant::now();
            if let Some(last) = self.m.last_frame {
                let expected = 1.0 / self.m.refresh_hz.max(30.0);
                let interval = (now - last).as_secs_f64();
                self.m.scroll_frames += 1;
                if interval > expected * 1.5 {
                    self.m.scroll_dropped += ((interval / expected).round() as u64).saturating_sub(1);
                }
            }
            self.m.last_frame = Some(now);
            let max = self.filtered.len() as f32 * ROW_H;
            self.scroll_y = (self.scroll_y + ROW_H) % max.max(1.0);
            self.scroll
                .0
                .borrow()
                .base_handle
                .set_offset(point(px(0.0), px(-self.scroll_y)));
            window.request_animation_frame();
        }
    }

    // ------------------------------------------------------------ elements

    fn header(&self) -> impl IntoElement {
        let subtitle = format!(
            "Prototype R01 · Rust + GPUI (Direct3D 11) · {} projets ({} de la base)",
            self.projects.all.len(),
            self.projects.from_db
        );
        div()
            .id("header")
            .h(px(HEADER_H))
            .flex()
            .items_center()
            .gap_4()
            .px_4()
            .bg(linear_gradient(
                90.0,
                linear_color_stop(rgba(0x5b5bd6e6), 0.0),
                linear_color_stop(rgba(0x178fb8d9), 1.0),
            ))
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(0xffffff))
                    .child("NEXORA"),
            )
            .child(div().text_sm().text_color(rgba(0xffffffcc)).child(subtitle))
            .with_animation(
                "header-in",
                Animation::new(Duration::from_millis(600)),
                |el, delta| el.opacity(delta),
            )
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let projects = self.projects.clone();
        let filtered = self.filtered.clone();
        let selected = self.selected;
        card()
            .id("projects")
            .key_context("Nav")
            .track_focus(&self.list_focus)
            .tab_stop(true)
            .role(Role::ListBox)
            .aria_label(SharedString::from(format!("Projets ({})", self.filtered.len())))
            .focus(|s| s.border_color(rgb(0x7e8cff)))
            .on_key_down(cx.listener(Self::list_key))
            .flex_1()
            .min_h_0()
            .p_1()
            .child(
                uniform_list(
                    "rows",
                    filtered.len(),
                    cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                        range
                            .map(|ix| {
                                let (name, path) = &projects.all[filtered[ix] as usize];
                                div()
                                    .id(ix)
                                    .role(Role::ListBoxOption)
                                    .aria_label(SharedString::from(format!("{name}, {path}")))
                                    .aria_selected(ix == selected)
                                    .h(px(ROW_H))
                                    .px_3()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .rounded_lg()
                                    .when(ix == selected, |el| el.bg(rgba(0x5b5bd655)))
                                    .hover(|el| el.bg(rgba(0xffffff12)))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        window.focus(&this.list_focus, cx);
                                        this.select(ix, cx);
                                    }))
                                    .child(
                                        div()
                                            .w(px(170.0))
                                            .truncate()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xe8eaef))
                                            .child(name.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .truncate()
                                            .text_xs()
                                            .text_color(rgb(0x7a808c))
                                            .child(path.clone()),
                                    )
                            })
                            .collect()
                    }),
                )
                .track_scroll(&self.scroll)
                .h_full(),
            )
    }

    fn demo(&self, cx: &mut Context<Self>) -> impl IntoElement {
        card()
            .h(px(DEMO_H))
            .p_4()
            .flex()
            .gap_4()
            .child(div().flex_1().min_w_0().text_base().text_color(rgb(0xe8eaef)).child(
                "Rendu natif GPUI, aucune WebView. Déjà vu : où êtes-vous ? Ça marche ! é è à ù ç ô œ € « guillemets » … \
                 Emojis 🚀✨🎉 · 你好世界 · Ελληνικά · Привет · العربية",
            ))
            .child(
                div().flex().flex_col().justify_end().child(
                    div()
                        .id("run")
                        .key_context("Nav")
                        .track_focus(&self.button_focus)
                        .tab_stop(true)
                        .role(Role::Button)
                        .aria_label("Lancer Get-ChildItem dans le terminal")
                        .px_4()
                        .py_2()
                        .rounded_lg()
                        .border_2()
                        .border_color(gpui::transparent_black())
                        .focus(|s| s.border_color(rgb(0x7e8cff)))
                        .bg(linear_gradient(
                            135.0,
                            linear_color_stop(rgb(0x6a5cf0), 0.0),
                            linear_color_stop(rgb(0x2f8fd8), 1.0),
                        ))
                        .hover(|s| s.opacity(0.9))
                        .cursor_pointer()
                        .text_color(rgb(0xffffff))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .on_click(cx.listener(|this, _, window, cx| this.run_button(window, cx)))
                        .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                            if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                                this.run_button(window, cx);
                                cx.stop_propagation();
                            }
                        }))
                        .child("Lancer Get-ChildItem"),
                ),
            )
    }
}

impl Render for Proto {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame_hooks(window, cx);
        div()
            .id("root")
            .role(Role::Application)
            .aria_label("NEXORA prototype R01")
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrev, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|this, _: &NextTerminal, _, cx| {
                this.term.update(cx, |t, cx| {
                    t.active = (t.active + 1) % t.sessions.len().max(1);
                    cx.notify();
                });
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgba(0x14161bd9))
            .text_color(rgb(0xe8eaef))
            .font_family("Segoe UI Variable Text")
            .text_size(px(13.5))
            .child(self.header())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(GAP))
                    .p(px(GAP))
                    .child(
                        div()
                            .w(px(LIST_W))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(card().key_context("Nav").px_3().py_2().child(self.input.clone()))
                            .child(self.list(cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(GAP))
                            .child(self.demo(cx))
                            .child(
                                self.term
                                    .clone()
                                    .cached(StyleRefinement::default().flex_1().min_h_0()),
                            ),
                    ),
            )
    }
}

fn main() {
    stage("main");
    gpui_platform::application().run(|cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("backspace", input::Backspace, Some("TextInput")),
            KeyBinding::new("delete", input::Delete, Some("TextInput")),
            KeyBinding::new("left", input::Left, Some("TextInput")),
            KeyBinding::new("right", input::Right, Some("TextInput")),
            KeyBinding::new("shift-left", input::SelectLeft, Some("TextInput")),
            KeyBinding::new("shift-right", input::SelectRight, Some("TextInput")),
            KeyBinding::new("ctrl-a", input::SelectAll, Some("TextInput")),
            KeyBinding::new("ctrl-v", input::Paste, Some("TextInput")),
            KeyBinding::new("ctrl-c", input::Copy, Some("TextInput")),
            KeyBinding::new("ctrl-x", input::Cut, Some("TextInput")),
            KeyBinding::new("home", input::Home, Some("TextInput")),
            KeyBinding::new("end", input::End, Some("TextInput")),
            KeyBinding::new("tab", FocusNext, Some("Nav")),
            KeyBinding::new("shift-tab", FocusPrev, Some("Nav")),
            KeyBinding::new("f6", FocusNext, None),
            KeyBinding::new("f7", NextTerminal, None),
        ]);
        stage("app ready");
        let bounds = Bounds::centered(None, size(px(1320.0), px(820.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::MicaBackdrop,
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("NEXORA prototype R01".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                let view = cx.new(|cx| Proto::new(window, cx));
                stage("window");
                view
            },
        )
        .detach();
        cx.activate(true);
    });
}
