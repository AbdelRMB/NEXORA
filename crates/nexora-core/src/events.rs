//! In-process publish/subscribe event bus.
//!
//! Publishing never blocks: when a subscriber's queue is full, its oldest
//! events are dropped and a [`BUS_LAGGED`] event is queued so that it can
//! resynchronise. Payloads stay typed (no serialisation); they must never
//! contain a secret or file content, as events may be logged.

use std::any::Any;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock, Weak};
use std::time::{Duration, SystemTime};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TryRecvError, TrySendError, bounded};

use crate::clock::{Clock, SystemClock};

/// Identifies an event type, such as `settings.changed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventName(&'static str);

impl EventName {
    /// An event name; names are stable and never renamed.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    /// The stable text of the name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for EventName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// A subscriber lost events and must reload its data.
pub const BUS_LAGGED: EventName = EventName::new("core.busLagged");
/// The main window is shown.
pub const APP_READY: EventName = EventName::new("app.ready");
/// Settings changed (payload: the keys).
pub const SETTINGS_CHANGED: EventName = EventName::new("settings.changed");
/// Progress of a background job.
pub const JOB_PROGRESS: EventName = EventName::new("jobs.progress");
/// A background job ended.
pub const JOB_FINISHED: EventName = EventName::new("jobs.finished");

/// Queue size of a subscriber when none is given.
pub const DEFAULT_SUBSCRIBER_BUFFER: usize = 256;

/// A notification published on the [`Bus`].
#[derive(Clone)]
pub struct Event {
    /// The event type.
    pub name: EventName,
    /// Version of the payload format.
    pub version: u32,
    /// Time of publication.
    pub time: SystemTime,
    /// Identifier of the user action that caused the event, if any.
    pub correlation: Option<Arc<str>>,
    payload: Option<Arc<dyn Any + Send + Sync>>,
}

impl Event {
    /// The payload, if it is a `T`.
    #[must_use]
    pub fn payload<T: Any>(&self) -> Option<&T> {
        self.payload
            .as_deref()
            .and_then(|p| (p as &dyn Any).downcast_ref())
    }
}

impl fmt::Debug for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Event")
            .field("name", &self.name)
            .field("version", &self.version)
            .field("correlation", &self.correlation)
            .finish_non_exhaustive()
    }
}

type Filter = Box<dyn Fn(EventName) -> bool + Send + Sync>;

struct Subscriber {
    id: u64,
    filter: Option<Filter>,
    tx: Sender<Event>,
    // A receiver of the same queue, to drop the oldest events when it is full.
    rx: Receiver<Event>,
    lagged: Mutex<bool>,
}

struct Inner {
    clock: Arc<dyn Clock>,
    // `None` once the bus is closed.
    subscribers: RwLock<Option<Vec<Arc<Subscriber>>>>,
    next_id: AtomicU64,
}

/// The event bus. Cloning gives another handle to the same bus.
#[derive(Clone)]
pub struct Bus {
    inner: Arc<Inner>,
}

impl fmt::Debug for Bus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bus").finish_non_exhaustive()
    }
}

impl Default for Bus {
    fn default() -> Self {
        Self::new(Arc::new(SystemClock))
    }
}

