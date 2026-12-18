//! Persistent session state (the last working directory).
//!
//! This is runtime state, not configuration: it lives under `$XDG_STATE_HOME/cacharrito`,
//! never in `config.toml`, so user edits, comments, hot reload and validation are untouched.
//! The file is versioned and private (directory 0700, file 0600 on Unix); a missing, corrupt,
//! future-version or unusable value is ignored and the caller falls back to its normal start.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::ConfigPaths;
use crate::loader::save::atomic_write_with_mode;

/// Name of the state file inside `ConfigPaths::state_dir`.
pub const STATE_FILE: &str = "state.toml";
/// Schema version written to and understood by this build.
pub const STATE_SCHEMA_VERSION: u32 = 1;

/// Last persisted session values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionState {
    pub last_cwd: Option<PathBuf>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
struct StateFile {
    schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_cwd: Option<PathBuf>,
}

/// Why session state could not be saved.
#[derive(Debug)]
pub enum StateError {
    NoStateDir,
    InvalidDirectory(PathBuf),
    Io(std::io::Error),
    Serialize(String),
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoStateDir => f.write_str("no state directory is available"),
            Self::InvalidDirectory(path) => {
                write!(f, "not an absolute existing directory: {}", path.display())
            }
            Self::Io(error) => write!(f, "{error}"),
            Self::Serialize(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for StateError {}

impl From<std::io::Error> for StateError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Path of the state file for `paths`, or `None` when no state directory was resolved.
pub fn state_path(paths: &ConfigPaths) -> Option<PathBuf> {
    if paths.state_dir.as_os_str().is_empty() {
        None
    } else {
        Some(paths.state_dir.join(STATE_FILE))
    }
}

/// Load the state file, ignoring every failure (missing, unreadable, corrupt, future schema).
pub fn load(paths: &ConfigPaths) -> SessionState {
    let Some(path) = state_path(paths) else {
        return SessionState::default();
    };
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                log::debug!("ignoring session state {}: {error}", path.display());
            }
            return SessionState::default();
        }
    };
    let file: StateFile = match toml::from_str(&source) {
        Ok(file) => file,
        Err(error) => {
            log::debug!("ignoring corrupt session state {}: {error}", path.display());
            return SessionState::default();
        }
    };
    if file.schema_version != STATE_SCHEMA_VERSION {
        log::debug!(
            "ignoring session state {} with schema-version {}",
            path.display(),
            file.schema_version
        );
        return SessionState::default();
    }
    SessionState {
        last_cwd: file.last_cwd,
    }
}

/// Last stored working directory when it is still an absolute, accessible directory.
pub fn load_last_cwd(paths: &ConfigPaths) -> Option<PathBuf> {
    let cwd = load(paths).last_cwd?;
    usable_directory(&cwd).then_some(cwd)
}

/// Save `last_cwd` atomically to `$XDG_STATE_HOME/cacharrito/state.toml`.
///
/// The state directory is created with mode 0700 and the file is written as 0600 on Unix.
/// The target working directory itself is never created.
pub fn save_last_cwd(paths: &ConfigPaths, cwd: &Path) -> Result<(), StateError> {
    if paths.state_dir.as_os_str().is_empty() {
        return Err(StateError::NoStateDir);
    }
    if !cwd.is_absolute() || !cwd.is_dir() {
        return Err(StateError::InvalidDirectory(cwd.to_path_buf()));
    }
    let path = paths.state_dir.join(STATE_FILE);
    let file = StateFile {
        schema_version: STATE_SCHEMA_VERSION,
        last_cwd: Some(cwd.to_path_buf()),
    };
    let contents =
        toml::to_string(&file).map_err(|error| StateError::Serialize(error.to_string()))?;
    atomic_write_with_mode(&path, contents.as_bytes(), Some(0o600), Some(0o700))?;
    Ok(())
}

