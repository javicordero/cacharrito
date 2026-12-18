//! Layered loading: embedded defaults → system config → includes → user config → CLI.
//!
//! Includes load immediately before the file that declares them, relative to that file, with
//! `~` expansion, a depth cap of 8 and cycle detection. A missing include is an I/O error.
//! Loading never fails hard: every problem becomes a diagnostic and the last good values stay.

use std::path::{Path, PathBuf};

use crate::diagnostics::{Diagnostic, DiagnosticKind, Diagnostics};
use crate::paths::expand_tilde;
use crate::schema::PartialConfig;
use crate::{CacharritoConfig, ConfigError, ConfigPaths, Loaded};

pub(crate) mod save;

pub use save::{SaveReport, save};

/// Loads the layered configuration for one set of XDG paths.
#[derive(Clone, Debug)]
pub struct ConfigLoader {
    paths: ConfigPaths,
}

impl ConfigLoader {
    pub fn new(paths: ConfigPaths) -> Self {
        Self { paths }
    }

    pub fn paths(&self) -> &ConfigPaths {
        &self.paths
    }

    /// Load the effective configuration with no CLI overrides.
    pub fn load(&self) -> Loaded {
        self.load_with(None)
    }

    /// Load the effective configuration, with an optional highest-precedence CLI layer.
    pub fn load_with(&self, cli: Option<PartialConfig>) -> Loaded {
        let mut state = LoadState::default();

        // XDG_CONFIG_DIRS: earlier entries win, so merge them lowest-first.
        for dir in self.paths.system_config_dirs.iter().rev() {
            state.load_file(&dir.join("config.toml"), false, 0);
        }
        state.load_file(&self.paths.config_file, false, 0);
        if let Some(cli) = cli {
            state.merged.merge(cli);
        }

        let mut config = CacharritoConfig::default();
        state.merged.apply(&mut config);
        // A relative theme path is relative to the configuration directory, not to the
        // process CWD: the same config.toml must select the same theme from anywhere.
        config.ui.theme = config.ui.theme.resolved(&self.paths.config_dir);
        crate::validate::validate(&config, &mut state.diagnostics);
        crate::validate::validate_themes(&config, &self.paths, &mut state.diagnostics);

        Loaded {
            config,
            paths: self.paths.clone(),
            diagnostics: state.diagnostics,
            sources: state.sources,
            read_only: state.read_only,
        }
    }

    /// `--check-config`: load and report 0 valid / 2 invalid / 1 I/O error.
    pub fn check(&self) -> CheckReport {
        CheckReport {
            loaded: self.load(),
        }
    }

    /// Atomically merge `edits` into the user's `config.toml`, preserving comments and
    /// unknown keys (see [`save`]).
    pub fn save(&self, edits: &PartialConfig) -> Result<SaveReport, ConfigError> {
        save(&self.paths.config_file, edits)
    }
}

/// Result of `--check-config`; the CLI (M5) prints it and exits with `exit_code`.
#[derive(Clone, Debug)]
pub struct CheckReport {
    pub loaded: Loaded,
}

impl CheckReport {
    pub fn exit_code(&self) -> i32 {
        self.loaded.exit_code()
    }

    pub fn render(&self) -> String {
        if self.loaded.diagnostics.is_empty() {
            format!(
                "configuration OK ({} file(s) loaded)\n",
                self.loaded.sources.len()
            )
        } else {
            self.loaded.diagnostics.render()
        }
    }
}

const MAX_INCLUDE_DEPTH: usize = 8;

#[derive(Default)]
struct LoadState {
    merged: PartialConfig,
    diagnostics: Diagnostics,
    sources: Vec<PathBuf>,
    read_only: bool,
    stack: Vec<PathBuf>,
}

impl LoadState {
    fn load_file(&mut self, file: &Path, required: bool, depth: usize) {
        let canonical = match std::fs::canonicalize(file) {
            Ok(canonical) => canonical,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if required {
                    self.diagnostics.push(Diagnostic::error(
                        DiagnosticKind::Io,
                        format!("included file {} does not exist", file.display()),
                    ));
                }
                return; // An absent user config is the first-run case, not an error.
            }
            Err(error) => {
                // Permission denied, a path through a non-directory, ...: not "absent".
                self.diagnostics.push(Diagnostic::error(
                    DiagnosticKind::Io,
                    format!("cannot access {}: {error}", file.display()),
                ));
                return;
            }
        };
        if self.stack.contains(&canonical) {
            self.diagnostics.push(Diagnostic::error(
                DiagnosticKind::Io,
                format!("include cycle detected at {}", file.display()),
            ));
            return;
        }
        if depth > MAX_INCLUDE_DEPTH {
            self.diagnostics.push(Diagnostic::error(
                DiagnosticKind::Io,
                format!(
                    "include depth exceeds {MAX_INCLUDE_DEPTH} at {}",
                    file.display()
                ),
            ));
            return;
        }
        let source = match std::fs::read_to_string(file) {
            Ok(source) => source,
            Err(error) => {
                self.diagnostics.push(Diagnostic::error(
                    DiagnosticKind::Io,
                    format!("cannot read {}: {error}", file.display()),
                ));
                return;
            }
        };
        let parsed = match crate::schema::parse(file, &source) {
            Ok(parsed) => parsed,
            Err(diagnostics) => {
                self.diagnostics.extend(diagnostics);
                return;
            }
        };
        self.diagnostics.extend(parsed.diagnostics);
        self.read_only |= parsed.newer_schema;

        let includes = parsed
            .config
            .general
            .as_ref()
            .and_then(|general| general.include.clone())
            .unwrap_or_default();

