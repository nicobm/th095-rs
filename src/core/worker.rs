//! Pure-Rust replacement for the Win32 `ReplayScanWorker` thread lifecycle.
//!
//! The reference worker stores a Win32 thread handle, a callback function and
//! two handshake signals (`exitSignal`/`active`). `Start` stops any previous
//! worker, publishes active=1/exit=0 and launches the callback. `RequestExit`
//! only raises `exitSignal`; `Stop` raises both signals, polls until the worker
//! exits and joins/clears the handle. The safe Rust implementation preserves
//! that handshake and lifecycle with a standard thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct WorkerSignals {
    exit_signal: Arc<AtomicI32>,
    active: Arc<AtomicI32>,
}

impl WorkerSignals {
    fn new() -> Self {
        Self {
            exit_signal: Arc::new(AtomicI32::new(0)),
            active: Arc::new(AtomicI32::new(0)),
        }
    }

    pub fn exit_requested(&self) -> bool {
        self.exit_signal.load(Ordering::SeqCst) != 0
    }

    pub fn exit_signal(&self) -> i32 {
        self.exit_signal.load(Ordering::SeqCst)
    }

    pub fn active(&self) -> i32 {
        self.active.load(Ordering::SeqCst)
    }

    pub fn set_active(&self, active: bool) {
        self.active.store(i32::from(active), Ordering::SeqCst);
    }

    /// Publish completion before returning from a worker callback.
    pub fn publish_completion(&self) {
        self.active.store(0, Ordering::SeqCst);
        self.exit_signal.store(1, Ordering::SeqCst);
    }
}

pub struct ReplayScanWorker {
    handle: Option<JoinHandle<()>>,
    signals: WorkerSignals,
    thread_proc_active: bool,
}

impl Default for ReplayScanWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayScanWorker {
    pub fn new() -> Self {
        Self {
            handle: None,
            signals: WorkerSignals::new(),
            thread_proc_active: false,
        }
    }

    pub fn exit_signal(&self) -> i32 {
        self.signals.exit_signal()
    }

    pub fn active(&self) -> i32 {
        self.signals.active()
    }

    pub fn has_handle(&self) -> bool {
        self.handle.is_some()
    }

    pub fn has_thread_proc(&self) -> bool {
        self.thread_proc_active
    }

    /// Publish the exit handshake; active state and thread handle are unchanged.
    pub fn request_exit(&self) {
        self.signals.exit_signal.store(1, Ordering::SeqCst);
    }

    /// Stop and join a running worker. With no handle this is a complete no-op,
    /// including leaving both handshake signals untouched.
    pub fn stop(&mut self) {
        let Some(handle) = self.handle.take() else {
            return;
        };
        self.signals.exit_signal.store(1, Ordering::SeqCst);
        self.signals.active.store(0, Ordering::SeqCst);
        while !handle.is_finished() {
            self.signals.exit_signal.store(1, Ordering::SeqCst);
            self.signals.active.store(0, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(1));
        }
        let _ = handle.join();
        self.thread_proc_active = false;
    }

    /// Stop any previous worker, publish exit=0/active=1 and launch `callback`.
    pub fn start<F>(&mut self, callback: F)
    where
        F: FnOnce(WorkerSignals) + Send + 'static,
    {
        self.stop();
        self.thread_proc_active = true;
        self.signals.exit_signal.store(0, Ordering::SeqCst);
        self.signals.active.store(1, Ordering::SeqCst);
        let signals = self.signals.clone();
        match thread::Builder::new()
            .name("th095-replay-scan".to_owned())
            .spawn(move || callback(signals))
        {
            Ok(handle) => self.handle = Some(handle),
            Err(_) => self.handle = None,
        }
    }
}

impl Drop for ReplayScanWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;
    use std::time::Instant;

    #[test]
    fn constructor_and_request_exit_match_handshake_fields() {
        let worker = ReplayScanWorker::new();
        assert!(!worker.has_handle());
        assert!(!worker.has_thread_proc());
        assert_eq!(worker.active(), 0);
        assert_eq!(worker.exit_signal(), 0);
        worker.request_exit();
        assert_eq!(worker.exit_signal(), 1);
        assert_eq!(worker.active(), 0);
        let mut worker = worker;
        worker.stop();
        assert!(!worker.has_handle());
        assert_eq!(worker.exit_signal(), 1);
        assert_eq!(worker.active(), 0);
    }

    #[test]
    fn start_runs_callback_until_exit_and_stop_joins() {
        let mut worker = ReplayScanWorker::new();
        let started = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let started_flag = Arc::clone(&started);
        let finished_flag = Arc::clone(&finished);
        worker.start(move |signals| {
            assert_eq!(signals.exit_signal(), 0);
            assert_eq!(signals.active(), 1);
            started_flag.store(true, Ordering::SeqCst);
            while !signals.exit_requested() {
                thread::sleep(Duration::from_millis(1));
            }
            finished_flag.store(true, Ordering::SeqCst);
            signals.publish_completion();
        });
        assert!(worker.has_handle());
        assert!(worker.has_thread_proc());
        let deadline = Instant::now() + Duration::from_secs(2);
        while !started.load(Ordering::SeqCst) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(started.load(Ordering::SeqCst));
        worker.request_exit();
        worker.stop();
        assert!(finished.load(Ordering::SeqCst));
        assert!(!worker.has_handle());
        assert!(!worker.has_thread_proc());
        assert_eq!(worker.exit_signal(), 1);
        assert_eq!(worker.active(), 0);
    }

    #[test]
    fn start_replaces_previous_worker_and_drop_stops_it() {
        let mut worker = ReplayScanWorker::new();
        let (tx, rx) = mpsc::channel();
        let first_tx = tx.clone();
        worker.start(move |signals| {
            let _ = first_tx.send(signals.active());
            while !signals.exit_requested() {
                thread::sleep(Duration::from_millis(1));
            }
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).ok(), Some(1));
        worker.start(move |signals| {
            let _ = tx.send(signals.active());
            while !signals.exit_requested() {
                thread::sleep(Duration::from_millis(1));
            }
            signals.publish_completion();
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).ok(), Some(1));
        drop(worker);
    }
}
