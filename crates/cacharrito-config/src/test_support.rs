//! Test-only filesystem helpers (unique temporary directories that clean themselves up).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ConfigPaths;

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(label: &str) -> Self {
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "cacharrito-m8-{label}-{}-{unique}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    pub fn paths(&self) -> ConfigPaths {
        let config_dir = self.path.join("config");
        ConfigPaths {
            config_file: config_dir.join("config.toml"),
            themes_dir: config_dir.join("themes"),
            config_dir,
            system_config_dirs: vec![self.path.join("etc-xdg").join("cacharrito")],
            data_theme_dirs: Vec::new(),
            state_dir: self.path.join("state").join("cacharrito"),
            cache_dir: self.path.join("cache").join("cacharrito"),
        }
    }

    pub fn write(&self, relative: &str, content: &str) -> PathBuf {
        let path = self.path.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(&path, content).expect("write file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
