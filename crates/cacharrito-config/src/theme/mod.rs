//! Alacritty-compatible themes plus Cacharrito `[ui]` tokens.
//!
//! A theme file may be a plain Alacritty `[colors.*]` file: missing `[ui]` tokens are derived
//! from background/foreground/accent, so the existing Alacritty theme corpus works unchanged.
//! `mode`, `name` and `schema-version` are optional Cacharrito additions.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use serde::Deserialize;

use crate::diagnostics::{Diagnostic, DiagnosticKind, Diagnostics};
use crate::{ConfigPaths, ThemeSelection};

/// Bundled themes, embedded so a fresh install has a working dark and light pair.
pub const BUNDLED_THEMES: &[(&str, &str)] = &[
    (
        "cacharrito-ember-dark",
        include_str!("../../../../assets/themes/cacharrito-ember-dark.toml"),
    ),
    (
        "cacharrito-ember-light",
        include_str!("../../../../assets/themes/cacharrito-ember-light.toml"),
    ),
    (
        "cacharrito-dark",
        include_str!("../../../../assets/themes/cacharrito-dark.toml"),
    ),
];

/// An 8-bit sRGB color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Parse `#rgb`, `#rrggbb`, `0xrrggbb` or one of the eight basic color names.
    pub fn parse(text: &str) -> Result<Self, ColorError> {
        let value = text.trim();
        let named = match value.to_ascii_lowercase().as_str() {
            "black" => Some(Self::new(0x00, 0x00, 0x00)),
            "red" => Some(Self::new(0xff, 0x00, 0x00)),
            "green" => Some(Self::new(0x00, 0xff, 0x00)),
            "yellow" => Some(Self::new(0xff, 0xff, 0x00)),
            "blue" => Some(Self::new(0x00, 0x00, 0xff)),
            "magenta" => Some(Self::new(0xff, 0x00, 0xff)),
            "cyan" => Some(Self::new(0x00, 0xff, 0xff)),
            "white" => Some(Self::new(0xff, 0xff, 0xff)),
            _ => None,
        };
        if let Some(color) = named {
            return Ok(color);
        }
        let hex = value
            .strip_prefix('#')
            .or_else(|| value.strip_prefix("0x"))
            .or_else(|| value.strip_prefix("0X"))
            .ok_or_else(|| ColorError::new(text))?;
        let digits: Vec<u8> = hex
            .chars()
            .map(|character| character.to_digit(16).map(|digit| digit as u8))
            .collect::<Option<_>>()
            .ok_or_else(|| ColorError::new(text))?;
        match digits.as_slice() {
            [r, g, b] => Ok(Self::new(r * 17, g * 17, b * 17)),
            [r1, r2, g1, g2, b1, b2] => Ok(Self::new(r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2)),
            _ => Err(ColorError::new(text)),
        }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Linear interpolation in sRGB space (`t` clamped to 0..=1).
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Self::new(
            lerp(self.r, other.r),
            lerp(self.g, other.g),
            lerp(self.b, other.b),
        )
    }

    pub fn lighten(self, amount: f32) -> Self {
        self.mix(Self::new(255, 255, 255), amount)
    }

    pub fn darken(self, amount: f32) -> Self {
        self.mix(Self::new(0, 0, 0), amount)
    }

    /// WCAG relative luminance.
    pub fn luminance(self) -> f32 {
        fn channel(value: u8) -> f32 {
            let value = f32::from(value) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// WCAG contrast ratio (1..=21).
    pub fn contrast(self, other: Self) -> f32 {
        let (lighter, darker) = if self.luminance() >= other.luminance() {
            (self.luminance(), other.luminance())
        } else {
            (other.luminance(), self.luminance())
        };
        (lighter + 0.05) / (darker + 0.05)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl FromStr for Rgb {
    type Err = ColorError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

/// Why a color string is not valid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorError {
    pub value: String,
}

impl ColorError {
    fn new(value: &str) -> Self {
        Self {
            value: value.to_owned(),
        }
    }
}

impl fmt::Display for ColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid color `{}` (expected #rgb, #rrggbb, 0xrrggbb or a basic name)",
            self.value
        )
    }
}

impl std::error::Error for ColorError {}

/// Whether a theme is meant for a dark or light desktop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }
}

