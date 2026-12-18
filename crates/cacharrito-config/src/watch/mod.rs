//! Hot reload: a directory watcher with debounce, off-thread parsing and last-known-good.
//!
//! `notify` is not a dependency of this workspace, so the watcher polls behind the [`Watcher`]
//! trait. Polling is cheap: metadata (`mtime` + size) is compared first and a file is only read
//! and hashed when it changed, so the content hash still ignores Cacharrito's own identical writes.
//! The poll interval backs off while nothing changes (see `backoff_ceiling`) and the wait
//! blocks on a stop channel instead of slicing the sleep, so an idle terminal wakes the watcher
//! thread about once per second instead of fifty times. Swapping in an
//! inotify/ReadDirectoryChanges backend later only touches this module.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use crate::diagnostics::Diagnostics;
use crate::{ConfigLoader, ConfigPaths, Loaded, PartialConfig};

/// One file that changed since the previous poll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: PathBuf,
}

/// A source of filesystem change notifications.
pub trait Watcher: Send {
    /// Files changed since the previous call (empty when nothing changed).
    fn poll(&mut self) -> Vec<ChangedFile>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
    hash: u64,
}

/// Polls every file the configuration can load from: `config.toml`, the system config files,
/// included files and every `*.toml` in the config directory and theme search directories.
pub struct PollingWatcher {
    paths: ConfigPaths,
    /// Files outside the scanned directories (includes anywhere on disk).
    extra_files: BTreeSet<PathBuf>,
    snapshot: BTreeMap<PathBuf, FileStamp>,
}

impl PollingWatcher {
    pub fn new(paths: ConfigPaths) -> Self {
        let mut watcher = Self {
            paths,
            extra_files: BTreeSet::new(),
            snapshot: BTreeMap::new(),
        };
        watcher.snapshot = watcher.scan();
        watcher
    }

    /// Keep watching files the loader actually read (includes and system config files).
    ///
    /// New paths are snapshotted immediately so loading them does not look like a change.
    /// Nothing is removed here: see `prune_files` for the files a later load no longer
    /// reads, and a broken include stays watched until it is fixed.
    pub fn watch_files(&mut self, files: impl IntoIterator<Item = PathBuf>) {
        for file in files {
            if self.extra_files.insert(file.clone()) {
                let mut stamps = BTreeMap::new();
                collect(&file, &self.snapshot, &mut stamps);
                self.snapshot.extend(stamps);
            }
        }
    }

    /// Forget extra files the configuration no longer reads, if they still exist on disk.
    ///
    /// Missing files stay watched: an include that was valid once may come back, and
    /// recreating it must still trigger a reload. The snapshot entry goes with the path so
    /// a pruned file is not reported as a change on the next poll.
    fn prune_files(&mut self, keep: &[PathBuf]) {
        let stale: Vec<PathBuf> = self
            .extra_files
            .iter()
            .filter(|path| !keep.contains(path) && path.exists())
            .cloned()
            .collect();
        for path in stale {
            self.extra_files.remove(&path);
            self.snapshot.remove(&path);
        }
    }

    /// Directories whose `*.toml` entries are watched: the config dir (new includes) plus every
    /// theme search directory (new, changed or removed themes).
    fn watch_dirs(&self) -> BTreeSet<PathBuf> {
        let mut dirs = BTreeSet::new();
        dirs.insert(self.paths.config_dir.clone());
        dirs.extend(self.paths.theme_search_dirs());
        dirs
    }

