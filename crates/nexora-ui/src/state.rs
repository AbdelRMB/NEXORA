//! The state model of the interface: domain events reach the views, and
//! work runs off the interface thread.
//!
//! - [`BusBridge`] reads the core [`Bus`] on one thread and hands each event
//!   to the interface thread; a view registers with [`observe_events`] and
//!   usually calls `cx.notify()` in its handler.
//! - [`Resource`] is a value loaded in the background: loading, ready or
//!   failed, and loaded again on demand (retry, refresh).

use std::cell::RefCell;
use std::rc::Rc;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{App, AppContext, Context, Global, Task, WeakEntity};
use nexora_core::{AppError, Bus, Event, EventName};

type Run = Box<dyn FnMut(&Event, &mut App)>;

struct Listener {
    names: &'static [EventName],
    /// Whether its view still exists.
    alive: Box<dyn Fn() -> bool>,
    run: Run,
}

#[derive(Default)]
struct Listeners {
    list: Vec<Listener>,
    /// The length at which those of the views gone are looked for: some
    /// events never come, and would never clean them.
    crowded: usize,
}

/// Below this, the listeners of the views gone wait.
const FEW: usize = 64;

impl Listeners {
    fn add(&mut self, listener: Listener) {
        if self.list.len() >= self.crowded.max(FEW) {
            self.list.retain(|l| (l.alive)());
            self.crowded = self.list.len() * 2;
        }
        self.list.push(listener);
    }
}

/// Forwards the events of the core bus to the views. Installed once per
/// application by [`BusBridge::install`].
pub struct BusBridge {
    listeners: Rc<RefCell<Listeners>>,
    _pump: Task<()>,
}

impl Global for BusBridge {}

impl std::fmt::Debug for BusBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BusBridge").finish_non_exhaustive()
    }
}

impl BusBridge {
    /// Starts reading `bus`. Events are delivered in order on the interface
    /// thread. The reading thread ends with the bus or the application.
    pub fn install(bus: &Bus, cx: &mut App) {
        let subscription = bus.subscribe(None, 0);
        let listeners = Rc::new(RefCell::new(Listeners::default()));
        let shared = listeners.clone();
        let pump = if cx.background_executor().is_test() {
            // The test scheduler is deterministic: no other thread may wake
            // it. Poll on its simulated clock instead.
            cx.spawn(async move |cx| {
                loop {
                    while let Some(event) = subscription.try_recv() {
                        dispatch(&shared, &event, cx);
                    }
                    if subscription.is_ended() {
                        return;
                    }
                    cx.background_executor().timer(TEST_POLL).await;
                }
            })
        } else {
            let (tx, mut rx) = mpsc::unbounded::<Event>();
            let spawned = std::thread::Builder::new()
                .name("nexora-ui-bus".into())
                .spawn(move || {
                    while let Some(event) = subscription.recv() {
                        if tx.unbounded_send(event).is_err() {
                            return;
                        }
                    }
                });
            if let Err(e) = spawned {
                tracing::error!(error = %e, "cannot start the event bridge");
            }
            cx.spawn(async move |cx| {
                while let Some(event) = rx.next().await {
                    dispatch(&shared, &event, cx);
                }
            })
        };
        cx.set_global(BusBridge {
            listeners,
            _pump: pump,
        });
    }
}

/// How often the test pump reads the bus (simulated time).
const TEST_POLL: std::time::Duration = std::time::Duration::from_millis(10);

fn dispatch(listeners: &Rc<RefCell<Listeners>>, event: &Event, cx: &mut gpui::AsyncApp) {
    // Handlers run without the borrow: they may register others.
    let mut list = std::mem::take(&mut listeners.borrow_mut().list);
    cx.update(|cx| {
        for listener in &mut list {
            if listener.names.contains(&event.name) {
                (listener.run)(event, cx);
            }
        }
        list.retain(|l| (l.alive)());
    });
    let mut current = listeners.borrow_mut();
    list.append(&mut current.list);
    current.list = list;
}

/// Calls `handler` on the view for each event named in `names`, as long as
/// the view exists. Does nothing if no [`BusBridge`] is installed.
pub fn observe_events<V: 'static>(
    cx: &mut Context<V>,
    names: &'static [EventName],
    mut handler: impl FnMut(&mut V, &Event, &mut Context<V>) + 'static,
) {
    let view: WeakEntity<V> = cx.weak_entity();
    let Some(bridge) = cx.try_global::<BusBridge>() else {
        return;
    };
    let there = view.clone();
    let listener = Listener {
        names,
        alive: Box::new(move || there.is_upgradable()),
        run: Box::new(move |event, cx| {
            let _ = view.update(cx, |view, cx| handler(view, event, cx));
        }),
    };
    bridge.listeners.borrow_mut().add(listener);
}

