//! Bridges `cacharrito-core`'s coalescing `Wake` flag to Rune's event loop.
//!
//! The PTY reader threads only hold a `WakeHandle`, which sets the flag and signals
//! `Wake`'s condition variable but cannot block. This thread blocks in `Wake::wait`
//! until a wake arrives and then calls Rune's `Waker`, so terminal output reaches
//! `poll` immediately and the bridge costs nothing while the session is idle.
//! `Drop` sets a stop flag, wakes the condition variable and joins the thread instead
//! of leaving an orphan.
//!
//! The UI also schedules `poll` with `Tx::wake_after` for engine timers and cursor blink,
//! since those are not PTY wakes.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use cacharrito_core::session::Wake;
use rune::Waker;

/// Handle to the bridge thread; dropping it stops and joins the thread.
pub struct WakeBridge {
    wake: Wake,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl WakeBridge {
    /// Start the bridge. It exits when dropped or when the app's waker is gone.
    pub fn spawn(wake: Wake, waker: Waker) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread_wake = wake.clone();
        let thread = std::thread::Builder::new()
            .name(String::from("cacharrito-wake-bridge"))
            .spawn(move || {
                let mut seen = thread_wake.stamp();
                loop {
                    if thread_stop.load(Ordering::Acquire) {
                        return;
                    }
                    // Rune coalesces wakes, so one call per pending flag is enough;
                    // checking before the wait also covers a wake that arrived between
                    // the poll consuming the flag and this loop.
                    if thread_wake.is_woken() {
                        waker();
                    }
                    seen = thread_wake.wait(seen);
                }
            })
            .ok()?;
        Some(Self {
            wake,
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for WakeBridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // The bridge may be blocked in `Wake::wait` with no timeout: a wake releases it
        // and the loop notices the stop flag before doing anything else.
        self.wake.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn drop_stops_and_joins_the_bridge() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let waker: Waker = Arc::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        let wake = Wake::new();
        wake.wake();
        let bridge = WakeBridge::spawn(wake, waker).expect("bridge thread");
        while calls.load(Ordering::Relaxed) == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        let started = std::time::Instant::now();
        drop(bridge);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_wake_reaches_the_bridge_without_polling() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let waker: Waker = Arc::new(move || {
            let _ = sender.send(());
        });
        let wake = Wake::new();
        let bridge = WakeBridge::spawn(wake.clone(), waker).expect("bridge thread");
        wake.wake();
        receiver
            .recv_timeout(Duration::from_secs(1))
            .expect("the bridge forwards a wake");
        drop(bridge);
    }
}