        self.stack.push(canonical);
        for include in includes {
            let expanded = expand_tilde(Path::new(&include));
            let resolved = if expanded.is_absolute() {
                expanded
            } else {
                file.parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(expanded)
            };
            self.load_file(&resolved, true, depth + 1);
        }
        self.stack.pop();

        self.merged.merge(parsed.config);
        self.sources.push(file.to_path_buf());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn precedence_defaults_system_include_user_cli() {
        let dir = TempDir::new("precedence");
        let paths = dir.paths();
        dir.write(
            "etc-xdg/cacharrito/config.toml",
            "[general]\nscrollback = 100\n[font]\nsize = 9.0\n",
        );
        dir.write(
            "config/config.toml",
            "[general]\ninclude = [\"extra.toml\"]\nscrollback = 300\n",
        );
        dir.write(
            "config/extra.toml",
            "[general]\nscrollback = 200\n[font]\nsize = 10.0\n",
        );

        let loader = ConfigLoader::new(paths.clone());
        let loaded = loader.load();
        assert_eq!(loaded.config.general.scrollback_lines, 300);
        assert_eq!(loaded.config.font.size, 10.0);
        assert_eq!(loaded.sources.len(), 3);
        assert_eq!(loaded.exit_code(), 0, "{}", loaded.diagnostics.render());

        let cli = PartialConfig {
            font: Some(crate::schema::FontSection {
                size: Some(14.0),
                ..Default::default()
            }),
            ..Default::default()
        };
        let loaded = loader.load_with(Some(cli));
        assert_eq!(loaded.config.font.size, 14.0);
        assert_eq!(loaded.config.general.scrollback_lines, 300);
    }

    #[test]
    fn relative_theme_paths_resolve_from_the_config_dir() {
        let dir = TempDir::new("theme-path");
        let paths = dir.paths();
        dir.write(
            "config/themes/custom.toml",
            "[colors.primary]\nbackground = \"#010101\"\n",
        );
        dir.write(
            "config/config.toml",
            "[ui]\ntheme = \"themes/custom.toml\"\n",
        );

        let loaded = ConfigLoader::new(paths.clone()).load();
        assert_eq!(
            loaded.config.ui.theme,
            crate::ThemeSelection::Path(paths.themes_dir.join("custom.toml"))
        );
        assert!(
            !loaded
                .diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("does not exist")),
            "{}",
            loaded.diagnostics.render()
        );
    }

    #[test]
    fn missing_include_is_an_io_error() {
        let dir = TempDir::new("missing-include");
        dir.write(
            "config/config.toml",
            "[general]\ninclude = [\"nope.toml\"]\n",
        );
        let report = ConfigLoader::new(dir.paths()).check();
        assert_eq!(report.exit_code(), 1);
        assert!(report.loaded.diagnostics.has_io_errors());
        assert!(report.render().contains("nope.toml"));
    }

    #[test]
    fn include_cycles_are_reported_not_followed() {
        let dir = TempDir::new("cycle");
        dir.write("config/config.toml", "[general]\ninclude = [\"a.toml\"]\n");
        dir.write("config/a.toml", "[general]\ninclude = [\"config.toml\"]\n");
        let loaded = ConfigLoader::new(dir.paths()).load();
        assert!(
            loaded
                .diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("cycle"))
        );
        assert_eq!(loaded.exit_code(), 1);
    }

    #[test]
    fn check_config_reports_0_valid_2_invalid_and_all_diagnostics() {
        let dir = TempDir::new("check");
        let paths = dir.paths();
        dir.write("config/config.toml", "[font]\nsize = 11.0\n");
        assert_eq!(ConfigLoader::new(paths.clone()).check().exit_code(), 0);

        dir.write(
            "config/config.toml",
            "[font]\nsize = 100.0\n[window]\nopacity = 3.0\n[general]\nscrollback = 1\n",
        );
        let report = ConfigLoader::new(paths).check();
        assert_eq!(report.exit_code(), 2);
        assert_eq!(report.loaded.diagnostics.entries.len(), 3);
        assert!(report.render().contains("font.size"));
        assert!(report.render().contains("window.opacity"));
        assert!(report.render().contains("general.scrollback"));
    }

    #[test]
    fn syntax_error_is_invalid_not_io() {
        let dir = TempDir::new("syntax");
        dir.write("config/config.toml", "[general\n");
        assert_eq!(ConfigLoader::new(dir.paths()).check().exit_code(), 2);
    }

    #[test]
    fn newer_schema_marks_read_only() {
        let dir = TempDir::new("readonly");
        dir.write(
            "config/config.toml",
            "schema-version = 7\n[general]\nscrollback = 5000\n",
        );
        let loaded = ConfigLoader::new(dir.paths()).load();
        assert!(loaded.read_only);
        assert_eq!(loaded.config.general.scrollback_lines, 5000);
        assert!(
            loaded
                .diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("read-only"))
        );
    }

    #[test]
    fn unreadable_config_is_an_io_error_not_a_missing_file() {
        let dir = TempDir::new("unreadable");
        let paths = dir.paths();
        // A directory where the file should be: it exists, so it must not be treated as absent.
        std::fs::create_dir_all(&paths.config_file).expect("create directory");
        let report = ConfigLoader::new(paths).check();
        assert_eq!(report.exit_code(), 1);
        assert!(report.loaded.diagnostics.has_io_errors());
        assert!(report.render().contains("config.toml"));
    }

    #[test]
    fn unknown_keys_warn_but_exit_code_stays_zero() {
        let dir = TempDir::new("unknown");
        dir.write("config/config.toml", "[general]\nbogus = 1\n");
        let report = ConfigLoader::new(dir.paths()).check();
        assert_eq!(report.exit_code(), 0);
        assert!(
            report
                .loaded
                .diagnostics
                .entries
                .iter()
                .any(|d| d.kind == DiagnosticKind::UnknownKey)
        );
    }
}
