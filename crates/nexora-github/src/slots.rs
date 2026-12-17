//! Requests in flight are bounded; a freed slot goes to the most urgent
//! waiting request, oldest first.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::client::Priority;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug)]
struct State {
    free: usize,
    waiting: Vec<(Priority, u64)>,
    seq: u64,
}

/// Slots for the requests.
#[derive(Debug)]
pub(crate) struct Slots {
    state: Mutex<State>,
    changed: Condvar,
}

/// A slot, given back when dropped.
#[derive(Debug)]
pub(crate) struct Slot<'a>(&'a Slots);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        lock(&self.0.state).free += 1;
        self.0.changed.notify_all();
    }
}

impl Slots {
    pub fn new(n: usize) -> Self {
        Self {
            state: Mutex::new(State {
                free: n,
                waiting: Vec::new(),
                seq: 0,
            }),
            changed: Condvar::new(),
        }
    }

    /// Waits for a slot.
    pub fn acquire(&self, p: Priority) -> Slot<'_> {
        let mut s = lock(&self.state);
        if s.free > 0 && s.waiting.is_empty() {
            s.free -= 1;
            return Slot(self);
        }
        s.seq += 1;
        let me = (p, s.seq);
        s.waiting.push(me);
        loop {
            if s.free > 0 && s.waiting.iter().min() == Some(&me) {
                s.waiting.retain(|w| *w != me);
                s.free -= 1;
                break;
            }
            s = self.changed.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
        drop(s);
        // Another waiter may be next if slots remain.
        self.changed.notify_all();
        Slot(self)
    }

    #[cfg(test)]
    pub fn waiting(&self) -> usize {
        lock(&self.state).waiting.len()
    }
}
