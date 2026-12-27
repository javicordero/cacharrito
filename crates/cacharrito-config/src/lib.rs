//! `cacharrito-config`: TOML configuration, XDG paths, themes, keybindings and hot reload.
//!
//! No UI dependencies: this crate never imports Rune, winit, wgpu or Wayland
//! (docs/ARCHITECTURE.md §2). The contract types are frozen at M0 (docs/PLAN.md §2);
//! M8 fills in parsing, merging, validation, themes, keybindings, watching and the JSON schema.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

pub mod diagnostics;
pub mod keybind;
pub mod loader;
pub mod merge;
pub mod paths;
pub mod schema;
pub mod state;
#[cfg(test)]
mod test_support;
pub mod theme;
pub mod validate;
pub mod watch;

pub use diagnostics::{Diagnostic, DiagnosticKind, Diagnostics, Severity, SourceLocation};
pub use loader::{CheckReport, ConfigLoader, SaveReport, save};
pub use paths::expand_tilde;
pub use schema::{PartialConfig, SCHEMA_VERSION};
pub use theme::{Rgb, TermTheme, ThemeMode, ThemeRegistry, UiColors};

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/// Interface language. `Auto` resolves from the locale environment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Auto,
    En,
    Es,
}

impl Language {
    /// Resolve `Auto` against the process environment (`LC_ALL` → `LC_MESSAGES` → `LANG`).
    pub fn resolve(self) -> Self {
        match self {
            Self::Auto => locale_from_env(|name| std::env::var_os(name)),
            other => other,
        }
    }

    /// BCP 47-ish code used for catalog selection: `en` or `es`.
    pub fn code(self) -> &'static str {
        match self.resolve() {
            Self::Es => "es",
            Self::Auto | Self::En => "en",
        }
    }

    /// Parse the configuration spelling: `auto`, `en` or `es`.
    pub fn from_code(code: &str) -> Option<Self> {
        match code.to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "en" => Some(Self::En),
            "es" => Some(Self::Es),
            _ => None,
        }
    }
}

/// Map a POSIX locale string to a supported language: `es*` is Spanish, everything else English.
pub fn language_from_locale(locale: Option<&str>) -> Language {
    match locale {
        Some(value) if value.to_ascii_lowercase().starts_with("es") => Language::Es,
        _ => Language::En,
    }
}

/// Resolve the interface language from `LC_ALL`, `LC_MESSAGES` then `LANG`.
///
/// On Windows the development host has no POSIX locale variables by default, so this falls back
/// to English; the UI can pass Rune's system language list later without changing this API.
pub fn locale_from_env(get: impl Fn(&str) -> Option<std::ffi::OsString>) -> Language {
    for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(text) = get(name)
            .as_deref()
            .and_then(std::ffi::OsStr::to_str)
            .filter(|text| !text.is_empty())
        {
            return language_from_locale(Some(text));
        }
    }
    Language::En
}

/// Theme choice: follow the portal color scheme, a named theme, or a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ThemeSelection {
    #[default]
    Auto,
    Named(String),
    Path(PathBuf),
}

impl ThemeSelection {
    /// Parse the `[ui] theme` value: `auto`, a theme name or a `.toml` path.
    ///
    /// A relative path stays relative here; the loader resolves it against the
    /// configuration directory.
    pub fn parse(value: &str) -> Self {
        let trimmed = value.trim();
        if trimmed.eq_ignore_ascii_case("auto") {
            Self::Auto
        } else if trimmed.ends_with(".toml") || trimmed.contains(['/', '\\']) {
            Self::Path(PathBuf::from(trimmed))
        } else {
            Self::Named(trimmed.to_owned())
        }
    }

    /// Resolve a path selection against `base` (the configuration directory).
    ///
    /// Named and `auto` selections are unchanged; a `~` prefix expands to the home directory.
    pub(crate) fn resolved(&self, base: &Path) -> Self {
        match self {
            Self::Path(path) => Self::Path(resolve_theme_path(path, base)),
            other => other.clone(),
        }
    }
}

/// Resolve a theme file path: `~` expansion first, then relative paths against `base`.
///
/// `base` is the configuration directory, so a theme selected in `config.toml` loads the
/// same file no matter where Cacharrito was started from.
pub(crate) fn resolve_theme_path(path: &Path, base: &Path) -> PathBuf {
    let expanded = paths::expand_tilde(path);
    if expanded.is_absolute() {
        expanded
    } else {
        base.join(expanded)
    }
}

/// Where a new shell starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkingDirectory {
    Inherit,
    Home,
    #[default]
    Last,
}

/// When closing a window asks for confirmation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConfirmClose {
    Never,
    #[default]
    Multiple,
    Always,
}

/// Window decorations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decorations {
    #[default]
    System,
    Client,
    None,
}

/// Initial window state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StartupMode {
    #[default]
    Windowed,
    Maximized,
    Fullscreen,
}

/// Tab bar visibility.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TabBar {
    Always,
    #[default]
    Auto,
    Never,
}

