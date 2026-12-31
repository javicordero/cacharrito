//! Semantic validation: ranges, chords/actions, accent color and theme names.
//!
//! Validation never stops at the first problem: every issue is appended to `Diagnostics`.

use crate::diagnostics::{Diagnostic, DiagnosticKind, Diagnostics};
use crate::keybind::parse_bindings;
use crate::schema::limits;
use crate::theme::{Rgb, ThemeRegistry, load_with_warnings};
use crate::{CacharritoConfig, ConfigPaths, ThemeSelection, resolve_theme_path};

/// Validate the resolved configuration (ranges and keybindings).
pub fn validate(config: &CacharritoConfig, diagnostics: &mut Diagnostics) {
    let mut check_range = |valid: bool, message: String| {
        if !valid {
            diagnostics.push(Diagnostic::error(DiagnosticKind::Semantic, message));
        }
    };
    let in_range = |value: f64, min: f64, max: f64| (min..=max).contains(&value);
    check_range(
        in_range(
            f64::from(config.font.size),
            limits::FONT_SIZE_MIN,
            limits::FONT_SIZE_MAX,
        ),
        format!(
            "font.size must be between {} and {} (got {})",
            limits::FONT_SIZE_MIN,
            limits::FONT_SIZE_MAX,
            config.font.size
        ),
    );
    check_range(
        in_range(
            f64::from(config.font.line_height),
            limits::LINE_HEIGHT_MIN,
            limits::LINE_HEIGHT_MAX,
        ),
        format!(
            "font.line-height must be between {} and {} (got {})",
            limits::LINE_HEIGHT_MIN,
            limits::LINE_HEIGHT_MAX,
            config.font.line_height
        ),
    );
    check_range(
        in_range(
            f64::from(config.window.opacity),
            limits::OPACITY_MIN,
            limits::OPACITY_MAX,
        ),
        format!(
            "window.opacity must be between {} and {} (got {})",
            limits::OPACITY_MIN,
            limits::OPACITY_MAX,
            config.window.opacity
        ),
    );
    let padding = limits::PADDING_MIN..=limits::PADDING_MAX;
    check_range(
        padding.contains(&i64::from(config.window.padding_x))
            && padding.contains(&i64::from(config.window.padding_y)),
        format!(
            "window.padding must be between {} and {} (got x={}, y={})",
            limits::PADDING_MIN,
            limits::PADDING_MAX,
            config.window.padding_x,
            config.window.padding_y
        ),
    );
    let scrollback = i64::try_from(config.general.scrollback_lines).unwrap_or(i64::MAX);
    check_range(
        (limits::SCROLLBACK_MIN..=limits::SCROLLBACK_MAX).contains(&scrollback),
        format!(
            "general.scrollback must be between {} and {} (got {})",
            limits::SCROLLBACK_MIN,
            limits::SCROLLBACK_MAX,
            config.general.scrollback_lines
        ),
    );

    let notify_after = i64::from(config.notifications.after_seconds);
    check_range(
        (limits::NOTIFY_AFTER_MIN..=limits::NOTIFY_AFTER_MAX).contains(&notify_after),
        format!(
            "notifications.after-seconds must be between {} and {} (got {})",
            limits::NOTIFY_AFTER_MIN,
            limits::NOTIFY_AFTER_MAX,
            config.notifications.after_seconds
        ),
    );

    if config.ui.accent != "auto" && Rgb::parse(&config.ui.accent).is_err() {
        diagnostics.push(Diagnostic::error(
            DiagnosticKind::Semantic,
            format!(
                "ui.accent must be `auto` or a color (got `{}`)",
                config.ui.accent
            ),
        ));
    }

    // Invalid entries are reported, but they never hide the remaining (valid) bindings.
    let parsed = parse_bindings(&config.keybindings);
    diagnostics.extend(parsed.diagnostics);
}

