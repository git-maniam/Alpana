//! Debounced, generation-numbered background jobs (spec §4.4, §9.5, §10.1).
//!
//! Two small pieces, both free of UI types so they can be tested headless:
//!
//! * [`Debounce`] is a pure state machine. The caller injects the clock
//!   (`Instant`), so tests need no sleeping.
//! * [`Worker`] runs one background thread with a latest-wins queue. Every job
//!   carries a [`Generation`]; a result older than the newest submitted
//!   generation is discarded and never delivered.

use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A monotonically increasing job number. A result is current only if its
/// generation equals the newest one submitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Generation(pub u64);

impl Generation {
    /// The generation before any edit.
    pub const ZERO: Generation = Generation(0);

    /// The generation after this one (saturating).
    #[must_use]
    pub fn next(self) -> Generation {
        Generation(self.0.saturating_add(1))
    }
}

/// Default debounce delay (spec §9.5).
pub const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(150);

/// Longest configurable debounce delay (spec §9.5: 0–1000 ms).
pub const MAX_DEBOUNCE: Duration = Duration::from_millis(1000);

/// Pure debounce state machine. It never reads the clock; the caller passes
/// `now`, which keeps tests deterministic.
///
/// Typical use: call [`Debounce::on_edit`] on every text change, call
/// [`Debounce::poll`] once per frame, and schedule a repaint at
/// [`Debounce::deadline`].
#[derive(Debug, Clone)]
pub struct Debounce {
    delay: Duration,
    deadline: Option<Instant>,
    generation: Generation,
}

impl Default for Debounce {
    fn default() -> Self {
        Self::new(DEFAULT_DEBOUNCE)
    }
}

impl Debounce {
    /// A debouncer with the given delay (clamped to [`MAX_DEBOUNCE`]).
    #[must_use]
    pub fn new(delay: Duration) -> Self {
        Debounce {
            delay: delay.min(MAX_DEBOUNCE),
            deadline: None,
            generation: Generation::ZERO,
        }
    }

    /// The configured delay.
    #[must_use]
    pub fn delay(&self) -> Duration {
        self.delay
    }

    /// Change the delay (clamped to [`MAX_DEBOUNCE`]). A pending deadline is kept.
    pub fn set_delay(&mut self, delay: Duration) {
        self.delay = delay.min(MAX_DEBOUNCE);
    }

    /// Record a text change at `now` and return the new generation. With
    /// `immediate` (paste, open) the job is due at `now`; otherwise it is due
    /// `delay` after `now`, restarting any earlier timer.
    pub fn on_edit(&mut self, now: Instant, immediate: bool) -> Generation {
        self.generation = self.generation.next();
        let wait = if immediate {
            Duration::ZERO
        } else {
            self.delay
        };
        self.deadline = Some(now.checked_add(wait).unwrap_or(now));
        self.generation
    }

    /// Returns `Some(generation)` exactly once when the pending edit is due
    /// (`now >= deadline`), then clears the timer.
    pub fn poll(&mut self, now: Instant) -> Option<Generation> {
        match self.deadline {
            Some(d) if now >= d => {
                self.deadline = None;
                Some(self.generation)
            }
            _ => None,
        }
    }

    /// When the pending edit becomes due, for scheduling a repaint. `None` if idle.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// The generation of the most recent edit.
    #[must_use]
    pub fn generation(&self) -> Generation {
        self.generation
    }

    /// Drop the pending timer without firing (the generation is kept).
    pub fn cancel(&mut self) {
        self.deadline = None;
    }
}

/// What a worker job produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerResult<O> {
    /// The job function returned normally.
    Done(O),
    /// The job function panicked; the payload message is kept. The worker survives.
    Panicked(String),
}

type ReadyFn = Box<dyn Fn() + Send + Sync>;

struct State<I, O> {
    pending: Option<(Generation, I)>,
    result: Option<(Generation, WorkerResult<O>)>,
    latest: Generation,
    busy: bool,
    shutdown: bool,
}

struct Shared<I, O> {
    state: Mutex<State<I, O>>,
    cv: Condvar,
    stale: AtomicU64,
    superseded: AtomicU64,
    on_ready: Option<ReadyFn>,
}

