//! One running instance of the application per user session. A second
//! launch asks the first instance to show itself, then quits.

use nexora_core::AppError;

/// The lock of the running instance; released when dropped.
#[derive(Debug)]
pub struct SingleInstance {
    #[cfg(windows)]
    mutex: windows::Win32::Foundation::HANDLE,
    #[cfg(windows)]
    event: windows::Win32::Foundation::HANDLE,
}

// SAFETY: the handles are kernel objects usable from any thread.
unsafe impl Send for SingleInstance {}
// SAFETY: the handles are only read; kernel calls on them are thread safe.
unsafe impl Sync for SingleInstance {}

/// The result of [`SingleInstance::acquire`].
#[derive(Debug)]
pub enum Acquired {
    /// This process is the first instance.
    First(SingleInstance),
    /// Another instance runs; it was asked to show itself.
    AlreadyRunning,
}

#[cfg(windows)]
impl SingleInstance {
    /// Takes the instance lock named after `app_id` (per user session). If
    /// another instance holds it, signals it to show itself.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if the lock or the signal cannot be created.
    pub fn acquire(app_id: &str) -> Result<Acquired, AppError> {
        use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
        use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, SetEvent};
        use windows::core::HSTRING;

        let mutex_name = HSTRING::from(format!(r"Local\{app_id}.instance"));
        let event_name = HSTRING::from(format!(r"Local\{app_id}.activate"));
        // SAFETY: a valid name; default security; not initially owned.
        let mutex = unsafe { CreateMutexW(None, false, &mutex_name) }.map_err(AppError::internal)?;
        // SAFETY: reads the error of the call just above on this thread.
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        // SAFETY: a valid name; auto-reset event, initially not signalled.
        let event = match unsafe { CreateEventW(None, false, false, &event_name) } {
            Ok(event) => event,
            Err(e) => {
                // SAFETY: `mutex` was created above and is closed once.
                let _ = unsafe { CloseHandle(mutex) };
                return Err(AppError::internal(e));
            }
        };
        if existed {
            // SAFETY: `event` is open; wakes the first instance.
            let _ = unsafe { SetEvent(event) };
            // SAFETY: both handles were created above and are closed once.
            unsafe {
                let _ = CloseHandle(event);
                let _ = CloseHandle(mutex);
            }
            return Ok(Acquired::AlreadyRunning);
        }
        Ok(Acquired::First(Self { mutex, event }))
    }

    /// Calls `on_activate` on a background thread each time another launch
    /// asks this instance to show itself.
    pub fn on_activation(&self, on_activate: impl Fn() + Send + 'static) {
        use windows::Win32::Foundation::WAIT_OBJECT_0;
        use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
        let event = self.event.0 as isize;
        std::thread::spawn(move || {
            let handle = windows::Win32::Foundation::HANDLE(event as *mut _);
            // SAFETY: the event stays open while the instance lives; the
            // process ends with the application, which owns the instance.
            while unsafe { WaitForSingleObject(handle, INFINITE) } == WAIT_OBJECT_0 {
                on_activate();
            }
        });
    }
}

#[cfg(windows)]
impl Drop for SingleInstance {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        // SAFETY: both handles belong to this instance and are closed once.
        unsafe {
            let _ = CloseHandle(self.event);
            let _ = CloseHandle(self.mutex);
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_second_launch_activates_the_first() {
        let id = format!("NEXORA-test-{}", nexora_core::Id::new());
        let Acquired::First(first) = SingleInstance::acquire(&id).unwrap() else {
            panic!("first launch refused")
        };
        let (tx, rx) = mpsc::channel();
        first.on_activation(move || {
            let _ = tx.send(());
        });
        assert!(matches!(
            SingleInstance::acquire(&id).unwrap(),
            Acquired::AlreadyRunning
        ));
        rx.recv_timeout(Duration::from_secs(5))
            .expect("the first instance was not activated");
        drop(first);
        assert!(
            matches!(SingleInstance::acquire(&id).unwrap(), Acquired::First(_)),
            "the lock is released"
        );
    }
}
