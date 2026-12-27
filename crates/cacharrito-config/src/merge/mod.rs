//! Layered merge semantics: tables merge recursively, scalars and arrays are replaced by the
//! later layer, and keybindings merge by chord (docs/architecture/02-config-i18n-desktop.md).

use std::collections::BTreeMap;

use crate::schema::{
    FontSection, GeneralSection, NotificationsSection, PaddingSection, PartialConfig, UiSection,
    WindowSection,
};

impl PartialConfig {
    /// Merge a higher-precedence layer into this one.
    pub fn merge(&mut self, later: PartialConfig) {
        merge_option(&mut self.schema_version, later.schema_version);
        merge_section(&mut self.general, later.general, GeneralSection::merge);
        merge_section(&mut self.window, later.window, WindowSection::merge);
        merge_section(&mut self.font, later.font, FontSection::merge);
        merge_section(&mut self.ui, later.ui, UiSection::merge);
        merge_section(
            &mut self.notifications,
            later.notifications,
            NotificationsSection::merge,
        );
        if let Some(keybindings) = later.keybindings {
            self.keybindings
                .get_or_insert_with(BTreeMap::new)
                .extend(keybindings);
        }
    }
}

impl GeneralSection {
    fn merge(&mut self, later: Self) {
        // Arrays are replaced, never appended: a later `include` list wins whole.
        merge_option(&mut self.include, later.include);
        merge_option(&mut self.live_reload, later.live_reload);
        merge_option(&mut self.shell, later.shell);
        merge_option(&mut self.powershell_cwd, later.powershell_cwd);
        merge_option(&mut self.cmd_cwd, later.cmd_cwd);
        merge_option(&mut self.working_directory, later.working_directory);
        merge_option(&mut self.confirm_close, later.confirm_close);
        merge_option(&mut self.scrollback, later.scrollback);
    }
}

impl WindowSection {
    fn merge(&mut self, later: Self) {
        merge_section(&mut self.padding, later.padding, PaddingSection::merge);
        merge_option(&mut self.opacity, later.opacity);
        merge_option(&mut self.decorations, later.decorations);
        merge_option(&mut self.startup_mode, later.startup_mode);
    }
}

impl PaddingSection {
    fn merge(&mut self, later: Self) {
        merge_option(&mut self.x, later.x);
        merge_option(&mut self.y, later.y);
    }
}

impl FontSection {
    fn merge(&mut self, later: Self) {
        merge_option(&mut self.family, later.family);
        merge_option(&mut self.size, later.size);
        merge_option(&mut self.line_height, later.line_height);
        merge_option(&mut self.ligatures, later.ligatures);
        merge_option(&mut self.fallback, later.fallback);
    }
}

impl UiSection {
    fn merge(&mut self, later: Self) {
        merge_option(&mut self.language, later.language);
        merge_option(&mut self.theme, later.theme);
        merge_option(&mut self.theme_dark, later.theme_dark);
        merge_option(&mut self.theme_light, later.theme_light);
        merge_option(&mut self.tab_bar, later.tab_bar);
        merge_option(&mut self.accent, later.accent);
    }
}

impl NotificationsSection {
    fn merge(&mut self, later: Self) {
        merge_option(&mut self.enabled, later.enabled);
        merge_option(&mut self.after_seconds, later.after_seconds);
        merge_option(&mut self.system, later.system);
    }
}

fn merge_option<T>(base: &mut Option<T>, later: Option<T>) {
    if let Some(value) = later {
        *base = Some(value);
    }
}

fn merge_section<T>(base: &mut Option<T>, later: Option<T>, merge: impl FnOnce(&mut T, T)) {
    if let Some(later) = later {
        match base {
            Some(base) => merge(base, later),
            None => *base = Some(later),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CacharritoConfig, Language};

    fn layer(source: &str) -> PartialConfig {
        crate::schema::parse(std::path::Path::new("layer.toml"), source)
            .expect("parses")
            .config
    }

    #[test]
    fn later_scalars_replace_earlier_ones() {
        let mut merged =
            layer("schema-version = 1\n[general]\nscrollback = 100\n[font]\nsize = 10.0\n");
        merged.merge(layer("[general]\nscrollback = 200\n[font]\nsize = 12.0\n"));
        let mut config = CacharritoConfig::default();
        merged.apply(&mut config);
        assert_eq!(config.general.scrollback_lines, 200);
        assert_eq!(config.font.size, 12.0);
    }

    #[test]
    fn tables_merge_recursively() {
        let mut merged = layer("[window]\npadding = { x = 2 }\nopacity = 0.5\n");
        merged.merge(layer("[window]\npadding = { y = 9 }\n"));
        let mut config = CacharritoConfig::default();
        merged.apply(&mut config);
        assert_eq!(config.window.padding_x, 2);
        assert_eq!(config.window.padding_y, 9);
        assert_eq!(config.window.opacity, 0.5);
    }

    #[test]
    fn arrays_are_replaced_not_appended() {
        let mut merged = layer("[font]\nfallback = [\"A\"]\n");
        merged.merge(layer("[font]\nfallback = [\"B\", \"C\"]\n"));
        let mut config = CacharritoConfig::default();
        merged.apply(&mut config);
        assert_eq!(config.font.fallback, vec!["B".to_owned(), "C".to_owned()]);
    }

    #[test]
    fn keybindings_merge_by_chord() {
        let mut merged = layer(
            "[keybindings]\n\"ctrl+shift+t\" = \"new-tab\"\n\"ctrl+shift+x\" = \"close-tab\"\n",
        );
        merged.merge(layer(
            "[keybindings]\n\"ctrl+shift+t\" = \"command-palette\"\n",
        ));
        let mut config = CacharritoConfig::default();
        merged.apply(&mut config);
        assert_eq!(
            config.keybindings.get("ctrl+shift+t").unwrap(),
            "command-palette"
        );
        assert_eq!(config.keybindings.get("ctrl+shift+x").unwrap(), "close-tab");
    }

    #[test]
    fn language_later_layer_wins() {
        let mut merged = layer("[ui]\nlanguage = \"es\"\n");
        merged.merge(layer("[ui]\nlanguage = \"en\"\n"));
        let mut config = CacharritoConfig::default();
        merged.apply(&mut config);
        assert_eq!(config.ui.language, Language::En);
    }
}