impl Bus {
    /// An empty bus that dates events with `clock`.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            inner: Arc::new(Inner {
                clock,
                subscribers: RwLock::new(Some(Vec::new())),
                next_id: AtomicU64::new(1),
            }),
        }
    }

    /// Delivers an event to every subscriber that accepts its name.
    pub fn publish<T: Any + Send + Sync>(&self, name: EventName, payload: T) {
        self.publish_event(name, Some(Arc::new(payload)), None);
    }

    /// Delivers an event without payload.
    pub fn notify(&self, name: EventName) {
        self.publish_event(name, None, None);
    }

    /// Delivers an event caused by the user action `correlation`.
    pub fn publish_correlated<T: Any + Send + Sync>(&self, name: EventName, payload: T, correlation: &str) {
        self.publish_event(name, Some(Arc::new(payload)), Some(Arc::from(correlation)));
    }

    fn publish_event(
        &self,
        name: EventName,
        payload: Option<Arc<dyn Any + Send + Sync>>,
        correlation: Option<Arc<str>>,
    ) {
        let event = Event {
            name,
            version: 1,
            time: self.inner.clock.now(),
            correlation,
            payload,
        };
        let subscribers = self
            .inner
            .subscribers
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        for sub in subscribers.iter().flatten() {
            if sub.filter.as_ref().is_none_or(|f| f(name)) {
                sub.send(event.clone(), &*self.inner.clock);
            }
        }
    }

    /// Subscribes to the events accepted by `filter` (every event if `None`),
    /// with a queue of `buffer` events (at least 2; 0 uses the default).
    /// Dropping the subscription ends it.
    pub fn subscribe(
        &self,
        filter: Option<Box<dyn Fn(EventName) -> bool + Send + Sync>>,
        buffer: usize,
    ) -> Subscription {
        let capacity = if buffer == 0 {
            DEFAULT_SUBSCRIBER_BUFFER
        } else {
            buffer.max(2)
        };
        let (tx, rx) = bounded(capacity);
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let mut subscribers = self
            .inner
            .subscribers
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(list) = subscribers.as_mut() {
            list.push(Arc::new(Subscriber {
                id,
                filter,
                tx,
                rx: rx.clone(),
                lagged: Mutex::new(false),
            }));
        }
        // On a closed bus, `tx` is dropped here: the subscription is ended.
        Subscription {
            rx,
            bus: Arc::downgrade(&self.inner),
            id,
        }
    }

    /// Ends every subscription. Later publications are ignored.
    pub fn close(&self) {
        *self
            .inner
            .subscribers
            .write()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Subscriber {
    fn send(&self, event: Event, clock: &dyn Clock) {
        let mut lagged = self.lagged.lock().unwrap_or_else(PoisonError::into_inner);
        let event = match self.tx.try_send(event) {
            Ok(()) => {
                // Room was available: any previous lag episode is over.
                *lagged = false;
                return;
            }
            Err(TrySendError::Disconnected(_)) => return,
            Err(TrySendError::Full(event)) => event,
        };
        // Queue full: drop the oldest events to make room for the new event
        // and, once per lag episode, a BUS_LAGGED marker. A dropped marker is
        // queued again so that the subscriber always learns it must reload.
        let mut need = if *lagged { 1 } else { 2 };
        let mut dropped = 0;
        while dropped < need {
            match self.rx.try_recv() {
                Ok(old) => {
                    if old.name == BUS_LAGGED && *lagged {
                        *lagged = false;
                        need = 2;
                    }
                    dropped += 1;
                }
                Err(_) => break,
            }
        }
        if !*lagged {
            *lagged = true;
            let marker = Event {
                name: BUS_LAGGED,
                version: 1,
                time: clock.now(),
                correlation: None,
                payload: None,
            };
            let _ = self.tx.try_send(marker);
        }
        let _ = self.tx.try_send(event);
    }
}

/// A subscription to the bus; dropping it unsubscribes.
pub struct Subscription {
    rx: Receiver<Event>,
    bus: Weak<Inner>,
    id: u64,
}

impl fmt::Debug for Subscription {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Subscription")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl Subscription {
    /// Waits for the next event; `None` once the subscription is ended.
    #[must_use]
    pub fn recv(&self) -> Option<Event> {
        self.rx.recv().ok()
    }

    /// The next event if one is queued.
    #[must_use]
    pub fn try_recv(&self) -> Option<Event> {
        self.rx.try_recv().ok()
    }

    /// Waits at most `timeout` for the next event.
    ///
    /// # Errors
    ///
    /// [`RecvTimeoutError::Timeout`] if nothing arrived,
    /// [`RecvTimeoutError::Disconnected`] once the subscription is ended.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<Event, RecvTimeoutError> {
        self.rx.recv_timeout(timeout)
    }

    /// Whether the subscription is ended and its queue empty.
    #[must_use]
    pub fn is_ended(&self) -> bool {
        matches!(self.rx.try_recv(), Err(TryRecvError::Disconnected))
    }

    /// Number of queued events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rx.len()
    }

    /// Whether no event is queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rx.is_empty()
    }

    /// The underlying receiver, to wait on several sources (`select!`).
    #[must_use]
    pub fn receiver(&self) -> &Receiver<Event> {
        &self.rx
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(bus) = self.bus.upgrade() {
            let mut subscribers = bus.subscribers.write().unwrap_or_else(PoisonError::into_inner);
            if let Some(list) = subscribers.as_mut() {
                list.retain(|s| s.id != self.id);
            }
        }
    }
}

