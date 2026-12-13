//! Maps Cacharrito's configuration and terminal theme onto Rune design tokens.
//!
//! Everything here is plain data computed once when the app starts: the ANSI palette
//! converted to Rune's linear-sRGB `Color`, the monospace `TextStyle` for the grid and the
//! chrome palette taken from `cacharrito-config`'s `[ui]` theme tokens.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};

use cacharrito_config::{CacharritoConfig, Rgb, TermTheme};
use cacharrito_core::Color as TermColor;
use rune::{Color, Family, TextStyle};

/// Rune colour for one terminal colour, resolved against `default` (the theme's foreground or
/// background).
pub fn resolve(color: TermColor, default: Color, ansi: &[Color; 16]) -> Color {
    match color {
        TermColor::Default => default,
        TermColor::Indexed(index) => indexed(index, ansi),
        TermColor::Rgb(r, g, b) => srgb(Rgb::new(r, g, b)),
    }
}

/// The xterm 256-colour palette: 16 ANSI entries, the 6×6×6 cube, then 24 greys.
pub fn indexed(index: u8, ansi: &[Color; 16]) -> Color {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match index {
        0..=15 => ansi[usize::from(index)],
        16..=231 => {
            let i = usize::from(index) - 16;
            let r = LEVELS[i / 36];
            let g = LEVELS[(i / 6) % 6];
            let b = LEVELS[i % 6];
            srgb(Rgb::new(r, g, b))
        }
        232..=255 => {
            let grey = 8 + (index - 232) * 10;
            srgb(Rgb::new(grey, grey, grey))
        }
    }
}

/// 8-bit sRGB to Rune's linear-sRGB `Color`.
pub fn srgb(rgb: Rgb) -> Color {
    Color {
        r: channel(rgb.r),
        g: channel(rgb.g),
        b: channel(rgb.b),
        a: 1.0,
    }
}

