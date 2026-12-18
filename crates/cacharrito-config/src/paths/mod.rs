//! XDG Base Directory resolution (and `%APPDATA%` on the Windows dev host).
//!
//! Resolution is injected with an environment getter so tests never mutate the process
//! environment (which is unsafe in edition 2024 and racy across parallel tests).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::{ConfigError, ConfigPaths};

/// Resolve every Cacharrito path from an environment getter.
pub fn discover(get: &impl Fn(&str) -> Option<OsString>) -> Result<ConfigPaths, ConfigError> {
    discover_platform(get, cfg!(windows))
}

/// Platform-explicit resolution, so Windows branches stay testable on any host.
///
/// Precedence on both platforms: an explicit XDG variable wins when set and non-empty.
/// Without one, Windows uses %APPDATA% (config) and %LOCALAPPDATA% (state/cache), and the
/// system config/data dirs stay empty unless XDG_CONFIG_DIRS/XDG_DATA_DIRS are set explicitly.
fn discover_platform(
    get: &impl Fn(&str) -> Option<OsString>,
    windows: bool,
) -> Result<ConfigPaths, ConfigError> {
    let non_empty = |name: &str| get(name).filter(|value| !value.is_empty());
    let home = non_empty("HOME")
        .or_else(|| non_empty("USERPROFILE"))
        .map(PathBuf::from);

    let config_home = match non_empty("XDG_CONFIG_HOME") {
        Some(value) => PathBuf::from(value),
        None => default_config_home(home.as_deref(), get, windows)?,
    };
    let config_dir = config_home.join("cacharrito");

    let system_config_dirs = config_dirs(get, windows);
    let data_theme_dirs = data_dirs(get, windows);

    // Never fall back to a relative "cacharrito" directory: without a home or XDG variable
    // there is no correct place to write state or cache.
    let state_home = non_empty("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| fallback_state_home(home.as_deref(), get, windows))
        .ok_or(ConfigError::NoConfigHome)?;
    let cache_home = non_empty("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| fallback_cache_home(home.as_deref(), get, windows))
        .ok_or(ConfigError::NoConfigHome)?;

    Ok(ConfigPaths {
        config_file: config_dir.join("config.toml"),
        themes_dir: config_dir.join("themes"),
        config_dir,
        system_config_dirs,
        data_theme_dirs,
        state_dir: state_home.join("cacharrito"),
        cache_dir: cache_home.join("cacharrito"),
    })
}

fn default_config_home(
    home: Option<&Path>,
    get: &impl Fn(&str) -> Option<OsString>,
    windows: bool,
) -> Result<PathBuf, ConfigError> {
    if windows && let Some(appdata) = get("APPDATA").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(appdata));
    }
    home.map(|home| home.join(".config"))
        .ok_or(ConfigError::NoConfigHome)
}

fn config_dirs(get: &impl Fn(&str) -> Option<OsString>, windows: bool) -> Vec<PathBuf> {
    let raw = get("XDG_CONFIG_DIRS").filter(|value| !value.is_empty());
    if windows {
        // No "/etc/xdg" default on Windows; only an explicit XDG_CONFIG_DIRS counts.
        return raw
            .map(|joined| {
                std::env::split_paths(&joined)
                    .map(|dir| dir.join("cacharrito"))
                    .collect()
            })
            .unwrap_or_default();
    }
    let joined: OsString = raw.unwrap_or_else(|| OsString::from("/etc/xdg"));
    std::env::split_paths(&joined)
        .map(|dir| dir.join("cacharrito"))
        .collect()
}

fn data_dirs(get: &impl Fn(&str) -> Option<OsString>, windows: bool) -> Vec<PathBuf> {
    let raw = get("XDG_DATA_DIRS").filter(|value| !value.is_empty());
    if windows {
        return raw
            .map(|joined| {
                std::env::split_paths(&joined)
                    .map(|dir| dir.join("cacharrito").join("themes"))
                    .collect()
            })
            .unwrap_or_default();
    }
    let joined: OsString = raw.unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
    std::env::split_paths(&joined)
        .map(|dir| dir.join("cacharrito").join("themes"))
        .collect()
}

