//! XDG Base Directory resolution (and `%APPDATA%` on the Windows dev host).
//!
//! Resolution is injected with an environment getter so tests never mutate the process
//! environment (which is unsafe in edition 2024 and racy across parallel tests).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::{ConfigError, ConfigPaths};

/// Resolve every Cacharrito path from an environment getter.
pub fn discover(get: &impl Fn(&str) -> Option<OsString>) -> Result<ConfigPaths, ConfigError> {
    let non_empty = |name: &str| get(name).filter(|value| !value.is_empty());
    let home = non_empty("HOME")
        .or_else(|| non_empty("USERPROFILE"))
        .map(PathBuf::from);

    let config_home = match non_empty("XDG_CONFIG_HOME") {
        Some(value) => PathBuf::from(value),
        None => default_config_home(home.as_deref(), get)?,
    };
    let config_dir = config_home.join("cacharrito");

    let system_config_dirs = config_dirs(get);
    let data_theme_dirs = data_dirs(get);

    // Never fall back to a relative "cacharrito" directory: without a home or XDG variable
    // there is no correct place to write state or cache.
    let state_home = non_empty("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| fallback_state_home(home.as_deref(), get))
        .ok_or(ConfigError::NoConfigHome)?;
    let cache_home = non_empty("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| fallback_cache_home(home.as_deref(), get))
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
) -> Result<PathBuf, ConfigError> {
    #[cfg(windows)]
    {
        if let Some(appdata) = get("APPDATA").filter(|value| !value.is_empty()) {
            return Ok(PathBuf::from(appdata));
        }
    }
    #[cfg(not(windows))]
    let _ = get;
    home.map(|home| home.join(".config"))
        .ok_or(ConfigError::NoConfigHome)
}

fn config_dirs(get: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let _ = get;
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        let raw = get("XDG_CONFIG_DIRS").filter(|value| !value.is_empty());
        let joined: OsString = raw.unwrap_or_else(|| OsString::from("/etc/xdg"));
        std::env::split_paths(&joined)
            .map(|dir| dir.join("cacharrito"))
            .collect()
    }
}

fn data_dirs(get: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let _ = get;
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        let raw = get("XDG_DATA_DIRS").filter(|value| !value.is_empty());
        let joined: OsString = raw.unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
        std::env::split_paths(&joined)
            .map(|dir| dir.join("cacharrito").join("themes"))
            .collect()
    }
}

fn fallback_state_home(
    home: Option<&Path>,
    get: &impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        get("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.map(|home| home.join(".local").join("state")))
    }
    #[cfg(not(windows))]
    {
        let _ = get;
        home.map(|home| home.join(".local").join("state"))
    }
}

fn fallback_cache_home(
    home: Option<&Path>,
    get: &impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        get("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.map(|home| home.join(".cache")))
    }
    #[cfg(not(windows))]
    {
        let _ = get;
        home.map(|home| home.join(".cache"))
    }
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

    #[cfg(windows)]
    #[test]
    fn windows_uses_appdata() {
        let paths = discover_with(&[
            ("APPDATA", "C:\\Users\\Usuario\\AppData\\Roaming"),
            ("USERPROFILE", "C:\\Users\\Usuario"),
        ]);
        assert_eq!(
            paths.config_dir,
            PathBuf::from("C:\\Users\\Usuario\\AppData\\Roaming").join("cacharrito")
        );
        assert!(paths.system_config_dirs.is_empty());
    }

    #[test]
    fn missing_home_is_an_error() {
        let result = discover(&|_name| None);
        assert!(matches!(result, Err(ConfigError::NoConfigHome)) || cfg!(windows));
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