/// A filter accepting only the given event names.
#[must_use]
pub fn names(names: &'static [EventName]) -> Option<Box<dyn Fn(EventName) -> bool + Send + Sync>> {
    Some(Box::new(move |name| names.contains(&name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivers_filtered_events() {
        let bus = Bus::default();
        let all = bus.subscribe(None, 0);
        let settings = bus.subscribe(names(&[SETTINGS_CHANGED]), 0);
        bus.publish(SETTINGS_CHANGED, vec!["appearance.theme".to_string()]);
        bus.notify(APP_READY);
        assert_eq!(all.len(), 2);
        let event = settings.recv().unwrap();
        assert_eq!(event.name, SETTINGS_CHANGED);
        assert_eq!(event.payload::<Vec<String>>().unwrap(), &["appearance.theme"]);
        assert!(event.payload::<u32>().is_none());
        assert!(settings.is_empty(), "the filter refused app.ready");
    }

    #[test]
    fn slow_subscriber_never_blocks_the_publisher() {
        let bus = Bus::default();
        let sub = bus.subscribe(None, 4);
        let publisher = {
            let bus = bus.clone();
            std::thread::spawn(move || {
                for i in 0..1000_u32 {
                    bus.publish(JOB_PROGRESS, i);
                }
            })
        };
        publisher.join().unwrap();
        let events: Vec<Event> = std::iter::from_fn(|| sub.try_recv()).collect();
        assert!(
            events.iter().any(|e| e.name == BUS_LAGGED),
            "a lag marker must be queued"
        );
        assert_eq!(
            events.last().unwrap().payload::<u32>(),
            Some(&999),
            "the newest event is kept"
        );

        // Once caught up, a new overflow emits a new marker.
        for _ in 0..10 {
            bus.publish(JOB_PROGRESS, 0_u32);
        }
        let names: Vec<EventName> = std::iter::from_fn(|| sub.try_recv()).map(|e| e.name).collect();
        assert!(
            names.contains(&BUS_LAGGED),
            "expected a new marker, got {names:?}"
        );
    }

    #[test]
    fn close_and_unsubscribe_end_subscriptions() {
        let bus = Bus::default();
        let first = bus.subscribe(None, 0);
        let second = bus.subscribe(None, 0);
        drop(first);
        bus.publish(APP_READY, ());
        assert_eq!(second.len(), 1);
        bus.close();
        let _ = second.try_recv();
        assert!(second.is_ended(), "close ends every subscription");
        bus.notify(APP_READY); // ignored, no panic
        let late = bus.subscribe(None, 0);
        assert!(
            late.is_ended(),
            "subscribing to a closed bus gives an ended subscription"
        );
    }

    #[test]
    fn concurrent_use() {
        let bus = Bus::default();
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let bus = bus.clone();
                std::thread::spawn(move || {
                    let sub = bus.subscribe(None, 8);
                    for _ in 0..50 {
                        bus.notify(JOB_PROGRESS);
                        let _ = sub.try_recv();
                    }
                })
            })
            .collect();
        let closer = {
            let bus = bus.clone();
            std::thread::spawn(move || bus.close())
        };
        for t in threads {
            t.join().unwrap();
        }
        closer.join().unwrap();
    }

    #[test]
    fn events_are_dated_by_the_clock() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let bus = Bus::new(Arc::new(crate::clock::FakeClock::new(start)));
        let sub = bus.subscribe(None, 0);
        bus.publish_correlated(APP_READY, (), "action-1");
        let event = sub.recv().unwrap();
        assert_eq!(event.time, start);
        assert_eq!(event.correlation.as_deref(), Some("action-1"));
    }
}