    fn scan(&self) -> BTreeMap<PathBuf, FileStamp> {
        let mut files = BTreeMap::new();
        collect(&self.paths.config_file, &self.snapshot, &mut files);
        for dir in &self.paths.system_config_dirs {
            collect(&dir.join("config.toml"), &self.snapshot, &mut files);
        }
        for file in &self.extra_files {
            collect(file, &self.snapshot, &mut files);
        }
        let state_file = crate::state::state_path(&self.paths);
        for dir in self.watch_dirs() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                // Session state is not configuration, even if XDG_STATE_HOME happens to
                // resolve to the same directory as XDG_CONFIG_HOME.
                if state_file.as_ref() == Some(&path) {
                    continue;
                }
                if path
                    .extension()
                    .is_some_and(|extension| extension == "toml")
                {
                    collect(&path, &self.snapshot, &mut files);
                }
            }
        }
        files
    }
}

impl Watcher for PollingWatcher {
    fn poll(&mut self) -> Vec<ChangedFile> {
        let next = self.scan();
        let mut changed = Vec::new();
        for (path, stamp) in &next {
            if self
                .snapshot
                .get(path)
                .is_some_and(|old| old.hash == stamp.hash)
            {
                continue;
            }
            changed.push(ChangedFile { path: path.clone() });
        }
        for path in self.snapshot.keys() {
            if !next.contains_key(path) {
                changed.push(ChangedFile { path: path.clone() });
            }
        }
        self.snapshot = next;
        changed
    }
}

/// How long a timestamp must be in the past before it is trusted on its own.
///
/// Filesystem timestamps can be coarse (a few milliseconds on Linux, 1-2 s on FAT):
/// a same-size write that lands in the same tick keeps both mtime and length. Only
/// once the timestamp is comfortably old can no later write reuse it, so the
/// metadata shortcut is safe from then on.
const TIMESTAMP_TRUST_AFTER: Duration = Duration::from_secs(2);

fn timestamp_is_settled(modified: Option<SystemTime>) -> bool {
    modified.is_some_and(|modified| {
        SystemTime::now()
            .duration_since(modified)
            .is_ok_and(|age| age > TIMESTAMP_TRUST_AFTER)
    })
}

fn collect(
    path: &Path,
    previous: &BTreeMap<PathBuf, FileStamp>,
    files: &mut BTreeMap<PathBuf, FileStamp>,
) {
    let Ok(metadata) = std::fs::metadata(path) else {
        return;
    };
    let modified = metadata.modified().ok();
    let len = metadata.len();
    let stamp = match previous.get(path) {
        // Metadata first: an unchanged mtime/size skips the read and the hash entirely,
        // but only for timestamps old enough that a same-tick write cannot hide behind
        // them (see TIMESTAMP_TRUST_AFTER).
        Some(old)
            if modified.is_some()
                && old.modified == modified
                && old.len == len
                && timestamp_is_settled(modified) =>
        {
            old.clone()
        }
        _ => {
            let bytes = std::fs::read(path).unwrap_or_default();
            let mut hasher = DefaultHasher::new();
            bytes.hash(&mut hasher);
            FileStamp {
                modified,
                len,
                hash: hasher.finish(),
            }
        }
    };
    files.insert(path.to_path_buf(), stamp);
}

/// Timing for the watcher loop.
#[derive(Clone, Copy, Debug)]
pub struct WatchSettings {
    pub poll_interval: Duration,
    pub debounce: Duration,
}

impl Default for WatchSettings {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_millis(100),
            debounce: Duration::from_millis(250),
        }
    }
}

/// What the reload thread decided about one settled change.
#[derive(Clone, Debug)]
pub enum ReloadEvent {
    /// The new configuration is valid and replaced the old one.
    Applied(Box<Loaded>),
    /// The new configuration is invalid; the last good one keeps running and a banner shows.
    Rejected { diagnostics: Diagnostics },
}

/// Owns the watcher thread and the last-known-good configuration.
pub struct HotReload {
    watch: ReloadWatch,
    current: Loaded,
    banner: Option<Diagnostics>,
}

