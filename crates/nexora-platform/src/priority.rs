//! Background priority: long scans must not slow down the machine.

/// Runs `f` on the current thread with its processor and I/O priority
/// lowered (Windows background mode), then restores them. Call it from a
/// thread dedicated to the work.
pub fn run_in_background<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END,
        };
        // SAFETY: the pseudo handle of the current thread is always valid.
        let lowered = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) }.is_ok();
        let result = f();
        if lowered {
            // SAFETY: as above; ends the background mode begun on this thread.
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END) };
        }
        result
    }
    #[cfg(not(windows))]
    {
        f()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn runs_the_work_and_returns_its_result() {
        assert_eq!(super::run_in_background(|| 21 * 2), 42);
        // Nested calls are harmless.
        assert_eq!(super::run_in_background(|| super::run_in_background(|| 1)), 1);
    }
}