/// General application options.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeneralConfig {
    /// Shell to spawn; `None` means the platform default.
    pub shell: Option<String>,
    pub powershell_cwd: bool,
    pub cmd_cwd: bool,
    pub working_directory: WorkingDirectory,
    pub confirm_close: ConfirmClose,
    pub live_reload: bool,
    pub scrollback_lines: usize,
}

/// Window options.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowConfig {
    pub padding_x: u32,
    pub padding_y: u32,
    pub opacity: f32,
    pub decorations: Decorations,
    pub startup_mode: StartupMode,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            padding_x: 16,
            padding_y: 12,
            opacity: 1.0,
            decorations: Decorations::System,
            startup_mode: StartupMode::Windowed,
        }
    }
}

/// Font options for the terminal grid.
#[derive(Clone, Debug, PartialEq)]
pub struct FontConfig {
    pub family: String,
    pub size: f32,
    pub line_height: f32,
    pub ligatures: bool,
    pub fallback: Vec<String>,
}

impl Default for FontConfig {
    fn default() -> Self {
        Self {
            // The intended terminal face. It is not bundled or installed everywhere: the UI
            // falls back to the platform's monospace font when it is missing, so install
            // JetBrains Mono to get the intended appearance.
            family: String::from("JetBrains Mono"),
            size: 14.0,
            line_height: 1.35,
            ligatures: false,
            fallback: Vec::new(),
        }
    }
}

/// UI chrome options.
#[derive(Clone, Debug, PartialEq)]
pub struct UiConfig {
    pub language: Language,
    pub theme: ThemeSelection,
    pub theme_dark: String,
    pub theme_light: String,
    pub tab_bar: TabBar,
    pub accent: String,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            language: Language::Auto,
            theme: ThemeSelection::Auto,
            theme_dark: String::from("cacharrito-dark"),
            theme_light: String::from("cacharrito-ember-light"),
            tab_bar: TabBar::Auto,
            accent: String::from("auto"),
        }
    }
}

/// Finished-command notifications. The in-app tab indicator is the first
/// phase and is off by default; system notifications are recognised by the
/// schema but have no effect yet (the settings panel says so).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotificationsConfig {
    /// Mark a tab whose long command finished while it was not visible.
    pub enabled: bool,
    /// Minimum command duration in seconds (OSC 133 `C` to `D`).
    pub after_seconds: u32,
    /// Reserved for system notifications in a later phase; currently inert.
    pub system: bool,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            after_seconds: 10,
            system: false,
        }
    }
}

/// Fully resolved Cacharrito configuration (defaults < system < includes < user < CLI).
#[derive(Clone, Debug, PartialEq)]
pub struct CacharritoConfig {
    pub schema_version: u32,
    pub general: GeneralConfig,
    pub window: WindowConfig,
    pub font: FontConfig,
    pub ui: UiConfig,
    pub notifications: NotificationsConfig,
    /// Chord → action id, merged over the built-in defaults.
    pub keybindings: BTreeMap<String, String>,
}

impl Default for CacharritoConfig {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            general: GeneralConfig {
                powershell_cwd: true,
                cmd_cwd: true,
                live_reload: true,
                scrollback_lines: 10_000,
                ..GeneralConfig::default()
            },
            window: WindowConfig::default(),
            font: FontConfig::default(),
            ui: UiConfig::default(),
            notifications: NotificationsConfig::default(),
            keybindings: keybind::default_bindings(),
        }
    }
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// XDG (or `%APPDATA%` on Windows) locations Cacharrito reads and writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigPaths {
    /// `$XDG_CONFIG_HOME/cacharrito` (Windows: `%APPDATA%\cacharrito`).
    pub config_dir: PathBuf,
    /// `config_dir/config.toml`.
    pub config_file: PathBuf,
    /// `config_dir/themes`.
    pub themes_dir: PathBuf,
    /// Every `$XDG_CONFIG_DIRS/cacharrito`, in precedence order.
    pub system_config_dirs: Vec<PathBuf>,
    /// Theme search roots under `$XDG_DATA_DIRS`.
    pub data_theme_dirs: Vec<PathBuf>,
    /// `$XDG_STATE_HOME/cacharrito`.
    pub state_dir: PathBuf,
    /// `$XDG_CACHE_HOME/cacharrito`.
    pub cache_dir: PathBuf,
}

impl ConfigPaths {
    /// Resolve the paths from the process environment. Collects no files.
    pub fn discover() -> Result<Self, ConfigError> {
        Self::discover_from(|name| std::env::var_os(name))
    }

    /// Resolve the paths from an injected environment (tests never mutate the process env).
    pub fn discover_from(
        get: impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> Result<Self, ConfigError> {
        paths::discover(&get)
    }

    /// Directories searched for theme files, most specific first.
    pub fn theme_search_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![self.themes_dir.clone()];
        dirs.extend(self.data_theme_dirs.iter().cloned());
        dirs
    }
}

// ---------------------------------------------------------------------------
// Loaded configuration and diagnostics
// ---------------------------------------------------------------------------

/// Result of loading configuration: the merged values, where they came from, and diagnostics.
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    pub config: CacharritoConfig,
    pub paths: ConfigPaths,
    pub diagnostics: Diagnostics,
    /// Files that contributed values, lowest precedence first.
    pub sources: Vec<PathBuf>,
    /// A file declared a newer `schema-version`; the Settings UI must not overwrite it.
    pub read_only: bool,
}