/// Event stream for callers that already own the active configuration.
pub struct ReloadWatch {
    receiver: Receiver<ReloadEvent>,
    stop: mpsc::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

/// Block for `duration`; false when a stop request (or a dropped sender) ends the wait.
///
/// Waiting on the stop channel instead of slicing the sleep wakes the thread once per
/// interval instead of every 20 ms, and `Drop` still returns immediately.
fn wait_for_stop(stop: &Receiver<()>, duration: Duration) -> bool {
    match stop.recv_timeout(duration) {
        Ok(()) | Err(RecvTimeoutError::Disconnected) => false,
        Err(RecvTimeoutError::Timeout) => true,
    }
}

/// Longest wait between idle polls: ten times the base interval, capped at one second.
///
/// `poll_interval` stays the reaction time right after any change; the wait only doubles
/// while nothing changes, so an idle terminal stops scanning the filesystem at 10 Hz.
fn backoff_ceiling(base: Duration) -> Duration {
    base.saturating_mul(10)
        .min(Duration::from_secs(1))
        .max(base)
}

impl HotReload {
    /// Load once, then watch the config directory in the background.
    pub fn start(paths: ConfigPaths, cli: Option<PartialConfig>, settings: WatchSettings) -> Self {
        let loader = ConfigLoader::new(paths.clone());
        let current = loader.load_with(cli.clone());
        let watch = ReloadWatch::start(paths, current.sources.clone(), cli, settings, || {})
            .expect("start configuration watcher");
        Self {
            watch,
            current,
            banner: None,
        }
    }
}

impl ReloadWatch {
    /// Snapshot the initial sources before returning. Notify only after enqueueing;
    /// the callback runs on the watcher thread and must not block.
    pub fn start(
        paths: ConfigPaths,
        sources: Vec<PathBuf>,
        cli: Option<PartialConfig>,
        settings: WatchSettings,
        notify: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let loader = ConfigLoader::new(paths.clone());
        let (sender, receiver) = mpsc::channel();
        let (stop, stop_thread) = mpsc::channel();
        // Snapshot before returning so a write right after start is always noticed.
        let mut watcher = PollingWatcher::new(paths);
        watcher.watch_files(sources);
        let thread = std::thread::Builder::new()
            .name("cacharrito-config-reload".into())
            .spawn(move || {
                let base = settings.poll_interval;
                let ceiling = backoff_ceiling(base);
                let mut interval = base;
                while wait_for_stop(&stop_thread, interval) {
                    if watcher.poll().is_empty() {
                        interval = interval.saturating_mul(2).min(ceiling);
                        continue;
                    }
                    // Debounce: wait until the files have been quiet for `debounce`.
                    interval = base;
                    let mut last_change = Instant::now();
                    loop {
                        if !wait_for_stop(&stop_thread, base) {
                            return;
                        }
                        if !watcher.poll().is_empty() {
                            last_change = Instant::now();
                        } else if last_change.elapsed() >= settings.debounce {
                            break;
                        }
                    }
                    let loaded = loader.load_with(cli.clone());
                    // Includes can appear or disappear between loads: keep watching every one seen.
                    watcher.watch_files(loaded.sources.iter().cloned());
                    if !loaded.diagnostics.has_errors() {
                        // A valid load is the new include set: drop files it no longer reads.
                        watcher.prune_files(&loaded.sources);
                    }
                    let event = if loaded.diagnostics.has_errors() {
                        ReloadEvent::Rejected {
                            diagnostics: loaded.diagnostics,
                        }
                    } else {
                        ReloadEvent::Applied(Box::new(loaded))
                    };
                    if sender.send(event).is_err() {
                        return;
                    }
                    notify();
                }
            })?;
        Ok(Self {
            receiver,
            stop,
            thread: Some(thread),
        })
    }

    /// Take one settled change without copying its payload.
    pub fn try_recv(&self) -> Option<ReloadEvent> {
        self.receiver.try_recv().ok()
    }
}

impl HotReload {
    /// Last good configuration (updated only by [`ReloadEvent::Applied`]).
    pub fn current(&self) -> &Loaded {
        &self.current
    }