fn channel(value: u8) -> f32 {
    let c = f32::from(value) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Chrome colours from the theme's `[ui]` tokens.
#[derive(Clone, Copy, Debug)]
pub struct UiPalette {
    /// Chrome background; the terminal uses the terminal theme's own background.
    #[allow(dead_code)]
    pub background: Color,
    pub surface: Color,
    pub border: Color,
    pub text: Color,
    pub text_muted: Color,
    pub accent: Color,
}

/// Everything the view needs to paint one frame.
#[derive(Clone, Debug)]
pub struct Appearance {
    /// Changes whenever colours or font settings change, so row memos can key on it.
    pub revision: u64,
    pub font: TextStyle,
    /// The configured family list, owned so rebuilding never leaks a new copy.
    pub font_family: String,
    pub foreground: Color,
    pub background: Color,
    pub cursor: Color,
    /// Selection highlight; the selection overlay is a later round.
    #[allow(dead_code)]
    pub selection: Color,
    pub selection_text: Color,
    pub ansi: [Color; 16],
    /// The xterm 256-colour palette fully resolved; `ansi` is its first 16 entries.
    palette: [Color; 256],
    pub ui: UiPalette,
}

impl Appearance {
    pub fn from_config(config: &CacharritoConfig, theme: &TermTheme) -> Self {
        let ansi = std::array::from_fn(|i| srgb(theme.ansi[i]));
        // Resolve the whole xterm palette once: `indexed` does a `powf` per channel and is
        // otherwise recomputed per cell, per row and per frame.
        let palette = std::array::from_fn(|index| indexed(index as u8, &ansi));
        let foreground = srgb(theme.foreground);
        let background = srgb(theme.background);
        let family = font_family(config);
        let font = text_style(config, &family);

        let mut appearance = Self {
            // Filled below from the family the appearance itself owns.
            revision: 0,
            font,
            font_family: family,
            foreground,
            background,
            cursor: srgb(theme.cursor),
            selection: srgb(theme.selection),
            selection_text: srgb(theme.selection_text),
            ansi,
            palette,
            ui: UiPalette {
                background: srgb(theme.ui.background),
                surface: srgb(theme.ui.surface),
                border: srgb(theme.ui.border),
                text: srgb(theme.ui.text),
                text_muted: srgb(theme.ui.text_muted),
                accent: srgb(theme.ui.accent),
            },
        };
        appearance.revision = revision(config, theme, &appearance.font_family);
        appearance
    }

    pub fn fg(&self, colour: TermColor) -> Color {
        self.resolve(colour, self.foreground)
    }

    pub fn bg(&self, colour: TermColor) -> Color {
        self.resolve(colour, self.background)
    }

    pub fn term(&self, colour: TermColor) -> Color {
        self.resolve(colour, self.foreground)
    }

    /// Like [`resolve`], but indexed colours come from the precomputed palette.
    fn resolve(&self, colour: TermColor, default: Color) -> Color {
        match colour {
            TermColor::Indexed(index) => self.palette[usize::from(index)],
            other => resolve(other, default, &self.ansi),
        }
    }
}

/// Tolerance in points when comparing the advances of reference glyphs.
pub const ADVANCE_EPSILON: f32 = 0.05;

/// Platform monospace families, in preference order, tried when the configured family does
/// not resolve to a usable grid face.
///
/// The terminal grid only works with a fixed-pitch face. JetBrains Mono is the intended
/// terminal font but is not bundled or installed everywhere, so each platform names its own
/// monospace faces; `Family::SystemMono` (Cascadia Mono then Consolas on Windows, fontconfig
/// `monospace` on Linux, SF Mono on macOS) is the last resort.
const PLATFORM_MONO: &str = if cfg!(windows) {
    "Cascadia Mono, Consolas"
} else if cfg!(target_os = "macos") {
    "SF Mono, Menlo"
} else {
    "Noto Sans Mono, DejaVu Sans Mono"
};

/// Monospace grid style from `[font]`.
///
/// The configured family is resolved from the system; when it is missing or proportional
/// (for example JetBrains Mono is not installed), the style falls back to the platform's
/// monospace families and finally to `Family::SystemMono`, with a diagnostic. The grid is
/// never laid out with a proportional face if the host has any monospace font.
fn text_style(config: &CacharritoConfig, family: &str) -> TextStyle {
    let size = config.font.size.max(1.0);
    let line_height = (size * config.font.line_height.max(1.0)).max(size);
    let features = if config.font.ligatures {
        ""
    } else {
        // Terminal grids never want ligatures: a cell must stay one cell.
        "'liga' 0, 'calt' 0"
    };
    let base = TextStyle::new(size, 400.0)
        .lh(line_height)
        .features(features);

    let preferred = base.family(if family.is_empty() {
        Family::Mono
    } else {
        Family::Named(intern_family(family))
    });
    if is_grid_font(preferred) {
        return preferred;
    }

    let configured = config.font.family.trim();
    eprintln!(
        "cacharrito: font `{}` is not installed or not monospaced; using the platform monospace \
         font instead. Install JetBrains Mono for the intended terminal appearance.",
        if configured.is_empty() {
            "(default)"
        } else {
            configured
        }
    );
    let platform = base.family(Family::Named(PLATFORM_MONO));
    if is_grid_font(platform) {
        return platform;
    }
    base.family(Family::SystemMono)
}

/// Whether `style` resolves to a face that can drive the terminal grid: printable ASCII is
/// fixed-pitch and a wide glyph spans exactly two cells.
///
/// Checked once when the appearance is built, not per frame.
fn is_grid_font(style: TextStyle) -> bool {
    let Some((advances, _widest, fixed_pitch)) = rune::text::ascii_metrics(style) else {
        return false;
    };
    let Some(&cell) = advances.first() else {
        return false;
    };
    fixed_pitch
        && cell > 0.0
        && advances
            .iter()
            .all(|advance| (*advance - cell).abs() <= ADVANCE_EPSILON)
        && advances_agree(cell, cell, rune::text::advance("界", style))
}

/// Whether the reference advances form a two-column grid: 'M' and ' ' are one cell and a wide
/// glyph is exactly two.
pub fn advances_agree(m: f32, space: f32, wide: f32) -> bool {
    m > 0.0
        && (m - space).abs() <= ADVANCE_EPSILON
        && (wide - 2.0 * m).abs() <= 2.0 * ADVANCE_EPSILON
}

/// One cell's advance from the 'M' and ' ' references: the widest, so painted text never
/// overlaps its neighbours when a face is not perfectly fixed-pitch, and never below 1 pt.
pub fn cell_advance(m: f32, space: f32) -> f32 {
    m.max(space).max(1.0)
}

/// The requested family list (`"JetBrains Mono, Noto Sans Mono"`), or empty for the default.
fn font_family(config: &CacharritoConfig) -> String {
    let mut names: Vec<&str> = Vec::new();
    if !config.font.family.trim().is_empty() {
        names.push(config.font.family.trim());
    }
    for name in &config.font.fallback {
        if !name.trim().is_empty() {
            names.push(name.trim());
        }
    }
    names.join(", ")
}

/// `Family::Named` wants a `&'static str`. Intern the list so a rebuild with the same families
/// reuses the first allocation instead of leaking a new string every time.
fn intern_family(name: &str) -> &'static str {
    static FAMILIES: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut families = FAMILIES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(existing) = families.get(name) {
        return existing;
    }
    let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
    families.insert(name.to_owned(), leaked);
    leaked
}