impl<I, O> Shared<I, O> {
    fn lock(&self) -> MutexGuard<'_, State<I, O>> {
        // A poisoned lock only means another thread panicked; the state is plain data.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// One background thread running `f` with a latest-wins queue.
///
/// * [`Worker::submit`] queues a job. If one is running, the newest pending
///   input replaces any older pending one.
/// * [`Worker::poll`] returns only the result for the newest submitted
///   generation. Older results are dropped and counted in
///   [`Worker::stale_dropped`].
/// * Dropping the worker stops and joins the thread.
pub struct Worker<I: Send + 'static, O: Send + 'static> {
    shared: Arc<Shared<I, O>>,
    handle: Option<JoinHandle<()>>,
}

impl<I: Send + 'static, O: Send + 'static> Worker<I, O> {
    /// Spawn the worker thread running `f`.
    ///
    /// # Errors
    /// Returns the OS error if the thread cannot be spawned.
    pub fn new<F>(f: F) -> std::io::Result<Self>
    where
        F: Fn(I) -> O + Send + 'static,
    {
        Self::spawn(f, None)
    }

    /// Like [`Worker::new`], and call `on_ready` (from the worker thread)
    /// whenever a current result is available. The UI passes
    /// `ctx.request_repaint`.
    ///
    /// # Errors
    /// Returns the OS error if the thread cannot be spawned.
    pub fn with_on_ready<F>(f: F, on_ready: Box<dyn Fn() + Send + Sync>) -> std::io::Result<Self>
    where
        F: Fn(I) -> O + Send + 'static,
    {
        Self::spawn(f, Some(on_ready))
    }