    /// Current error banner, if the last reload was rejected.
    pub fn banner(&self) -> Option<&Diagnostics> {
        self.banner.as_ref()
    }

    pub fn take_banner(&mut self) -> Option<Diagnostics> {
        self.banner.take()
    }

    /// Non-blocking: apply a pending event, if any.
    pub fn pump(&mut self) -> Option<ReloadEvent> {
        let event = self.watch.try_recv()?;
        self.apply(&event);
        Some(event)
    }

    /// Block until an event or timeout, then apply it (UI frame loop and tests).
    pub fn wait(&mut self, timeout: Duration) -> Option<ReloadEvent> {
        match self.watch.receiver.recv_timeout(timeout) {
            Ok(event) => {
                self.apply(&event);
                Some(event)
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => None,
        }
    }

    fn apply(&mut self, event: &ReloadEvent) {
        match event {
            ReloadEvent::Applied(loaded) => {
                self.current = (**loaded).clone();
                self.banner = None;
            }
            ReloadEvent::Rejected { diagnostics } => {
                self.banner = Some(diagnostics.clone());
            }
        }
    }
}

impl Drop for ReloadWatch {
    fn drop(&mut self) {
        // The thread notices the request even mid-wait; a disconnected channel also stops it.
        let _ = self.stop.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn fast_settings() -> WatchSettings {
        WatchSettings {
            poll_interval: Duration::from_millis(20),
            debounce: Duration::from_millis(60),
        }
    }

    fn wait_for_applied(reload: &mut HotReload, started: Instant, what: &str) {
        loop {
            if let Some(ReloadEvent::Applied(_)) = reload.wait(Duration::from_millis(100)) {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(1),
                "{what} reload took over 1 s"
            );
        }
    }

    #[test]
    fn notification_follows_publication_and_survives_rejection() {
        let dir = TempDir::new("reload-notify");
        let (tx, rx) = mpsc::channel();
        let watch = ReloadWatch::start(dir.paths(), Vec::new(), None, fast_settings(), move || {
            tx.send(()).unwrap();
        })
        .unwrap();
        dir.write("config/config.toml", "[broken");
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(
            watch.try_recv(),
            Some(ReloadEvent::Rejected { .. })
        ));
        dir.write("config/config.toml", "[general]\nscrollback = 2000\n");
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            matches!(watch.try_recv(), Some(ReloadEvent::Applied(loaded))
            if loaded.config.general.scrollback_lines == 2000)
        );
    }

    #[test]
    fn hot_reload_applies_within_one_second() {
        let dir = TempDir::new("hot-reload");
        dir.write("config/config.toml", "[general]\nscrollback = 1000\n");
        let mut reload = HotReload::start(dir.paths(), None, fast_settings());
        assert_eq!(reload.current().config.general.scrollback_lines, 1000);

        let started = Instant::now();
        dir.write("config/config.toml", "[general]\nscrollback = 2000\n");
        wait_for_applied(&mut reload, started, "config");
        assert_eq!(reload.current().config.general.scrollback_lines, 2000);
        assert!(reload.banner().is_none());
    }

    #[test]
    fn invalid_edit_keeps_last_known_good_and_shows_a_banner() {
        let dir = TempDir::new("hot-reload-error");
        dir.write("config/config.toml", "[general]\nscrollback = 1000\n");
        let mut reload = HotReload::start(dir.paths(), None, fast_settings());

        let started = Instant::now();
        dir.write("config/config.toml", "[general\nbroken =");
        loop {
            if let Some(ReloadEvent::Rejected { .. }) = reload.wait(Duration::from_millis(100)) {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(1),
                "reject took over 1 s"
            );
        }
        assert_eq!(reload.current().config.general.scrollback_lines, 1000);
        let banner = reload.banner().expect("banner");
        assert!(banner.has_errors());
        assert!(banner.render().contains("config.toml"));

        // Fixing the file clears the banner.
        let started = Instant::now();
        dir.write("config/config.toml", "[general]\nscrollback = 3000\n");
        wait_for_applied(&mut reload, started, "recovery");
        assert!(reload.banner().is_none());
        assert_eq!(reload.current().config.general.scrollback_lines, 3000);
    }