fn fallback_state_home(
    home: Option<&Path>,
    get: &impl Fn(&str) -> Option<OsString>,
    windows: bool,
) -> Option<PathBuf> {
    if windows && let Some(local) = get("LOCALAPPDATA").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(local));
    }
    home.map(|home| home.join(".local").join("state"))
}

fn fallback_cache_home(
    home: Option<&Path>,
    get: &impl Fn(&str) -> Option<OsString>,
    windows: bool,
) -> Option<PathBuf> {
    if windows && let Some(local) = get("LOCALAPPDATA").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(local));
    }
    home.map(|home| home.join(".cache"))
}

/// Expand a leading `~` against `$HOME` (or `%USERPROFILE%` on Windows).
pub fn expand_tilde(path: &Path) -> PathBuf {
    let Some(rest) = path.strip_prefix("~").ok() else {
        return path.to_path_buf();
    };
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    match home {
        Some(home) => home.join(rest),
        None => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_map(pairs: &[(&str, &str)]) -> HashMap<String, OsString> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), OsString::from(*value)))
            .collect()
    }

    fn discover_with(pairs: &[(&str, &str)]) -> ConfigPaths {
        let map = env_map(pairs);
        discover(&|name| map.get(name).cloned()).expect("paths resolve")
    }

    fn discover_windows_with(pairs: &[(&str, &str)]) -> ConfigPaths {
        let map = env_map(pairs);
        discover_platform(&|name| map.get(name).cloned(), true).expect("paths resolve")
    }

    #[test]
    fn respects_xdg_config_home() {
        let paths = discover_with(&[
            ("XDG_CONFIG_HOME", "/custom/config"),
            ("HOME", "/home/javi"),
        ]);
        assert_eq!(paths.config_dir, PathBuf::from("/custom/config/cacharrito"));
        assert_eq!(
            paths.config_file,
            PathBuf::from("/custom/config/cacharrito/config.toml")
        );
        assert_eq!(
            paths.themes_dir,
            PathBuf::from("/custom/config/cacharrito/themes")
        );
    }

    #[test]
    fn falls_back_to_home_dot_config() {
        let paths = discover_with(&[("HOME", "/home/javi")]);
        assert_eq!(
            paths.config_dir,
            PathBuf::from("/home/javi/.config/cacharrito")
        );
        #[cfg(not(windows))]
        {
            assert_eq!(
                paths.state_dir,
                PathBuf::from("/home/javi/.local/state/cacharrito")
            );
            assert_eq!(
                paths.cache_dir,
                PathBuf::from("/home/javi/.cache/cacharrito")
            );
        }
        #[cfg(windows)]
        assert!(paths.state_dir.ends_with("cacharrito"));
    }

    #[cfg(not(windows))]
    #[test]
    fn splits_system_config_and_data_dirs() {
        let paths = discover_with(&[
            ("HOME", "/home/javi"),
            ("XDG_CONFIG_DIRS", "/etc/xdg:/usr/local/etc/xdg"),
            ("XDG_DATA_DIRS", "/usr/local/share:/usr/share"),
        ]);
        assert_eq!(
            paths.system_config_dirs,
            vec![
                PathBuf::from("/etc/xdg/cacharrito"),
                PathBuf::from("/usr/local/etc/xdg/cacharrito")
            ]
        );
        assert_eq!(
            paths.data_theme_dirs,
            vec![
                PathBuf::from("/usr/local/share/cacharrito/themes"),
                PathBuf::from("/usr/share/cacharrito/themes")
            ]
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn defaults_system_dirs_when_unset() {
        let paths = discover_with(&[("HOME", "/home/javi")]);
        assert_eq!(
            paths.system_config_dirs,
            vec![PathBuf::from("/etc/xdg/cacharrito")]
        );
        assert_eq!(
            paths.data_theme_dirs,
            vec![
                PathBuf::from("/usr/local/share/cacharrito/themes"),
                PathBuf::from("/usr/share/cacharrito/themes")
            ]
        );
    }

    #[test]
    fn windows_uses_appdata_and_localappdata() {
        let paths = discover_windows_with(&[
            ("APPDATA", "C:\\Users\\Usuario\\AppData\\Roaming"),
            ("LOCALAPPDATA", "C:\\Users\\Usuario\\AppData\\Local"),
            ("USERPROFILE", "C:\\Users\\Usuario"),
        ]);
        assert_eq!(
            paths.config_dir,
            PathBuf::from("C:\\Users\\Usuario\\AppData\\Roaming").join("cacharrito")
        );
        assert_eq!(
            paths.config_file,
            PathBuf::from("C:\\Users\\Usuario\\AppData\\Roaming")
                .join("cacharrito")
                .join("config.toml")
        );
        assert_eq!(
            paths.state_dir,
            PathBuf::from("C:\\Users\\Usuario\\AppData\\Local").join("cacharrito")
        );
        assert_eq!(
            paths.cache_dir,
            PathBuf::from("C:\\Users\\Usuario\\AppData\\Local").join("cacharrito")
        );
        assert!(paths.system_config_dirs.is_empty());
        assert!(paths.data_theme_dirs.is_empty());
    }

    #[test]
    fn windows_explicit_xdg_wins_and_system_dirs_follow_xdg() {
        // Roots are spelled for the host running the test (join_paths/split_paths
        // use the host separator); the Windows branch logic is what is under test.
        let roots: Vec<PathBuf> = if cfg!(windows) {
            vec![PathBuf::from(r"C:\xdg"), PathBuf::from(r"D:\xdg2")]
        } else {
            vec![PathBuf::from("/xdg"), PathBuf::from("/xdg2")]
        };
        let xdg_config_dirs = std::env::join_paths(&roots).expect("join paths");
        let map = HashMap::from([
            (
                "XDG_CONFIG_HOME".to_owned(),
                OsString::from(r"C:\custom\config"),
            ),
            (
                "APPDATA".to_owned(),
                OsString::from(r"C:\Users\Usuario\AppData\Roaming"),
            ),
            ("XDG_CONFIG_DIRS".to_owned(), xdg_config_dirs),
            (
                "LOCALAPPDATA".to_owned(),
                OsString::from(r"C:\Users\Usuario\AppData\Local"),
            ),
        ]);
        let paths = discover_platform(&|name| map.get(name).cloned(), true).expect("paths resolve");
        assert_eq!(
            paths.config_dir,
            PathBuf::from(r"C:\custom\config").join("cacharrito")
        );
        let expected: Vec<PathBuf> = roots.iter().map(|root| root.join("cacharrito")).collect();
        assert_eq!(paths.system_config_dirs, expected);
    }

    #[test]
    fn windows_without_appdata_falls_back_to_userprofile_dot_config() {
        let paths = discover_windows_with(&[
            ("LOCALAPPDATA", "C:\\Users\\Usuario\\AppData\\Local"),
            ("USERPROFILE", "C:\\Users\\Usuario"),
        ]);
        assert_eq!(
            paths.config_dir,
            PathBuf::from("C:\\Users\\Usuario")
                .join(".config")
                .join("cacharrito")
        );
        assert_eq!(
            paths.state_dir,
            PathBuf::from("C:\\Users\\Usuario\\AppData\\Local").join("cacharrito")
        );
    }

    #[test]
    fn missing_home_is_an_error() {
        let result = discover_platform(&|_name| None, false);
        assert!(matches!(result, Err(ConfigError::NoConfigHome)));
        let result = discover_platform(&|_name| None, true);
        assert!(matches!(result, Err(ConfigError::NoConfigHome)));
    }

    #[test]
    fn missing_home_for_state_and_cache_is_an_error_not_a_relative_path() {
        // XDG_CONFIG_HOME alone must not produce a relative "cacharrito" state/cache directory.
        let result = discover(&|name| match name {
            "XDG_CONFIG_HOME" => Some(OsString::from("/custom/config")),
            _ => None,
        });
        assert!(matches!(result, Err(ConfigError::NoConfigHome)));
    }

    #[test]
    fn tilde_expands_with_home() {
        // Not asserting the absolute result: HOME is read from the real process env here.
        let expanded = expand_tilde(Path::new("~/themes/ember.toml"));
        assert!(expanded.ends_with(Path::new("themes").join("ember.toml")));
    }
}