/// UI chrome colors derived from the terminal palette when a theme does not set them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UiColors {
    pub background: Rgb,
    pub surface: Rgb,
    pub surface_hover: Rgb,
    pub border: Rgb,
    pub text: Rgb,
    pub text_muted: Rgb,
    pub accent: Rgb,
}

/// Colors used to draw the terminal surface and chrome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TermTheme {
    pub name: String,
    pub mode: ThemeMode,
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    pub selection_text: Rgb,
    /// ANSI palette, indexes 0-15.
    pub ansi: [Rgb; 16],
    pub ui: UiColors,
}

impl Default for TermTheme {
    fn default() -> Self {
        // Ember Dark, the same values as the bundled file.
        Self {
            name: String::from("Ember Dark"),
            mode: ThemeMode::Dark,
            foreground: Rgb::new(0xef, 0xe7, 0xdb),
            background: Rgb::new(0x16, 0x13, 0x0f),
            cursor: Rgb::new(0xe8, 0x6a, 0x33),
            selection: Rgb::new(0x3a, 0x31, 0x28),
            selection_text: Rgb::new(0xff, 0xf8, 0xee),
            ansi: [
                Rgb::new(0x1c, 0x19, 0x16),
                Rgb::new(0xe0, 0x5a, 0x47),
                Rgb::new(0x8a, 0xa6, 0x5a),
                Rgb::new(0xd9, 0xa4, 0x41),
                Rgb::new(0x6f, 0x9c, 0xc4),
                Rgb::new(0xb0, 0x7a, 0xa8),
                Rgb::new(0x64, 0xa8, 0xa0),
                Rgb::new(0xd8, 0xcf, 0xc2),
                Rgb::new(0x4a, 0x42, 0x3a),
                Rgb::new(0xf0, 0x7a, 0x66),
                Rgb::new(0xa6, 0xc4, 0x73),
                Rgb::new(0xec, 0xc3, 0x65),
                Rgb::new(0x8f, 0xb8, 0xdd),
                Rgb::new(0xc9, 0x9a, 0xc1),
                Rgb::new(0x83, 0xc7, 0xbf),
                Rgb::new(0xf5, 0xed, 0xe2),
            ],
            ui: UiColors {
                background: Rgb::new(0x16, 0x13, 0x0f),
                surface: Rgb::new(0x1e, 0x1a, 0x15),
                surface_hover: Rgb::new(0x28, 0x23, 0x1c),
                border: Rgb::new(0x33, 0x2c, 0x24),
                text: Rgb::new(0xef, 0xe7, 0xdb),
                text_muted: Rgb::new(0xa8, 0x9c, 0x8c),
                accent: Rgb::new(0xe8, 0x6a, 0x33),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// File format
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct ThemeFile {
    schema_version: Option<u32>,
    name: Option<String>,
    mode: Option<String>,
    ui: RawUi,
    colors: RawColors,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawUi {
    background: Option<String>,
    surface: Option<String>,
    surface_hover: Option<String>,
    border: Option<String>,
    text: Option<String>,
    text_muted: Option<String>,
    accent: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawColors {
    primary: RawPrimary,
    cursor: RawCursor,
    selection: RawSelection,
    normal: RawAnsi,
    bright: RawAnsi,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawPrimary {
    background: Option<String>,
    foreground: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawCursor {
    text: Option<String>,
    cursor: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawSelection {
    text: Option<String>,
    background: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawAnsi {
    black: Option<String>,
    red: Option<String>,
    green: Option<String>,
    yellow: Option<String>,
    blue: Option<String>,
    magenta: Option<String>,
    cyan: Option<String>,
    white: Option<String>,
}

impl RawAnsi {
    fn as_array(&self) -> [&Option<String>; 8] {
        [
            &self.black,
            &self.red,
            &self.green,
            &self.yellow,
            &self.blue,
            &self.magenta,
            &self.cyan,
            &self.white,
        ]
    }
}

/// Why a theme could not be loaded.
#[derive(Debug)]
pub enum ThemeError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Parse {
        path: PathBuf,
        message: String,
        line: Option<usize>,
        column: Option<usize>,
    },
    Color {
        path: PathBuf,
        key: String,
        value: String,
    },
    UnknownTheme(String),
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "cannot read theme {}: {source}", path.display())
            }
            Self::Parse {
                path,
                message,
                line,
                column,
            } => match (line, column) {
                (Some(line), Some(column)) => {
                    write!(f, "{}:{line}:{column}: {message}", path.display())
                }
                _ => write!(f, "{}: {message}", path.display()),
            },
            Self::Color { path, key, value } => {
                write!(f, "{}: invalid color `{value}` for `{key}`", path.display())
            }
            Self::UnknownTheme(name) => write!(f, "unknown theme `{name}`"),
        }
    }
}

impl std::error::Error for ThemeError {}

/// Parse one theme document. `path` is only used for diagnostics (pass a label otherwise).
pub fn parse_theme(
    name_hint: &str,
    source: &str,
    path: Option<&Path>,
) -> Result<TermTheme, ThemeError> {
    let label = path
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(name_hint));
    let file: ThemeFile = toml::from_str(source).map_err(|error| {
        let (line, column) = error
            .span()
            .map(|span| {
                let location = crate::SourceLocation::from_offset(&label, source, span.start);
                (Some(location.line), Some(location.column))
            })
            .unwrap_or((None, None));
        ThemeError::Parse {
            path: label.clone(),
            message: error.message().to_owned(),
            line,
            column,
        }
    })?;

    let color = |key: &str, value: &Option<String>, fallback: Rgb| -> Result<Rgb, ThemeError> {
        match value {
            Some(text) => Rgb::parse(text).map_err(|_| ThemeError::Color {
                path: label.clone(),
                key: key.to_owned(),
                value: text.clone(),
            }),
            None => Ok(fallback),
        }
    };
    let defaults = TermTheme::default();
    let foreground = color(
        "colors.primary.foreground",
        &file.colors.primary.foreground,
        defaults.foreground,
    )?;
    let background = color(
        "colors.primary.background",
        &file.colors.primary.background,
        defaults.background,
    )?;
    let cursor = resolve_special(
        &label,
        "colors.cursor.cursor",
        &file.colors.cursor.cursor,
        foreground,
        background,
        defaults.cursor,
    )?;
    let selection = resolve_special(
        &label,
        "colors.selection.background",
        &file.colors.selection.background,
        foreground,
        background,
        defaults.selection,
    )?;

    let mut ansi = defaults.ansi;
    for (index, value) in file.colors.normal.as_array().into_iter().enumerate() {
        ansi[index] = color(&format!("colors.normal.{index}"), value, ansi[index])?;
    }
    for (index, value) in file.colors.bright.as_array().into_iter().enumerate() {
        ansi[index + 8] = color(&format!("colors.bright.{index}"), value, ansi[index + 8])?;
    }

    let ui_defaults = derive_ui(background, foreground, cursor);
    let ui = UiColors {
        background: color("ui.background", &file.ui.background, ui_defaults.background)?,
        surface: color("ui.surface", &file.ui.surface, ui_defaults.surface)?,
        surface_hover: color(
            "ui.surface-hover",
            &file.ui.surface_hover,
            ui_defaults.surface_hover,
        )?,
        border: color("ui.border", &file.ui.border, ui_defaults.border)?,
        text: color("ui.text", &file.ui.text, ui_defaults.text)?,
        text_muted: color("ui.text-muted", &file.ui.text_muted, ui_defaults.text_muted)?,
        accent: color("ui.accent", &file.ui.accent, ui_defaults.accent)?,
    };

    let mode = file
        .mode
        .as_deref()
        .and_then(ThemeMode::parse)
        .unwrap_or_else(|| {
            if background.luminance() < 0.5 {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            }
        });

    Ok(TermTheme {
        name: file.name.unwrap_or_else(|| name_hint.to_owned()),
        mode,
        foreground,
        background,
        cursor,
        selection,
        selection_text: resolve_special(
            &label,
            "colors.selection.text",
            &file.colors.selection.text,
            foreground,
            background,
            if foreground.contrast(selection) >= background.contrast(selection) {
                foreground
            } else {
                background
            },
        )?,
        ansi,
        ui,
    })
}

fn resolve_special(
    label: &Path,
    key: &str,
    value: &Option<String>,
    foreground: Rgb,
    background: Rgb,
    fallback: Rgb,
) -> Result<Rgb, ThemeError> {
    match value.as_deref() {
        Some("CellForeground") => Ok(foreground),
        Some("CellBackground") => Ok(background),
        Some(text) => Rgb::parse(text).map_err(|_| ThemeError::Color {
            path: label.to_path_buf(),
            key: key.to_owned(),
            value: text.to_owned(),
        }),
        None => Ok(fallback),
    }
}

/// Derive UI chrome tokens from the terminal palette.
pub fn derive_ui(background: Rgb, foreground: Rgb, accent: Rgb) -> UiColors {
    let dark = background.luminance() < 0.5;
    let surface = if dark {
        background.lighten(0.05)
    } else {
        background.darken(0.04)
    };
    let surface_hover = if dark {
        background.lighten(0.09)
    } else {
        background.darken(0.08)
    };
    let border = if dark {
        background.lighten(0.14)
    } else {
        background.darken(0.14)
    };
    UiColors {
        background,
        surface,
        surface_hover,
        border,
        text: foreground,
        text_muted: foreground.mix(background, 0.45),
        accent,
    }
}

/// How long a file timestamp must be in the past before it can key the theme cache.
///
/// Filesystem timestamps can be coarse: a same-size write inside one timestamp tick keeps
/// both mtime and length. The watcher applies the same rule before trusting a timestamp, so
/// until one is settled the file is read and parsed as before.
const TIMESTAMP_TRUST_AFTER: Duration = Duration::from_secs(2);

fn timestamp_is_settled(modified: SystemTime) -> bool {
    SystemTime::now()
        .duration_since(modified)
        .is_ok_and(|age| age > TIMESTAMP_TRUST_AFTER)
}

/// A parsed theme file plus the metadata that proves it is still current.
#[derive(Clone)]
struct CachedTheme {
    modified: SystemTime,
    len: u64,
    theme: TermTheme,
}

/// Upper bound on cached theme files. It is far above a real theme directory; when it is
/// reached the map is dropped wholesale instead of growing without bound.
const THEME_CACHE_LIMIT: usize = 512;

fn theme_cache() -> &'static Mutex<BTreeMap<PathBuf, CachedTheme>> {
    static CACHE: OnceLock<Mutex<BTreeMap<PathBuf, CachedTheme>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn cached_theme(path: &Path, modified: SystemTime, len: u64) -> Option<TermTheme> {
    let cache = theme_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    cache
        .get(path)
        .filter(|entry| entry.modified == modified && entry.len == len)
        .map(|entry| entry.theme.clone())
}

fn cache_theme(path: &Path, modified: SystemTime, len: u64, theme: &TermTheme) {
    let mut cache = theme_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if cache.len() >= THEME_CACHE_LIMIT && !cache.contains_key(path) {
        cache.clear();
    }
    cache.insert(
        path.to_path_buf(),
        CachedTheme {
            modified,
            len,
            theme: theme.clone(),
        },
    );
}

/// Load a theme from a file.
///
/// Parsed themes are cached by path, mtime and length: the repeated scans of one startup or
/// reload (validation, UI resolution, watcher) parse each unchanged file once. A file whose
/// timestamp is not settled yet is always re-read, so an edit is never masked by a coarse
/// timestamp; a changed mtime or length invalidates the entry.
pub fn load_theme(path: &Path) -> Result<TermTheme, ThemeError> {
    let cache_key = std::fs::metadata(path).ok().and_then(|metadata| {
        metadata
            .modified()
            .ok()
            .filter(|modified| timestamp_is_settled(*modified))
            .map(|modified| (modified, metadata.len()))
    });
    if let Some((modified, len)) = cache_key
        && let Some(theme) = cached_theme(path, modified, len)
    {
        return Ok(theme);
    }
    let source = std::fs::read_to_string(path).map_err(|source| ThemeError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let hint = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("theme");
    let theme = parse_theme(hint, &source, Some(path))?;
    if let Some((modified, len)) = cache_key {
        cache_theme(path, modified, len, &theme);
    }
    Ok(theme)
}

/// Serialize a theme back to TOML (used by the Settings UI and round-trip tests).
pub fn theme_to_toml(theme: &TermTheme) -> String {
    fn color(value: Rgb) -> toml_edit::Value {
        toml_edit::Value::from(value.to_hex())
    }
    fn table(entries: &[(&str, Rgb)]) -> toml_edit::Item {
        let mut table = toml_edit::Table::new();
        for (key, value) in entries {
            table[*key] = toml_edit::value(color(*value));
        }
        toml_edit::Item::Table(table)
    }

    let mut document = toml_edit::DocumentMut::new();
    document["schema-version"] = toml_edit::value(i64::from(crate::SCHEMA_VERSION));
    document["name"] = toml_edit::value(theme.name.as_str());
    document["mode"] = toml_edit::value(theme.mode.as_str());

    document["ui"] = table(&[
        ("background", theme.ui.background),
        ("surface", theme.ui.surface),
        ("surface-hover", theme.ui.surface_hover),
        ("border", theme.ui.border),
        ("text", theme.ui.text),
        ("text-muted", theme.ui.text_muted),
        ("accent", theme.ui.accent),
    ]);

    let mut colors = toml_edit::Table::new();
    let mut primary = toml_edit::Table::new();
    primary["background"] = toml_edit::value(color(theme.background));
    primary["foreground"] = toml_edit::value(color(theme.foreground));
    colors["primary"] = toml_edit::Item::Table(primary);
    let mut cursor = toml_edit::Table::new();
    cursor["cursor"] = toml_edit::value(color(theme.cursor));
    cursor["text"] = toml_edit::value(color(theme.background));
    colors["cursor"] = toml_edit::Item::Table(cursor);
    let mut selection = toml_edit::Table::new();
    selection["background"] = toml_edit::value(color(theme.selection));
    selection["text"] = toml_edit::value(color(theme.selection_text));
    colors["selection"] = toml_edit::Item::Table(selection);
    let names = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    let mut normal = toml_edit::Table::new();
    let mut bright = toml_edit::Table::new();
    for (index, name) in names.iter().enumerate() {
        normal[*name] = toml_edit::value(color(theme.ansi[index]));
        bright[*name] = toml_edit::value(color(theme.ansi[index + 8]));
    }
    colors["normal"] = toml_edit::Item::Table(normal);
    colors["bright"] = toml_edit::Item::Table(bright);
    document["colors"] = toml_edit::Item::Table(colors);

    document.to_string()
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// Theme search directories in precedence order, with duplicates removed.
fn unique_search_dirs(paths: &ConfigPaths) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    paths
        .theme_search_dirs()
        .into_iter()
        .filter(|dir| seen.insert(dir.clone()))
        .collect()
}

/// Named themes: bundled first, then XDG data dirs, then the user's config dir.
#[derive(Clone, Debug, Default)]
pub struct ThemeRegistry {
    themes: BTreeMap<String, TermTheme>,
    diagnostics: Diagnostics,
    /// Base for relative `ThemeSelection::Path` entries: the configuration directory.
    config_dir: PathBuf,
}

/// The embedded themes parsed once: they are compile-time constants, so re-parsing them on
/// every scan is pure waste (they used to be ~70 % of a bundled-only scan).
fn bundled_registry() -> &'static ThemeRegistry {
    static BUNDLED: OnceLock<ThemeRegistry> = OnceLock::new();
    BUNDLED.get_or_init(|| {
        let mut registry = ThemeRegistry::default();
        for (name, source) in BUNDLED_THEMES {
            match parse_theme(name, source, None) {
                Ok(theme) => {
                    registry.themes.insert((*name).to_owned(), theme);
                }
                Err(error) => registry.diagnostics.push(Diagnostic::error(
                    DiagnosticKind::Semantic,
                    format!("bundled theme `{name}` is invalid: {error}"),
                )),
            }
        }
        registry
    })
}

impl ThemeRegistry {
    /// Only the embedded themes.
    pub fn bundled() -> Self {
        bundled_registry().clone()
    }

    /// Embedded themes plus every `*.toml` under the theme search dirs (user last, so it wins).
    ///
    /// Search directories are deduplicated: a directory listed twice (for example the user
    /// theme dir also present in `XDG_DATA_DIRS`) is scanned once, so its diagnostics are not
    /// repeated and precedence stays deterministic.
    pub fn discover(paths: &ConfigPaths) -> Self {
        let mut registry = Self::bundled();
        registry.config_dir = paths.config_dir.clone();
        for dir in unique_search_dirs(paths).iter().rev() {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            let mut files: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|extension| extension == "toml")
                })
                .collect();
            files.sort();
            for file in files {
                let Some(name) = file.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                match load_theme(&file) {
                    Ok(theme) => {
                        registry.themes.insert(name.to_owned(), theme);
                    }
                    Err(error) => registry.diagnostics.push(Diagnostic::warning(
                        DiagnosticKind::Semantic,
                        format!("ignoring theme {}: {error}", file.display()),
                    )),
                }
            }
        }
        registry
    }

    pub fn get(&self, name: &str) -> Option<&TermTheme> {
        self.themes.get(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.themes.keys().map(String::as_str)
    }

    pub fn diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    /// Resolve `auto` (portal mode), a named theme or a theme file path.
    ///
    /// Relative file paths resolve against the configuration directory the registry was
    /// discovered from, never against the process working directory.
    pub fn resolve(
        &self,
        selection: &ThemeSelection,
        mode: ThemeMode,
        dark_name: &str,
        light_name: &str,
    ) -> Result<TermTheme, ThemeError> {
        match selection {
            ThemeSelection::Auto => {
                let name = match mode {
                    ThemeMode::Dark => dark_name,
                    ThemeMode::Light => light_name,
                };
                self.get(name)
                    .cloned()
                    .ok_or_else(|| ThemeError::UnknownTheme(name.to_owned()))
            }
            ThemeSelection::Named(name) => self
                .get(name)
                .cloned()
                .ok_or_else(|| ThemeError::UnknownTheme(name.clone())),
            ThemeSelection::Path(path) => {
                load_theme(&crate::resolve_theme_path(path, &self.config_dir))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALACRITTY: &str = include_str!("../../../../assets/themes/alacritty-example.toml");

    #[test]
    fn parses_hex_forms_and_names() {
        assert_eq!("#123".parse::<Rgb>().unwrap(), Rgb::new(0x11, 0x22, 0x33));
        assert_eq!(
            "#112233".parse::<Rgb>().unwrap(),
            Rgb::new(0x11, 0x22, 0x33)
        );
        assert_eq!(
            "0x112233".parse::<Rgb>().unwrap(),
            Rgb::new(0x11, 0x22, 0x33)
        );
        assert_eq!("red".parse::<Rgb>().unwrap(), Rgb::new(255, 0, 0));
        assert!("#12".parse::<Rgb>().is_err());
        assert!("nope".parse::<Rgb>().is_err());
    }

    #[test]
    fn alacritty_theme_loads_unchanged() {
        let theme = parse_theme("alacritty-example", ALACRITTY, None).expect("loads");
        assert_eq!(theme.background, Rgb::new(0x1e, 0x1e, 0x2e));
        assert_eq!(theme.foreground, Rgb::new(0xcd, 0xd6, 0xf4));
        assert_eq!(theme.ansi[1], Rgb::new(0xf3, 0x8b, 0xa8));
        assert_eq!(theme.ansi[9], Rgb::new(0xf3, 0x8b, 0xa8));
        // [ui] is derived, not required in the file.
        assert_eq!(theme.ui.background, theme.background);
        assert_eq!(theme.ui.text, theme.foreground);
        assert_ne!(theme.ui.surface, theme.ui.background);
        assert_eq!(theme.mode, ThemeMode::Dark);
    }

    #[test]
    fn theme_round_trips_through_toml_edit() {
        let original = parse_theme("cacharrito-ember-dark", BUNDLED_THEMES[0].1, None).unwrap();
        let serialized = theme_to_toml(&original);
        assert!(serialized.contains("[colors.primary]"));
        let reparsed = parse_theme("cacharrito-ember-dark", &serialized, None).unwrap();
        assert_eq!(original, reparsed);
    }

    #[test]
    fn bundled_themes_are_valid_and_contrast_safe() {
        let registry = ThemeRegistry::bundled();
        assert!(
            registry.diagnostics().is_empty(),
            "{}",
            registry.diagnostics().render()
        );
        assert_eq!(registry.names().count(), BUNDLED_THEMES.len());
        for name in registry.names() {
            let theme = registry.get(name).unwrap();
            assert!(
                theme.selection_text.contrast(theme.selection) >= 4.5,
                "{name} selection contrast"
            );
            assert!(
                theme.ui.text.contrast(theme.ui.background) >= 4.5,
                "{name} contrast"
            );
            assert!(
                theme.foreground.contrast(theme.background) >= 4.5,
                "{name} terminal contrast"
            );
        }
    }

    #[test]
    fn resolves_auto_and_named_and_path() {
        let registry = ThemeRegistry::bundled();
        let dark = registry
            .resolve(
                &ThemeSelection::Auto,
                ThemeMode::Dark,
                "cacharrito-ember-dark",
                "cacharrito-ember-light",
            )
            .unwrap();
        assert_eq!(dark.mode, ThemeMode::Dark);
        let light = registry
            .resolve(
                &ThemeSelection::Auto,
                ThemeMode::Light,
                "cacharrito-ember-dark",
                "cacharrito-ember-light",
            )
            .unwrap();
        assert_eq!(light.mode, ThemeMode::Light);
        assert!(matches!(
            registry.resolve(
                &ThemeSelection::Named("missing".into()),
                ThemeMode::Dark,
                "a",
                "b"
            ),
            Err(ThemeError::UnknownTheme(_))
        ));
        let path = std::env::temp_dir().join("cacharrito-theme-resolve-test.toml");
        std::fs::write(&path, ALACRITTY).unwrap();
        let loaded = registry
            .resolve(
                &ThemeSelection::Path(path.clone()),
                ThemeMode::Dark,
                "a",
                "b",
            )
            .unwrap();
        assert_eq!(loaded.background, Rgb::new(0x1e, 0x1e, 0x2e));
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn relative_theme_paths_resolve_against_the_config_dir() {
        let dir = crate::test_support::TempDir::new("theme-relative");
        let paths = dir.paths();
        dir.write(
            "config/themes/relative.toml",
            "[colors.primary]\nbackground = \"#030303\"\n",
        );
        let registry = ThemeRegistry::discover(&paths);
        let theme = registry
            .resolve(
                &ThemeSelection::Path(PathBuf::from("themes/relative.toml")),
                ThemeMode::Dark,
                "a",
                "b",
            )
            .unwrap();
        assert_eq!(theme.background, Rgb::new(0x03, 0x03, 0x03));
    }

    #[test]
    fn user_themes_shadow_data_themes_with_the_same_name() {
        let dir = crate::test_support::TempDir::new("theme-precedence");
        let mut paths = dir.paths();
        paths
            .data_theme_dirs
            .push(paths.config_dir.join("data-themes"));
        dir.write(
            "config/data-themes/dup.toml",
            "[colors.primary]\nbackground = \"#010101\"\n",
        );
        dir.write(
            "config/themes/dup.toml",
            "[colors.primary]\nbackground = \"#020202\"\n",
        );
        let registry = ThemeRegistry::discover(&paths);
        assert_eq!(
            registry.get("dup").map(|theme| theme.background),
            Some(Rgb::new(0x02, 0x02, 0x02))
        );
    }

    #[test]
    fn duplicate_search_dirs_are_scanned_once() {
        let dir = crate::test_support::TempDir::new("theme-dedupe");
        let mut paths = dir.paths();
        dir.write("config/themes/broken.toml", "not = [valid");
        paths.data_theme_dirs.push(paths.themes_dir.clone());
        let registry = ThemeRegistry::discover(&paths);
        let warnings = registry
            .diagnostics()
            .entries
            .iter()
            .filter(|diagnostic| diagnostic.message.contains("broken.toml"))
            .count();
        assert_eq!(warnings, 1);
    }

    #[test]
    fn cached_themes_are_keyed_by_timestamp_and_length() {
        let path = Path::new("theme-cache-unit.toml");
        let theme = TermTheme::default();
        let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(1);
        cache_theme(path, modified, 10, &theme);
        assert!(cached_theme(path, modified, 10).is_some());
        // A different length or timestamp can mean different content: never reuse it.
        assert!(cached_theme(path, modified, 11).is_none());
        assert!(cached_theme(path, modified + Duration::from_secs(1), 10).is_none());
    }

    #[test]
    fn freshly_written_themes_are_never_served_from_the_cache() {
        let dir = crate::test_support::TempDir::new("theme-cache");
        let path = dir.write(
            "config/themes/edited.toml",
            "[colors.primary]\nbackground = \"#010101\"\n",
        );
        assert_eq!(
            load_theme(&path).unwrap().background,
            Rgb::new(0x01, 0x01, 0x01)
        );
        // Same length, rewritten immediately: a fresh timestamp is not trusted, so it re-reads.
        std::fs::write(&path, "[colors.primary]\nbackground = \"#020202\"\n").unwrap();
        assert_eq!(
            load_theme(&path).unwrap().background,
            Rgb::new(0x02, 0x02, 0x02)
        );
    }

    #[test]
    fn invalid_color_reports_key_and_file() {
        let error = parse_theme(
            "broken",
            "[colors.primary]\nbackground = \"#zzz\"\n",
            Some(Path::new("broken.toml")),
        )
        .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("broken.toml"));
        assert!(message.contains("colors.primary.background"));
    }
}