    #[test]
    fn theme_file_changes_trigger_a_reload() {
        let dir = TempDir::new("hot-reload-theme");
        dir.write("config/config.toml", "[ui]\ntheme = \"custom\"\n");
        dir.write(
            "config/themes/custom.toml",
            "[colors.primary]\nbackground = \"#101010\"\nforeground = \"#eeeeee\"\n",
        );
        let mut reload = HotReload::start(dir.paths(), None, fast_settings());
        let started = Instant::now();
        dir.write(
            "config/themes/custom.toml",
            "[colors.primary]\nbackground = \"#202020\"\nforeground = \"#eeeeee\"\n",
        );
        wait_for_applied(&mut reload, started, "theme");
    }

    #[test]
    fn included_file_outside_the_config_dir_triggers_a_reload() {
        let dir = TempDir::new("hot-reload-include");
        dir.write(
            "config/config.toml",
            "[general]\ninclude = [\"../shared/extra.toml\"]\nscrollback = 1000\n",
        );
        dir.write("shared/extra.toml", "[font]\nsize = 10.0\n");
        let mut reload = HotReload::start(dir.paths(), None, fast_settings());
        assert_eq!(reload.current().config.font.size, 10.0);

        let started = Instant::now();
        dir.write("shared/extra.toml", "[font]\nsize = 12.0\n");
        wait_for_applied(&mut reload, started, "include");
        assert_eq!(reload.current().config.font.size, 12.0);
    }

    #[test]
    fn backoff_doubles_up_to_the_ceiling() {
        assert_eq!(
            backoff_ceiling(Duration::from_millis(100)),
            Duration::from_secs(1)
        );
        assert_eq!(
            backoff_ceiling(Duration::from_millis(20)),
            Duration::from_millis(200)
        );
        assert_eq!(
            backoff_ceiling(Duration::from_secs(2)),
            Duration::from_secs(2)
        );
    }

    #[test]
    fn removed_include_stops_being_watched() {
        let dir = TempDir::new("hot-reload-prune");
        dir.write(
            "config/config.toml",
            "[general]\ninclude = [\"../shared/extra.toml\"]\n",
        );
        dir.write("shared/extra.toml", "[font]\nsize = 10.0\n");
        let mut reload = HotReload::start(dir.paths(), None, fast_settings());
        assert_eq!(reload.current().config.font.size, 10.0);

        // Drop the include: the file is no longer part of the configuration.
        dir.write("config/config.toml", "[general]\n");
        wait_for_applied(&mut reload, Instant::now(), "prune");
        while reload.pump().is_some() {}

        dir.write("shared/extra.toml", "[font]\nsize = 12.0\n");
        assert!(
            reload.wait(Duration::from_millis(400)).is_none(),
            "an include removed from the config must stop triggering reloads"
        );
    }

    #[test]
    fn broken_include_stays_watched_until_it_comes_back() {
        let dir = TempDir::new("hot-reload-broken-include");
        dir.write(
            "config/config.toml",
            "[general]\ninclude = [\"../shared/extra.toml\"]\nscrollback = 1000\n",
        );
        let include = dir.write("shared/extra.toml", "[font]\nsize = 10.0\n");
        let mut reload = HotReload::start(dir.paths(), None, fast_settings());
        assert_eq!(reload.current().config.font.size, 10.0);

        let started = Instant::now();
        std::fs::remove_file(&include).unwrap();
        loop {
            if let Some(ReloadEvent::Rejected { .. }) = reload.wait(Duration::from_millis(100)) {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(1),
                "reject took over 1 s"
            );
        }

        let started = Instant::now();
        dir.write("shared/extra.toml", "[font]\nsize = 12.0\n");
        wait_for_applied(&mut reload, started, "recreated include");
        assert_eq!(reload.current().config.font.size, 12.0);
    }