fn usable_directory(path: &Path) -> bool {
    if !path.is_absolute() || !path.is_dir() {
        return false;
    }
    // A directory we cannot list or traverse is not a safe startup target.
    std::fs::read_dir(path).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn missing_state_is_ignored_without_creating_directories() {
        let dir = TempDir::new("state-missing");
        let paths = dir.paths();
        assert_eq!(load(&paths), SessionState::default());
        assert_eq!(load_last_cwd(&paths), None);
        assert!(
            !paths.state_dir.exists(),
            "loading must not create directories"
        );
    }

    #[test]
    fn corrupt_or_unversioned_state_is_ignored() {
        let dir = TempDir::new("state-corrupt");
        let paths = dir.paths();
        std::fs::create_dir_all(&paths.state_dir).unwrap();
        let file = paths.state_dir.join(STATE_FILE);
        for source in [
            "not toml = [",
            "last-cwd = \"/tmp\"\n",
            "schema-version = 0\nlast-cwd = \"/tmp\"\n",
        ] {
            std::fs::write(&file, source).unwrap();
            assert_eq!(load_last_cwd(&paths), None, "source: {source}");
        }
    }

    #[test]
    fn future_schema_is_ignored() {
        let dir = TempDir::new("state-future");
        let paths = dir.paths();
        std::fs::create_dir_all(&paths.state_dir).unwrap();
        std::fs::write(
            paths.state_dir.join(STATE_FILE),
            "schema-version = 2\nlast-cwd = \"/tmp\"\n",
        )
        .unwrap();
        assert_eq!(load_last_cwd(&paths), None);
    }

    #[test]
    fn nonexistent_or_relative_last_cwd_is_ignored() {
        let dir = TempDir::new("state-no-cwd");
        let paths = dir.paths();
        std::fs::create_dir_all(&paths.state_dir).unwrap();
        let file = paths.state_dir.join(STATE_FILE);
        std::fs::write(
            &file,
            "schema-version = 1\nlast-cwd = \"/definitely/not/a/dir/cacharrito-test\"\n",
        )
        .unwrap();
        assert_eq!(load_last_cwd(&paths), None);
        std::fs::write(&file, "schema-version = 1\nlast-cwd = \"relative/path\"\n").unwrap();
        assert_eq!(load_last_cwd(&paths), None);
    }

    #[test]
    fn save_and_load_round_trip_and_atomic_write() {
        let dir = TempDir::new("state-roundtrip");
        let paths = dir.paths();
        let target = dir.paths().config_dir;
        std::fs::create_dir_all(&target).unwrap();
        save_last_cwd(&paths, &target).unwrap();
        assert_eq!(load_last_cwd(&paths), Some(target.clone()));
        let source = std::fs::read_to_string(paths.state_dir.join(STATE_FILE)).unwrap();
        assert!(source.contains("schema-version = 1"));
        assert!(source.contains("last-cwd"));

        // A second save replaces the file without leaving temporary files behind.
        let other = dir.paths().cache_dir;
        std::fs::create_dir_all(&other).unwrap();
        save_last_cwd(&paths, &other).unwrap();
        assert_eq!(load_last_cwd(&paths), Some(other.clone()));
        let leftovers: Vec<_> = std::fs::read_dir(&paths.state_dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .filter(|name| name != STATE_FILE)
            .collect();
        assert!(leftovers.is_empty(), "temporary files left: {leftovers:?}");
    }

    #[test]
    fn save_creates_private_directory_and_file() {
        let dir = TempDir::new("state-perms");
        let paths = dir.paths();
        let target = dir.paths().config_dir;
        std::fs::create_dir_all(&target).unwrap();
        save_last_cwd(&paths, &target).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = std::fs::metadata(&paths.state_dir)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            let file_mode = std::fs::metadata(paths.state_dir.join(STATE_FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(file_mode, 0o600);
        }
    }

    #[test]
    fn save_rejects_missing_target_and_empty_state_dir() {
        let dir = TempDir::new("state-invalid");
        let paths = dir.paths();
        let missing = dir.paths().config_dir;
        assert!(matches!(
            save_last_cwd(&paths, &missing),
            Err(StateError::InvalidDirectory(_))
        ));
        let empty = ConfigPaths::default();
        let other = dir.paths().cache_dir;
        std::fs::create_dir_all(&other).unwrap();
        assert!(matches!(
            save_last_cwd(&empty, &other),
            Err(StateError::NoStateDir)
        ));
        assert!(
            !paths.state_dir.exists(),
            "failed save must not create the state dir"
        );
    }
}