/// A value loaded in the background.
#[derive(Debug)]
pub enum Load<T> {
    /// Never asked.
    Idle,
    /// Being loaded.
    Loading,
    /// Loaded.
    Ready(T),
    /// The load failed; [`Resource::load`] again to retry.
    Failed(AppError),
}

/// A value of a view loaded off the interface thread. A new load replaces
/// the one in progress: a late result is ignored.
#[derive(Debug)]
pub struct Resource<T> {
    state: Load<T>,
    generation: u64,
    task: Option<Task<()>>,
}

impl<T> Default for Resource<T> {
    fn default() -> Self {
        Self {
            state: Load::Idle,
            generation: 0,
            task: None,
        }
    }
}

impl<T: Send + 'static> Resource<T> {
    /// The current state.
    #[must_use]
    pub fn state(&self) -> &Load<T> {
        &self.state
    }

    /// The value, once loaded.
    #[must_use]
    pub fn value(&self) -> Option<&T> {
        match &self.state {
            Load::Ready(value) => Some(value),
            _ => None,
        }
    }

    /// Runs `work` on the background pool; when it ends, stores the result
    /// in the resource that `field` selects on the view, and redraws it.
    pub fn load<V: 'static>(
        &mut self,
        cx: &mut Context<V>,
        field: fn(&mut V) -> &mut Resource<T>,
        work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
    ) {
        self.generation += 1;
        let generation = self.generation;
        self.state = Load::Loading;
        let running = cx.background_spawn(async move { work() });
        self.task = Some(cx.spawn(async move |view, cx| {
            let result = running.await;
            let _ = view.update(cx, |view, cx| {
                let resource = field(view);
                if resource.generation == generation {
                    resource.state = match result {
                        Ok(value) => Load::Ready(value),
                        Err(e) => Load::Failed(e),
                    };
                    resource.task = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use nexora_core::ErrorCode;

    const PING: EventName = EventName::new("test.ping");
    const OTHER: EventName = EventName::new("test.other");

    #[derive(Default)]
    struct Counter {
        pings: usize,
        resource: Resource<usize>,
    }

    fn settle(cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.executor().advance_clock(TEST_POLL * 2);
        cx.run_until_parked();
    }

    #[gpui::test]
    fn events_reach_living_views(cx: &mut TestAppContext) {
        let bus = Bus::default();
        cx.update(|cx| BusBridge::install(&bus, cx));
        let view = cx.new(|cx| {
            observe_events(cx, &[PING], |this: &mut Counter, _, cx| {
                this.pings += 1;
                cx.notify();
            });
            Counter::default()
        });
        bus.notify(PING);
        bus.notify(OTHER);
        bus.notify(PING);
        settle(cx);
        assert_eq!(view.read_with(cx, |v, _| v.pings), 2);
        // A dropped view is forgotten.
        drop(view);
        cx.run_until_parked();
        bus.notify(PING);
        settle(cx);
        assert_eq!(
            cx.update(|cx| cx.global::<BusBridge>().listeners.borrow().list.len()),
            0
        );
    }

    #[gpui::test]
    fn views_gone_are_forgotten_without_their_event(cx: &mut TestAppContext) {
        let bus = Bus::default();
        cx.update(|cx| BusBridge::install(&bus, cx));
        let watch = |cx: &mut TestAppContext| {
            cx.new(|cx| {
                observe_events(cx, &[PING], |this: &mut Counter, _, _| this.pings += 1);
                Counter::default()
            })
        };
        let kept = watch(cx);
        for _ in 0..FEW * 10 {
            drop(watch(cx));
            cx.run_until_parked();
        }
        let list = cx.update(|cx| cx.global::<BusBridge>().listeners.borrow().list.len());
        assert!(list <= FEW, "{list} listeners");
        bus.notify(PING);
        settle(cx);
        assert_eq!(kept.read_with(cx, |v, _| v.pings), 1);
    }

    #[gpui::test]
    fn resources_load_fail_and_ignore_late_results(cx: &mut TestAppContext) {
        let view = cx.new(|_| Counter::default());
        view.update(cx, |v, cx| {
            v.resource
                .load(cx, |v| &mut v.resource, || Err(AppError::new(ErrorCode::DbBusy)));
        });
        assert!(view.read_with(cx, |v, _| matches!(v.resource.state(), Load::Loading)));
        settle(cx);
        assert!(view.read_with(
            cx,
            |v, _| matches!(v.resource.state(), Load::Failed(e) if e.code() == ErrorCode::DbBusy)
        ));
        // Two loads: only the last one counts.
        view.update(cx, |v, cx| {
            v.resource.load(cx, |v| &mut v.resource, || Ok(1));
            v.resource.load(cx, |v| &mut v.resource, || Ok(2));
        });
        settle(cx);
        assert_eq!(view.read_with(cx, |v, _| v.resource.value().copied()), Some(2));
    }
}
