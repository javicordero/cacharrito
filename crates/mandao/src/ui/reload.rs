//! Hot reload bridge: owns the configuration watcher on its own thread and wakes Rune.
//!
//! `mandao-config`'s [`HotReload`] polls the filesystem and debounces changes. Running its
//! `wait` on a dedicated thread keeps the UI idle when nothing changes: the thread sends the
//! settled event to `poll` and calls Rune's `Waker`, instead of the UI waking every tick to
//! ask whether a reload is ready.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;
use std::time::Duration;

use mandao_config::ConfigPaths;
use mandao_config::watch::{HotReload, ReloadEvent, WatchSettings};
use rune::Waker;

/// How long the watcher thread blocks between stop checks.
const WAIT_SLICE: Duration = Duration::from_millis(100);

/// A running configuration watcher; dropping it stops and joins the thread.
pub struct ReloadWatch {
    events: Receiver<ReloadEvent>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ReloadWatch {
    /// Start watching `paths`, waking the UI whenever a reload settles.
    pub fn start(paths: ConfigPaths, waker: Waker, settings: WatchSettings) -> Option<Self> {
        let (sender, events) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name(String::from("mandao-config-reload"))
            .spawn(move || {
                let mut reload = HotReload::start(paths, None, settings);
                // The initial snapshot is taken: edits from now on are reported.
                if ready.send(()).is_err() {
                    return;
                }
                while !thread_stop.load(Ordering::Relaxed) {
                    if let Some(event) = reload.wait(WAIT_SLICE) {
                        if sender.send(event).is_err() {
                            return;
                        }
                        waker();
                    }
                }
            })
            .ok()?;
        // Wait for the initial snapshot so a write right after start is never missed.
        started.recv().ok()?;
        Some(Self {
            events,
            stop,
            thread: Some(thread),
        })
    }

    /// One settled reload, if any.
    pub fn try_recv(&self) -> Option<ReloadEvent> {
        self.events.try_recv().ok()
    }
}

impl Drop for ReloadWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after the epoch")
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("mandao-{tag}-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn paths(dir: &Path) -> ConfigPaths {
        ConfigPaths {
            config_dir: dir.to_path_buf(),
            config_file: dir.join("config.toml"),
            themes_dir: dir.join("themes"),
            system_config_dirs: Vec::new(),
            data_theme_dirs: Vec::new(),
            state_dir: dir.join("state"),
            cache_dir: dir.join("cache"),
        }
    }

    #[test]
    fn watcher_thread_delivers_events_and_wakes_the_ui() {
        let dir = temp_dir("reload");
        let file = dir.join("config.toml");
        std::fs::write(&file, "[general]\nscrollback = 1000\n").expect("initial config");

        let woken = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&woken);
        let waker: Waker = Arc::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        let watch = ReloadWatch::start(
            paths(&dir),
            waker,
            WatchSettings {
                poll_interval: Duration::from_millis(20),
                debounce: Duration::from_millis(60),
            },
        )
        .expect("watcher thread");

        std::fs::write(&file, "[general]\nscrollback = 2000\n").expect("edited config");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut applied = false;
        while std::time::Instant::now() < deadline {
            if let Some(ReloadEvent::Applied(loaded)) = watch.try_recv() {
                applied = loaded.config.general.scrollback_lines == 2000;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(applied, "reload event was not delivered");
        assert!(
            woken.load(Ordering::Relaxed) > 0,
            "the watcher must wake the UI"
        );

        drop(watch);
        let _ = std::fs::remove_dir_all(dir);
    }
}