impl Loaded {
    /// `--check-config` exit code: 0 valid, 2 invalid, 1 I/O error.
    pub fn exit_code(&self) -> i32 {
        if self.diagnostics.has_io_errors() {
            1
        } else if self.diagnostics.has_errors() {
            2
        } else {
            0
        }
    }
}

/// Configuration failure that aborts loading (diagnostics cover recoverable problems).
#[derive(Debug)]
pub enum ConfigError {
    Io(std::io::Error),
    NoConfigHome,
    Parse { path: PathBuf, message: String },
    UnsupportedSchemaVersion(u32),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "configuration I/O error: {error}"),
            Self::NoConfigHome => {
                f.write_str("no home or configuration directory could be resolved")
            }
            Self::Parse { path, message } => {
                write!(f, "cannot parse {}: {message}", path.display())
            }
            Self::UnsupportedSchemaVersion(version) => {
                write!(f, "unsupported configuration schema version {version}")
            }
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::NoConfigHome | Self::Parse { .. } | Self::UnsupportedSchemaVersion(_) => None,
        }
    }
}

impl From<std::io::Error> for ConfigError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_report_errors() {
        let mut diagnostics = Diagnostics::default();
        assert!(!diagnostics.has_errors());
        diagnostics.push(Diagnostic::warning(
            DiagnosticKind::UnknownKey,
            "unknown key",
        ));
        assert!(!diagnostics.has_errors());
        diagnostics.push(Diagnostic::error(DiagnosticKind::Semantic, "invalid value"));
        assert!(diagnostics.has_errors());
        assert!(!diagnostics.is_empty());
    }

    #[test]
    fn default_config_is_usable() {
        let config = CacharritoConfig::default();
        assert_eq!(config.general.scrollback_lines, 10_000);
        assert_eq!(config.general.working_directory, WorkingDirectory::Last);
        assert_eq!(config.ui.language, Language::Auto);
        assert!(config.general.live_reload);
        assert!(config.general.powershell_cwd);
        assert!(config.general.cmd_cwd);
        assert!(!config.keybindings.is_empty());
    }

    #[test]
    fn working_directory_accepts_last_and_explicit_overrides() {
        let parsed = schema::parse(
            Path::new("test.toml"),
            "schema-version = 1\n[general]\nworking-directory = \"last\"\npowershell-cwd = false\ncmd-cwd = false\n",
        )
        .expect("valid layer");
        assert!(parsed.diagnostics.is_empty());
        let mut config = CacharritoConfig::default();
        parsed.config.apply(&mut config);
        assert!(!config.general.powershell_cwd);
        assert!(!config.general.cmd_cwd);
        assert_eq!(config.general.working_directory, WorkingDirectory::Last);
        for (source, expected) in [
            ("inherit", WorkingDirectory::Inherit),
            ("home", WorkingDirectory::Home),
        ] {
            let parsed = schema::parse(
                Path::new("test.toml"),
                &format!("schema-version = 1\n[general]\nworking-directory = \"{source}\"\n"),
            )
            .expect("valid layer");
            assert!(parsed.diagnostics.is_empty());
            let mut config = CacharritoConfig::default();
            parsed.config.apply(&mut config);
            assert_eq!(config.general.working_directory, expected);
        }
    }

    #[test]
    fn locale_mapping_is_spanish_only_for_es() {
        assert_eq!(language_from_locale(Some("es_ES.UTF-8")), Language::Es);
        assert_eq!(language_from_locale(Some("ES")), Language::Es);
        assert_eq!(language_from_locale(Some("en_US.UTF-8")), Language::En);
        assert_eq!(language_from_locale(Some("fr_FR")), Language::En);
        assert_eq!(language_from_locale(None), Language::En);
    }

    #[test]
    fn locale_resolution_prefers_lc_all() {
        let env = |name: &str| match name {
            "LC_ALL" => Some(std::ffi::OsString::from("es_MX.UTF-8")),
            "LANG" => Some(std::ffi::OsString::from("en_US.UTF-8")),
            _ => None,
        };
        assert_eq!(locale_from_env(env), Language::Es);
    }

    #[test]
    fn theme_paths_resolve_against_the_config_dir() {
        let base = PathBuf::from("config-dir");
        assert_eq!(
            resolve_theme_path(Path::new("themes/a.toml"), &base),
            base.join("themes/a.toml")
        );
        let absolute = std::env::temp_dir().join("a.toml");
        assert_eq!(resolve_theme_path(&absolute, &base), absolute);
    }

    #[test]
    fn theme_selection_parses_paths_and_names() {
        assert_eq!(ThemeSelection::parse("auto"), ThemeSelection::Auto);
        assert_eq!(
            ThemeSelection::parse("ember-dark"),
            ThemeSelection::Named("ember-dark".into())
        );
        assert_eq!(
            ThemeSelection::parse("/tmp/theme.toml"),
            ThemeSelection::Path(PathBuf::from("/tmp/theme.toml"))
        );
    }
}
