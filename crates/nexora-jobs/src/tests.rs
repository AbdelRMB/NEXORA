use super::*;
use nexora_core::events::names;
use nexora_core::{FakeClock, SystemClock};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

fn manager(slots: usize) -> (Manager, Bus) {
    let bus = Bus::default();
    (Manager::new(bus.clone(), Arc::new(SystemClock), slots), bus)
}

fn finished(sub: &nexora_core::Subscription) -> JobFinished {
    let event = sub
        .recv_timeout(Duration::from_secs(5))
        .expect("no jobs.finished event");
    event.payload::<JobFinished>().unwrap().clone()
}

#[test]
fn runs_and_reports_the_end() {
    let (m, bus) = manager(2);
    let sub = bus.subscribe(names(&[JOB_FINISHED]), 0);
    let id = m
        .submit(Spec::new("test.ok", "a", PRIORITY_NORMAL, |job| {
            job.progress(1, 2, "phase", "");
            Ok(())
        }))
        .unwrap();
    let end = finished(&sub);
    assert_eq!((end.id, end.state, end.code), (id, State::Succeeded, None));

    m.submit(Spec::new("test.fail", "a", PRIORITY_NORMAL, |_| {
        Err(AppError::new(ErrorCode::GitLocked))
    }))
    .unwrap();
    let end = finished(&sub);
    assert_eq!((end.state, end.code), (State::Failed, Some(ErrorCode::GitLocked)));
}

#[test]
fn a_panic_is_isolated() {
    let (m, bus) = manager(1);
    let sub = bus.subscribe(names(&[JOB_FINISHED]), 0);
    m.submit(Spec::new("test.panic", "", PRIORITY_NORMAL, |_| panic!("boom")))
        .unwrap();
    let end = finished(&sub);
    assert_eq!((end.state, end.code), (State::Failed, Some(ErrorCode::Internal)));
    // The manager still works.
    m.submit(Spec::new("test.after", "", PRIORITY_NORMAL, |_| Ok(())))
        .unwrap();
    assert_eq!(finished(&sub).state, State::Succeeded);
}

#[test]
fn duplicates_are_refused_and_priorities_order_the_queue() {
    let (m, bus) = manager(1);
    let sub = bus.subscribe(names(&[JOB_FINISHED]), 0);
    let (release, wait) = mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    m.submit(Spec::new("test.block", "x", PRIORITY_NORMAL, move |_| {
        let _ = wait.lock().unwrap().recv();
        Ok(())
    }))
    .unwrap();
    let err = m
        .submit(Spec::new("test.block", "x", PRIORITY_NORMAL, |_| Ok(())))
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::JobAlreadyRunning);
    let order = Arc::new(Mutex::new(Vec::new()));
    for (name, priority) in [
        ("low", PRIORITY_LOW),
        ("high", PRIORITY_HIGH),
        ("normal", PRIORITY_NORMAL),
    ] {
        let order = order.clone();
        m.submit(Spec::new("test.order", name, priority, move |_| {
            order.lock().unwrap().push(name);
            Ok(())
        }))
        .unwrap();
    }
    assert_eq!(m.list().len(), 4);
    release.send(()).unwrap();
    for _ in 0..4 {
        finished(&sub);
    }
    assert_eq!(*order.lock().unwrap(), ["high", "normal", "low"]);
}

#[test]
fn pause_resume_and_cancel() {
    let (m, bus) = manager(1);
    let sub = bus.subscribe(names(&[JOB_FINISHED]), 0);
    let steps = Arc::new(AtomicUsize::new(0));
    let counted = steps.clone();
    let id = m
        .submit(Spec::new("test.loop", "", PRIORITY_NORMAL, move |job| {
            loop {
                job.checkpoint()?;
                counted.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(5));
            }
        }))
        .unwrap();
    std::thread::sleep(Duration::from_millis(50));
    m.pause(&id).unwrap();
    assert_eq!(m.pause(&id).unwrap_err().code(), ErrorCode::Conflict);
    std::thread::sleep(Duration::from_millis(30));
    let paused_at = steps.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        steps.load(Ordering::Relaxed) <= paused_at + 1,
        "a paused job keeps running"
    );
    m.resume(&id).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert!(
        steps.load(Ordering::Relaxed) > paused_at + 1,
        "the job did not resume"
    );
    m.cancel(&id).unwrap();
    let end = finished(&sub);
    assert_eq!(
        (end.state, end.code),
        (State::Cancelled, Some(ErrorCode::Cancelled))
    );
    assert_eq!(m.cancel(&id).unwrap_err().code(), ErrorCode::NotFound);
}

#[test]
fn shutdown_cancels_and_waits() {
    let (m, _) = manager(1);
    m.submit(Spec::new("test.loop", "", PRIORITY_NORMAL, |job| {
        loop {
            job.checkpoint()?;
            std::thread::sleep(Duration::from_millis(5));
        }
    }))
    .unwrap();
    m.submit(Spec::new("test.queued", "", PRIORITY_NORMAL, |_| Ok(())))
        .unwrap();
    std::thread::sleep(Duration::from_millis(30));
    m.shutdown(Duration::from_secs(5)).unwrap();
    assert_eq!(m.list(), Vec::new());
    assert_eq!(
        m.submit(Spec::new("test.late", "", 0, |_| Ok(())))
            .unwrap_err()
            .code(),
        ErrorCode::Cancelled
    );

    // A job that ignores cancellation makes the shutdown time out.
    let (m, _) = manager(1);
    m.submit(Spec::new("test.stubborn", "", 0, |_| {
        std::thread::sleep(Duration::from_millis(500));
        Ok(())
    }))
    .unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(
        m.shutdown(Duration::from_millis(50)).unwrap_err().code(),
        ErrorCode::Timeout
    );
}

#[test]
fn the_scheduler_runs_due_and_ready_tasks_once_at_a_time() {
    let clock = Arc::new(FakeClock::new(SystemTime::UNIX_EPOCH));
    let scheduler = Scheduler::new(clock.clone());
    let runs = Arc::new(AtomicUsize::new(0));
    let ready = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (counted, is_ready) = (runs.clone(), ready.clone());
    scheduler.add(
        Task::new(
            "verify",
            || Duration::from_secs(60),
            move |_| {
                counted.fetch_add(1, Ordering::Relaxed);
                Ok(())
            },
        )
        .first_delay(Duration::from_secs(10))
        .ready(move || is_ready.load(Ordering::Relaxed)),
    );
    scheduler.add(Task::new(
        "off",
        || Duration::ZERO,
        |_| panic!("an interval of 0 turns the task off"),
    ));
    // Long tick: the test drives the checks.
    scheduler.start(Duration::from_secs(3600));
    let wait = || std::thread::sleep(Duration::from_millis(50));
    clock.advance(Duration::from_secs(10));
    scheduler.check();
    wait();
    assert_eq!(runs.load(Ordering::Relaxed), 0, "not ready: the task waits");
    ready.store(true, Ordering::Relaxed);
    scheduler.check();
    wait();
    assert_eq!(runs.load(Ordering::Relaxed), 1);
    scheduler.check();
    wait();
    assert_eq!(runs.load(Ordering::Relaxed), 1, "not due yet");
    clock.advance(Duration::from_secs(60));
    scheduler.check();
    wait();
    assert_eq!(runs.load(Ordering::Relaxed), 2);
    scheduler.stop();
}