/// Validate that the selected themes exist (a warning: the UI can fall back) and report the
/// problems found in the theme files.
pub fn validate_themes(
    config: &CacharritoConfig,
    paths: &ConfigPaths,
    diagnostics: &mut Diagnostics,
) {
    let registry = ThemeRegistry::discover(paths);
    diagnostics.extend(registry.diagnostics().clone());
    let mut check = |label: &str, selection: &ThemeSelection| match selection {
        ThemeSelection::Auto => {}
        ThemeSelection::Named(name) => {
            if registry.get(name).is_none() {
                diagnostics.push(Diagnostic::warning(
                    DiagnosticKind::Semantic,
                    format!("{label}: unknown theme `{name}`"),
                ));
            }
        }
        ThemeSelection::Path(path) => {
            // Relative theme paths belong to the configuration directory, never to the
            // process working directory: the same config.toml must validate from anywhere.
            let path = resolve_theme_path(path, &paths.config_dir);
            if !path.exists() {
                diagnostics.push(Diagnostic::warning(
                    DiagnosticKind::Semantic,
                    format!("{label}: theme file {} does not exist", path.display()),
                ));
            } else if let Ok((_, warnings)) = load_with_warnings(&path) {
                // The file may also sit in a theme directory, where discovery reported it.
                for warning in warnings {
                    if !diagnostics.entries.contains(&warning) {
                        diagnostics.push(warning);
                    }
                }
            }
        }
    };
    check("ui.theme", &config.ui.theme);
    check(
        "ui.theme-dark",
        &ThemeSelection::Named(config.ui.theme_dark.clone()),
    );
    check(
        "ui.theme-light",
        &ThemeSelection::Named(config.ui.theme_light.clone()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CacharritoConfig;

    #[test]
    fn reports_out_of_range_values() {
        let mut config = CacharritoConfig::default();
        config.font.size = 100.0;
        config.window.opacity = 2.0;
        config.general.scrollback_lines = 1;
        let mut diagnostics = Diagnostics::default();
        validate(&config, &mut diagnostics);
        assert_eq!(diagnostics.entries.len(), 3);
        assert!(diagnostics.has_errors());
    }

    #[test]
    fn scrollback_is_capped_at_the_core_hard_limit() {
        let mut config = CacharritoConfig::default();
        config.general.scrollback_lines = 500_000;
        let mut diagnostics = Diagnostics::default();
        validate(&config, &mut diagnostics);
        assert!(diagnostics.has_errors());
        assert!(
            diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("general.scrollback"))
        );

        // The hard cap itself is accepted; only values above it are rejected.
        config.general.scrollback_lines = 100_000;
        let mut diagnostics = Diagnostics::default();
        validate(&config, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{}", diagnostics.render());
    }

    #[test]
    fn relative_theme_paths_are_checked_against_the_config_dir() {
        let dir = crate::test_support::TempDir::new("validate-relative-theme");
        let paths = dir.paths();
        dir.write(
            "config/themes/custom.toml",
            "[colors.primary]\nbackground = \"#010101\"\n",
        );
        let mut config = CacharritoConfig::default();
        config.ui.theme = ThemeSelection::Path(std::path::PathBuf::from("themes/custom.toml"));
        let mut diagnostics = Diagnostics::default();
        validate_themes(&config, &paths, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{}", diagnostics.render());
    }

    #[test]
    fn theme_key_warnings_are_reported_once() {
        let dir = crate::test_support::TempDir::new("validate-theme-keys");
        let paths = dir.paths();
        let source = "[ui]\ntext-mutted = \"#010101\"\n";
        dir.write("config/themes/typo.toml", source);
        dir.write("config/elsewhere.toml", source);
        let mut config = CacharritoConfig::default();
        for (file, expected) in [("themes/typo.toml", 1), ("elsewhere.toml", 2)] {
            config.ui.theme = ThemeSelection::Path(std::path::PathBuf::from(file));
            let mut diagnostics = Diagnostics::default();
            validate_themes(&config, &paths, &mut diagnostics);
            assert!(!diagnostics.has_errors());
            assert_eq!(diagnostics.entries.len(), expected, "{file}");
        }
    }

    #[test]
    fn reports_unknown_actions() {
        let mut config = CacharritoConfig::default();
        config
            .keybindings
            .insert("ctrl+shift+k".into(), "explode".into());
        let mut diagnostics = Diagnostics::default();
        validate(&config, &mut diagnostics);
        assert!(
            diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("explode"))
        );
    }

    #[test]
    fn invalid_keybindings_do_not_hide_other_checks() {
        let mut config = CacharritoConfig::default();
        config
            .keybindings
            .insert("ctrl+shift+k".into(), "explode".into());
        config.font.size = 100.0;
        let mut diagnostics = Diagnostics::default();
        validate(&config, &mut diagnostics);
        assert!(diagnostics.has_errors());
        assert!(
            diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("explode"))
        );
        assert!(
            diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("font.size"))
        );
    }

    #[test]
    fn duplicate_chords_warn_without_errors() {
        let mut config = CacharritoConfig::default();
        config
            .keybindings
            .insert("ctrl+shift+t".into(), "new-tab".into());
        config
            .keybindings
            .insert("shift+ctrl+t".into(), "command-palette".into());
        let mut diagnostics = Diagnostics::default();
        validate(&config, &mut diagnostics);
        assert!(!diagnostics.has_errors(), "{}", diagnostics.render());
        assert!(
            diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("more than once"))
        );
    }

    #[test]
    fn notifications_parse_apply_and_validate() {
        let parsed = crate::schema::parse(
            std::path::Path::new("test.toml"),
            "schema-version = 1\n[notifications]\nenabled = true\nafter-seconds = 25\nsystem = true\n",
        )
        .expect("valid layer");
        assert!(
            parsed.diagnostics.is_empty(),
            "{}",
            parsed.diagnostics.render()
        );
        let mut config = CacharritoConfig::default();
        assert!(!config.notifications.enabled && !config.notifications.system);
        assert_eq!(config.notifications.after_seconds, 10);
        parsed.config.apply(&mut config);
        assert!(config.notifications.enabled && config.notifications.system);
        assert_eq!(config.notifications.after_seconds, 25);

        config.notifications.after_seconds = 0;
        let mut diagnostics = Diagnostics::default();
        validate(&config, &mut diagnostics);
        assert!(diagnostics.has_errors());
        assert!(
            diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("notifications.after-seconds"))
        );
        config.notifications.after_seconds = 7200;
        let mut diagnostics = Diagnostics::default();
        validate(&config, &mut diagnostics);
        assert!(diagnostics.has_errors());
    }

    #[test]
    fn accepts_the_defaults() {
        let mut diagnostics = Diagnostics::default();
        validate(&CacharritoConfig::default(), &mut diagnostics);
        assert!(diagnostics.is_empty(), "{}", diagnostics.render());
    }

    #[test]
    fn warns_about_unknown_theme_names() {
        let paths = ConfigPaths {
            config_dir: std::env::temp_dir().join("cacharrito-validate-none"),
            ..ConfigPaths::default()
        };
        let mut config = CacharritoConfig::default();
        config.ui.theme = ThemeSelection::Named("does-not-exist".into());
        let mut diagnostics = Diagnostics::default();
        validate_themes(&config, &paths, &mut diagnostics);
        assert!(
            diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("does-not-exist"))
        );
    }
}