    #[test]
    fn rewriting_identical_content_reports_no_change() {
        let dir = TempDir::new("hot-reload-identical");
        let path = dir.write("config/config.toml", "[general]\nscrollback = 1000\n");
        let mut watcher = PollingWatcher::new(dir.paths());
        assert!(watcher.poll().is_empty());

        // Same bytes: metadata may change but the hash does not, so there is no reload.
        std::fs::write(&path, "[general]\nscrollback = 1000\n").unwrap();
        assert!(watcher.poll().is_empty());

        // Different content (and length) is reported once, then settles.
        std::fs::write(&path, "[general]\nscrollback = 2000\n").unwrap();
        assert_eq!(watcher.poll(), vec![ChangedFile { path: path.clone() }]);
        assert!(watcher.poll().is_empty());
    }

    #[test]
    fn same_size_edit_with_an_unchanged_timestamp_is_detected() {
        let dir = TempDir::new("hot-reload-same-tick");
        let path = dir.write("config/config.toml", "[general]\nscrollback = 1000\n");
        let mut watcher = PollingWatcher::new(dir.paths());
        assert!(watcher.poll().is_empty());
        let stamp = std::fs::metadata(&path).unwrap().modified().unwrap();

        // Same length and the same mtime: exactly what a coarse filesystem clock
        // produces when two writes land in one tick. The content hash must win.
        std::fs::write(&path, "[general]\nscrollback = 2000\n").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(stamp)
            .unwrap();

        assert_eq!(watcher.poll(), vec![ChangedFile { path: path.clone() }]);
        assert!(watcher.poll().is_empty());
    }

    #[test]
    fn drop_is_responsive_while_files_keep_changing() {
        let dir = TempDir::new("hot-reload-stop");
        dir.write("config/config.toml", "[general]\nscrollback = 1000\n");
        let reload = HotReload::start(dir.paths(), None, fast_settings());

        let config = dir.paths().config_file;
        let writing = Arc::new(AtomicBool::new(true));
        let writer_flag = Arc::clone(&writing);
        let writer = std::thread::spawn(move || {
            let mut scrollback = 1000;
            while writer_flag.load(Ordering::Relaxed) {
                scrollback += 1;
                let _ = std::fs::write(&config, format!("[general]\nscrollback = {scrollback}\n"));
                std::thread::sleep(Duration::from_millis(5));
            }
        });

        std::thread::sleep(Duration::from_millis(100));
        let started = Instant::now();
        drop(reload);
        let elapsed = started.elapsed();
        writing.store(false, Ordering::Relaxed);
        writer.join().expect("writer thread");
        assert!(
            elapsed < Duration::from_secs(2),
            "drop blocked for {elapsed:?}"
        );
    }

    #[test]
    fn session_state_inside_the_config_dir_is_not_watched_as_config() {
        let dir = TempDir::new("watch-state-ignored");
        let mut paths = dir.paths();
        paths.state_dir = paths.config_dir.clone();
        std::fs::create_dir_all(&paths.config_dir).unwrap();
        let mut watcher = PollingWatcher::new(paths.clone());
        assert!(watcher.poll().is_empty());

        std::fs::write(
            paths.state_dir.join(crate::state::STATE_FILE),
            "schema-version = 1\nlast-cwd = \"/tmp\"\n",
        )
        .unwrap();
        assert!(
            watcher.poll().is_empty(),
            "state.toml must be ignored by the config watcher"
        );

        std::fs::write(&paths.config_file, "[general]\nscrollback = 2000\n").unwrap();
        assert_eq!(
            watcher.poll(),
            vec![ChangedFile {
                path: paths.config_file.clone()
            }]
        );
    }
}