    fn spawn<F>(f: F, on_ready: Option<ReadyFn>) -> std::io::Result<Self>
    where
        F: Fn(I) -> O + Send + 'static,
    {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                pending: None,
                result: None,
                latest: Generation::ZERO,
                busy: false,
                shutdown: false,
            }),
            cv: Condvar::new(),
            stale: AtomicU64::new(0),
            superseded: AtomicU64::new(0),
            on_ready,
        });
        let for_thread = Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("alp-sync-worker".into())
            .spawn(move || run_worker(&for_thread, &f))?;
        Ok(Worker {
            shared,
            handle: Some(handle),
        })
    }

    /// Queue `input` as generation `generation`. Returns `false` (and drops the
    /// input) if a newer generation was already submitted.
    pub fn submit(&self, generation: Generation, input: I) -> bool {
        let mut dropped_result = None;
        let mut replaced = None;
        let accepted;
        {
            let mut st = self.shared.lock();
            if generation < st.latest {
                self.shared.superseded.fetch_add(1, Ordering::Relaxed);
                accepted = false;
            } else {
                st.latest = generation;
                replaced = st.pending.replace((generation, input));
                if replaced.is_some() {
                    self.shared.superseded.fetch_add(1, Ordering::Relaxed);
                }
                if st.result.as_ref().is_some_and(|(g, _)| *g < generation) {
                    dropped_result = st.result.take();
                    self.shared.stale.fetch_add(1, Ordering::Relaxed);
                }
                accepted = true;
            }
        }
        if accepted {
            self.shared.cv.notify_all();
        }
        // Drop old payloads outside the lock.
        drop(replaced);
        drop(dropped_result);
        accepted
    }

    /// Take the result for the newest submitted generation, if ready.
    /// A result for an older generation is dropped and counted as stale.
    pub fn poll(&self) -> Option<(Generation, WorkerResult<O>)> {
        let taken;
        let current;
        {
            let mut st = self.shared.lock();
            taken = st.result.take();
            current = st.latest;
        }
        match taken {
            Some((g, r)) if g == current => Some((g, r)),
            Some(_) => {
                self.shared.stale.fetch_add(1, Ordering::Relaxed);
                None
            }
            None => None,
        }
    }

    /// The newest generation submitted so far.
    #[must_use]
    pub fn latest(&self) -> Generation {
        self.shared.lock().latest
    }

    /// Number of finished results discarded because a newer generation existed.
    #[must_use]
    pub fn stale_dropped(&self) -> u64 {
        self.shared.stale.load(Ordering::Relaxed)
    }

    /// Number of inputs that never ran because a newer one replaced them.
    #[must_use]
    pub fn superseded(&self) -> u64 {
        self.shared.superseded.load(Ordering::Relaxed)
    }

    /// Block until nothing is queued or running, or `timeout` elapses.
    /// Returns `true` if the worker is idle. Meant for tests and shutdown paths,
    /// not for the UI thread.
    #[must_use]
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let deadline = Instant::now().checked_add(timeout);
        let mut st = self.shared.lock();
        loop {
            if st.pending.is_none() && !st.busy {
                return true;
            }
            let remaining = match deadline {
                Some(d) => d.saturating_duration_since(Instant::now()),
                None => timeout,
            };
            if remaining.is_zero() {
                return false;
            }
            st = self
                .shared
                .cv
                .wait_timeout(st, remaining)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

impl<I: Send + 'static, O: Send + 'static> Drop for Worker<I, O> {
    fn drop(&mut self) {
        {
            let mut st = self.shared.lock();
            st.shutdown = true;
        }
        self.shared.cv.notify_all();
        if let Some(h) = self.handle.take() {
            // A job in flight finishes first; a panic is already caught inside.
            let _ = h.join();
        }
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "worker job panicked".to_owned()
    }
}

fn run_worker<I, O, F: Fn(I) -> O>(shared: &Shared<I, O>, f: &F) {
    loop {
        let (generation, input) = {
            let mut st = shared.lock();
            loop {
                if st.shutdown {
                    return;
                }
                if let Some(job) = st.pending.take() {
                    st.busy = true;
                    break job;
                }
                st = shared.cv.wait(st).unwrap_or_else(|e| e.into_inner());
            }
        };
        let outcome = match catch_unwind(AssertUnwindSafe(|| f(input))) {
            Ok(o) => WorkerResult::Done(o),
            Err(p) => WorkerResult::Panicked(panic_message(p.as_ref())),
        };
        let (ready, discarded) = {
            let mut st = shared.lock();
            st.busy = false;
            if generation < st.latest {
                shared.stale.fetch_add(1, Ordering::Relaxed);
                (false, Some(outcome))
            } else {
                st.result = Some((generation, outcome));
                (true, None)
            }
        };
        drop(discarded);
        shared.cv.notify_all();
        if ready {
            if let Some(cb) = &shared.on_ready {
                cb();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;

    const WAIT: Duration = Duration::from_secs(10);

    #[test]
    fn debounce_fires_once_after_delay() {
        let t0 = Instant::now();
        let mut d = Debounce::default();
        assert_eq!(d.delay(), Duration::from_millis(150));
        assert_eq!(d.deadline(), None);
        let g = d.on_edit(t0, false);
        assert_eq!(d.deadline(), Some(t0 + Duration::from_millis(150)));
        assert_eq!(d.poll(t0 + Duration::from_millis(149)), None);
        assert_eq!(d.poll(t0 + Duration::from_millis(150)), Some(g));
        assert_eq!(d.poll(t0 + Duration::from_millis(500)), None);
        assert_eq!(d.deadline(), None);
    }

    #[test]
    fn debounce_restarts_on_each_edit() {
        let t0 = Instant::now();
        let mut d = Debounce::default();
        let g1 = d.on_edit(t0, false);
        let g2 = d.on_edit(t0 + Duration::from_millis(100), false);
        assert!(g2 > g1);
        assert_eq!(d.poll(t0 + Duration::from_millis(200)), None);
        assert_eq!(d.poll(t0 + Duration::from_millis(250)), Some(g2));
    }

    #[test]
    fn debounce_immediate_and_clamp_and_cancel() {
        let t0 = Instant::now();
        let mut d = Debounce::new(Duration::from_secs(60));
        assert_eq!(d.delay(), MAX_DEBOUNCE);
        d.set_delay(Duration::ZERO);
        let g = d.on_edit(t0, true);
        assert_eq!(d.poll(t0), Some(g));
        d.set_delay(Duration::from_millis(300));
        d.on_edit(t0, false);
        d.cancel();
        assert_eq!(d.poll(t0 + Duration::from_secs(5)), None);
        assert_eq!(d.generation(), Generation(2));
        // immediate overrides a pending long timer
        d.on_edit(t0, false);
        let g = d.on_edit(t0 + Duration::from_millis(1), true);
        assert_eq!(d.poll(t0 + Duration::from_millis(1)), Some(g));
    }

    #[test]
    fn worker_delivers_result_and_calls_on_ready() {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let w = Worker::with_on_ready(
            |x: u32| x * 2,
            Box::new(move || {
                let _ = tx.lock().map(|t| t.send(()));
            }),
        )
        .unwrap();
        assert!(w.submit(Generation(1), 21));
        rx.recv_timeout(WAIT).unwrap();
        match w.poll() {
            Some((Generation(1), WorkerResult::Done(42))) => {}
            other => panic!("unexpected {other:?}"),
        }
        assert!(w.poll().is_none());
    }

    #[test]
    fn latest_wins_and_stale_result_is_dropped() {
        let (started_tx, started_rx) = mpsc::channel::<u32>();
        let (gate_tx, gate_rx) = mpsc::channel::<()>();
        let started_tx = Mutex::new(started_tx);
        let gate_rx = Mutex::new(gate_rx);
        let w = Worker::new(move |x: u32| {
            let _ = started_tx.lock().map(|t| t.send(x));
            if x == 1 {
                let _ = gate_rx.lock().map(|g| g.recv_timeout(WAIT));
            }
            x
        })
        .unwrap();
        w.submit(Generation(1), 1);
        assert_eq!(started_rx.recv_timeout(WAIT).unwrap(), 1);
        w.submit(Generation(2), 2);
        w.submit(Generation(3), 3);
        w.submit(Generation(4), 4);
        gate_tx.send(()).unwrap();
        assert!(w.wait_idle(WAIT));
        assert_eq!(
            started_rx.recv_timeout(WAIT).unwrap(),
            4,
            "2 and 3 never ran"
        );
        assert!(started_rx.try_recv().is_err());
        match w.poll() {
            Some((Generation(4), WorkerResult::Done(4))) => {}
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(w.stale_dropped(), 1, "job 1 finished after 4 was submitted");
        assert_eq!(w.superseded(), 2);
        assert_eq!(w.latest(), Generation(4));
    }

    #[test]
    fn older_generation_submit_is_rejected() {
        let w = Worker::new(|x: u8| x).unwrap();
        assert!(w.submit(Generation(5), 1));
        assert!(!w.submit(Generation(3), 2));
        assert!(w.wait_idle(WAIT));
        assert_eq!(w.poll().map(|(g, _)| g), Some(Generation(5)));
    }

    #[test]
    fn panic_is_reported_and_worker_survives() {
        let w = Worker::new(|x: u32| {
            assert!(x != 0, "boom");
            x
        })
        .unwrap();
        w.submit(Generation(1), 0);
        assert!(w.wait_idle(WAIT));
        match w.poll() {
            Some((Generation(1), WorkerResult::Panicked(m))) => assert!(m.contains("boom"), "{m}"),
            other => panic!("unexpected {other:?}"),
        }
        w.submit(Generation(2), 7);
        assert!(w.wait_idle(WAIT));
        assert_eq!(w.poll(), Some((Generation(2), WorkerResult::Done(7))));
    }

    #[test]
    fn drop_joins_thread_and_releases_closure() {
        let marker = Arc::new(());
        let held = Arc::clone(&marker);
        let w = Worker::new(move |x: u8| {
            let _keep = &held;
            x
        })
        .unwrap();
        w.submit(Generation(1), 1);
        assert_eq!(Arc::strong_count(&marker), 2);
        drop(w);
        assert_eq!(
            Arc::strong_count(&marker),
            1,
            "thread joined, closure dropped"
        );
    }

    #[test]
    fn drop_with_job_in_flight_does_not_hang() {
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let started_tx = Mutex::new(started_tx);
        let w = Worker::new(move |x: u8| {
            let _ = started_tx.lock().map(|t| t.send(()));
            std::thread::sleep(Duration::from_millis(20));
            x
        })
        .unwrap();
        w.submit(Generation(1), 1);
        started_rx.recv_timeout(WAIT).unwrap();
        w.submit(Generation(2), 2);
        drop(w);
    }

    #[test]
    fn stress_1000_submits_only_final_generation_delivered() {
        let ready = Arc::new(AtomicUsize::new(0));
        let ready2 = Arc::clone(&ready);
        let w = Worker::with_on_ready(
            |x: u64| x.wrapping_mul(3),
            Box::new(move || {
                ready2.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();
        let mut last_seen = Generation::ZERO;
        let mut delivered = Vec::new();
        for i in 1..=1000u64 {
            assert!(w.submit(Generation(i), i));
            while let Some((g, r)) = w.poll() {
                assert!(g > last_seen, "older result after newer");
                last_seen = g;
                assert_eq!(r, WorkerResult::Done(g.0 * 3));
                delivered.push(g);
            }
        }
        assert!(w.wait_idle(WAIT));
        while let Some((g, r)) = w.poll() {
            assert!(g > last_seen);
            last_seen = g;
            assert_eq!(r, WorkerResult::Done(g.0 * 3));
            delivered.push(g);
        }
        assert_eq!(delivered.last(), Some(&Generation(1000)));
        assert_eq!(last_seen, Generation(1000));
        assert!(ready.load(Ordering::SeqCst) >= 1);
        // Every submit either ran, was superseded, or was a discarded result.
        assert!(w.superseded() + w.stale_dropped() + delivered.len() as u64 >= 1000);
    }
}