/// Hash everything that affects drawing, including the chrome palette and the family list.
fn revision(config: &CacharritoConfig, theme: &TermTheme, family: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    theme.name.hash(&mut hasher);
    theme.mode.as_str().hash(&mut hasher);
    for colour in &theme.ansi {
        colour.hash(&mut hasher);
    }
    theme.foreground.hash(&mut hasher);
    theme.background.hash(&mut hasher);
    theme.cursor.hash(&mut hasher);
    theme.selection.hash(&mut hasher);
    theme.selection_text.hash(&mut hasher);
    theme.ui.background.hash(&mut hasher);
    theme.ui.surface.hash(&mut hasher);
    theme.ui.border.hash(&mut hasher);
    theme.ui.text.hash(&mut hasher);
    theme.ui.text_muted.hash(&mut hasher);
    theme.ui.accent.hash(&mut hasher);
    config.font.size.to_bits().hash(&mut hasher);
    config.font.line_height.to_bits().hash(&mut hasher);
    config.font.family.hash(&mut hasher);
    config.font.fallback.hash(&mut hasher);
    config.font.ligatures.hash(&mut hasher);
    family.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precomputed_palette_matches_the_indexed_function() {
        let appearance =
            Appearance::from_config(&CacharritoConfig::default(), &TermTheme::default());
        for index in 0..=255u8 {
            assert_eq!(
                appearance.palette[usize::from(index)],
                indexed(index, &appearance.ansi),
                "index {index}"
            );
        }
    }

    #[test]
    fn accessors_agree_with_the_free_resolver() {
        let appearance =
            Appearance::from_config(&CacharritoConfig::default(), &TermTheme::default());
        for colour in [
            TermColor::Default,
            TermColor::Indexed(9),
            TermColor::Indexed(200),
            TermColor::Rgb(1, 2, 3),
        ] {
            assert_eq!(
                appearance.fg(colour),
                resolve(colour, appearance.foreground, &appearance.ansi)
            );
            assert_eq!(
                appearance.bg(colour),
                resolve(colour, appearance.background, &appearance.ansi)
            );
            assert_eq!(
                appearance.term(colour),
                resolve(colour, appearance.foreground, &appearance.ansi)
            );
        }
    }

    #[test]
    fn advances_agree_only_for_a_two_column_grid() {
        assert!(advances_agree(7.0, 7.0, 14.0));
        assert!(!advances_agree(10.388, 3.234, 11.5)); // proportional sans
        assert!(!advances_agree(7.0, 7.0, 11.5)); // wide glyph short of two cells
        assert!(!advances_agree(7.0, 7.0, 15.0)); // wide glyph past two cells
        assert!(!advances_agree(0.0, 0.0, 0.0));
    }

    #[test]
    fn cell_advance_is_never_narrower_than_a_reference() {
        assert_eq!(cell_advance(7.0, 7.0), 7.0);
        assert_eq!(cell_advance(10.388, 3.234), 10.388);
        assert_eq!(cell_advance(3.234, 10.388), 10.388);
        assert_eq!(cell_advance(0.0, 0.0), 1.0);
    }

    #[test]
    fn system_mono_is_fixed_pitch() {
        let style = TextStyle::new(11.5, 400.0).family(Family::SystemMono);
        let m = rune::text::advance("M", style);
        assert!(m > 1.0);
        assert!((m - rune::text::advance(" ", style)).abs() <= ADVANCE_EPSILON);
    }

    #[test]
    fn missing_configured_family_falls_back_to_platform_mono() {
        let mut config = CacharritoConfig::default();
        config.font.family = String::from("Cacharrito No Such Font 12345");
        let style = text_style(&config, &font_family(&config));
        assert!(
            matches!(
                style.family,
                Family::Named(PLATFORM_MONO) | Family::SystemMono
            ),
            "unexpected fallback family: {:?}",
            style.family
        );
    }

    #[test]
    fn revision_covers_chrome_colours_and_cursor() {
        let config = CacharritoConfig::default();
        let base = TermTheme::default();
        let mut changed = base.clone();
        changed.ui.accent = Rgb::new(1, 2, 3);
        let mut moved = base.clone();
        moved.cursor = Rgb::new(9, 8, 7);

        let original = Appearance::from_config(&config, &base).revision;
        assert_ne!(
            Appearance::from_config(&config, &changed).revision,
            original,
            "a [ui] colour must invalidate row memos"
        );
        assert_ne!(
            Appearance::from_config(&config, &moved).revision,
            original,
            "the cursor colour must invalidate the cursor memo"
        );
    }

    #[test]
    fn reusing_a_family_name_reuses_the_interned_string() {
        let first = intern_family("Cacharrito Intern Test Family");
        let second = intern_family("Cacharrito Intern Test Family");
        assert!(std::ptr::eq(first, second));
    }

    #[test]
    fn appearance_owns_the_family_list() {
        let mut config = CacharritoConfig::default();
        config.font.family = String::from("Cacharrito Owned Family");
        let appearance = Appearance::from_config(&config, &TermTheme::default());
        assert_eq!(appearance.font_family, "Cacharrito Owned Family");
    }
}
