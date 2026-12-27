//! Versioned TOML schema: the partial file representation, defaults and JSON Schema.
//!
//! Every field of a file layer is an `Option` so "not set here" is distinguishable from
//! "set to the default"; layers merge as `Option`s and the final `CacharritoConfig` is resolved
//! once at the end. Unknown keys warn and are ignored, so an older binary never bricks a
//! newer file.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::diagnostics::{Diagnostic, DiagnosticKind, Diagnostics, SourceLocation};
use crate::{
    CacharritoConfig, ConfirmClose, Decorations, FontConfig, GeneralConfig, Language, StartupMode,
    TabBar, ThemeSelection, UiConfig, WindowConfig, WorkingDirectory,
};

/// Schema version understood by this binary.
pub const SCHEMA_VERSION: u32 = 1;

mod spec;

/// Accepted ranges for configuration values.
///
/// The JSON Schema ([`spec`]) and semantic validation both read these constants, so the
/// range an editor suggests and the range the loader accepts cannot drift apart.
pub(crate) mod limits {
    /// Scrollback lines accepted in `config.toml`.
    ///
    /// The upper bound mirrors `cacharrito-core`'s `SCROLLBACK_MAX_LINES` hard cap: a larger
    /// value would be clamped silently at runtime, so it is rejected instead.
    pub const SCROLLBACK_MIN: i64 = 100;
    pub const SCROLLBACK_MAX: i64 = 100_000;

    pub const FONT_SIZE_MIN: f64 = 6.0;
    pub const FONT_SIZE_MAX: f64 = 72.0;
    pub const LINE_HEIGHT_MIN: f64 = 1.0;
    pub const LINE_HEIGHT_MAX: f64 = 3.0;
    pub const OPACITY_MIN: f64 = 0.0;
    pub const OPACITY_MAX: f64 = 1.0;
    pub const PADDING_MIN: i64 = 0;
    pub const PADDING_MAX: i64 = 64;
    /// Bounds for `notifications.after-seconds`.
    pub const NOTIFY_AFTER_MIN: i64 = 1;
    pub const NOTIFY_AFTER_MAX: i64 = 3600;
}

pub mod migrate;

// ---------------------------------------------------------------------------
// Partial (file) representation
// ---------------------------------------------------------------------------

/// One TOML file's values; `None` means "not set in this layer".
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PartialConfig {
    pub schema_version: Option<u32>,
    pub general: Option<GeneralSection>,
    pub window: Option<WindowSection>,
    pub font: Option<FontSection>,
    pub ui: Option<UiSection>,
    pub notifications: Option<NotificationsSection>,
    pub keybindings: Option<BTreeMap<String, String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct GeneralSection {
    pub include: Option<Vec<String>>,
    pub live_reload: Option<bool>,
    pub shell: Option<String>,
    pub powershell_cwd: Option<bool>,
    pub cmd_cwd: Option<bool>,
    pub working_directory: Option<WorkingDirectory>,
    pub confirm_close: Option<ConfirmClose>,
    pub scrollback: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct WindowSection {
    pub padding: Option<PaddingSection>,
    pub opacity: Option<f32>,
    pub decorations: Option<Decorations>,
    pub startup_mode: Option<StartupMode>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PaddingSection {
    pub x: Option<u32>,
    pub y: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct FontSection {
    pub family: Option<String>,
    pub size: Option<f32>,
    pub line_height: Option<f32>,
    pub ligatures: Option<bool>,
    pub fallback: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct NotificationsSection {
    pub enabled: Option<bool>,
    pub after_seconds: Option<u32>,
    pub system: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct UiSection {
    pub language: Option<Language>,
    pub theme: Option<String>,
    pub theme_dark: Option<String>,
    pub theme_light: Option<String>,
    pub tab_bar: Option<TabBar>,
    pub accent: Option<String>,
}

// ---------------------------------------------------------------------------
// Parsing with diagnostics
// ---------------------------------------------------------------------------

/// A parsed layer plus its non-fatal findings.
#[derive(Clone, Debug, Default)]
pub struct ParsedFile {
    pub config: PartialConfig,
    pub diagnostics: Diagnostics,
    /// The file declares a newer schema version; it loads read-only.
    pub newer_schema: bool,
}

/// Parse one TOML file, collecting unknown-key warnings and schema-version notes.
///
/// `Err` carries syntax diagnostics only: a file that does not parse contributes no values.
pub fn parse(path: &Path, source: &str) -> Result<ParsedFile, Diagnostics> {
    // A single parse feeds both halves of the loader: `DeTable` keeps the byte span of
    // every key and value (what unknown-key and syntax diagnostics need) and the very same
    // table is then deserialized into `PartialConfig`, so no file is parsed twice.
    let document = toml::de::DeTable::parse(source).map_err(|error| {
        let mut diagnostic = Diagnostic::error(DiagnosticKind::Syntax, error.message().to_owned());
        if let Some(span) = error.span() {
            diagnostic = diagnostic.at(SourceLocation::from_offset(path, source, span.start));
        }
        Diagnostics::from_iter([diagnostic])
    })?;

    let mut diagnostics = Diagnostics::default();
    for (key, span) in unknown_keys(document.get_ref()) {
        let location = span.map(|span| SourceLocation::from_offset(path, source, span.start));
        let mut diagnostic = Diagnostic::warning(
            DiagnosticKind::UnknownKey,
            format!("unknown key `{key}` (ignored)"),
        );
        if let Some(location) = location {
            diagnostic = diagnostic.at(location);
        }
        diagnostics.push(diagnostic);
    }

    // Point at the real key, never at a comment or string that happens to mention it.
    // Read before the table is consumed by the deserializer below.
    let version_offset = schema_version_offset(document.get_ref());

    // Same deserializer `toml::from_str` builds internally, fed with the table already
    // parsed above instead of re-parsing `source`.
    let config = PartialConfig::deserialize(toml::de::Deserializer::from(document)).map_err(
        |error: toml::de::Error| {
            let mut diagnostic =
                Diagnostic::error(DiagnosticKind::Syntax, error.message().to_owned());
            if let Some(span) = error.span() {
                diagnostic = diagnostic.at(SourceLocation::from_offset(path, source, span.start));
            }
            Diagnostics::from_iter([diagnostic])
        },
    )?;
    let at_version = |mut diagnostic: Diagnostic| {
        if let Some(offset) = version_offset {
            diagnostic = diagnostic.at(SourceLocation::from_offset(path, source, offset));
        }
        diagnostic
    };

    let mut newer_schema = false;
    match config.schema_version {
        Some(version) if version > SCHEMA_VERSION => {
            newer_schema = true;
            diagnostics.push(at_version(Diagnostic::warning(
                DiagnosticKind::Semantic,
                format!(
                    "schema-version {version} is newer than {SCHEMA_VERSION}; the file loads read-only"
                ),
            )));
        }
        Some(0) => diagnostics.push(at_version(Diagnostic::error(
            DiagnosticKind::Semantic,
            "schema-version must be at least 1",
        ))),
        _ => {}
    }

    Ok(ParsedFile {
        config,
        diagnostics,
        newer_schema,
    })
}

/// Byte offset of the actual `schema-version` key (not of a mention in a comment).
fn schema_version_offset(document: &toml::de::DeTable<'_>) -> Option<usize> {
    let (key, _) = document.get_key_value("schema-version")?;
    Some(key.span().start)
}

/// Dotted keys not present in the schema, with the span of their value.
fn unknown_keys(document: &toml::de::DeTable<'_>) -> Vec<(String, Option<Range<usize>>)> {
    let mut unknown = Vec::new();
    walk_table(document, spec::ROOT, "", &mut unknown);
    unknown
}

fn walk_table(
    table: &toml::de::DeTable<'_>,
    fields: &'static [spec::Field],
    prefix: &str,
    unknown: &mut Vec<(String, Option<Range<usize>>)>,
) {
    for (key, item) in table.iter() {
        let key = key.get_ref().as_ref();
        let dotted = format!("{prefix}{key}");
        let Some(field) = fields.iter().find(|field| field.name == key) else {
            unknown.push((dotted, Some(item.span())));
            continue;
        };
        match &field.node {
            spec::Node::Leaf(_) => {}
            spec::Node::StringMap(_) => {
                // keybindings accepts arbitrary chords (and the reserved `rules`).
            }
            spec::Node::Table(children) => {
                if let Some(child) = item.get_ref().as_table() {
                    walk_table(child, children, &format!("{dotted}."), unknown);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Resolution to the runtime configuration
// ---------------------------------------------------------------------------

impl PartialConfig {
    /// Apply this layer over an already-resolved configuration.
    pub fn apply(self, config: &mut CacharritoConfig) {
        if let Some(general) = self.general {
            general.apply(&mut config.general);
        }
        if let Some(window) = self.window {
            window.apply(&mut config.window);
        }
        if let Some(font) = self.font {
            font.apply(&mut config.font);
        }
        if let Some(ui) = self.ui {
            ui.apply(&mut config.ui);
        }
        if let Some(notifications) = self.notifications {
            notifications.apply(&mut config.notifications);
        }
        if let Some(keybindings) = self.keybindings {
            config.keybindings.extend(keybindings);
        }
    }
}

impl GeneralSection {
    fn apply(self, config: &mut GeneralConfig) {
        // `include` is consumed by the loader, not a runtime value.
        if let Some(value) = self.live_reload {
            config.live_reload = value;
        }
        if let Some(value) = self.shell {
            config.shell = Some(value);
        }
        if let Some(value) = self.powershell_cwd {
            config.powershell_cwd = value;
        }
        if let Some(value) = self.cmd_cwd {
            config.cmd_cwd = value;
        }
        if let Some(value) = self.working_directory {
            config.working_directory = value;
        }
        if let Some(value) = self.confirm_close {
            config.confirm_close = value;
        }
        if let Some(value) = self.scrollback {
            config.scrollback_lines = value;
        }
    }
}

impl WindowSection {
    fn apply(self, config: &mut WindowConfig) {
        if let Some(padding) = self.padding {
            if let Some(value) = padding.x {
                config.padding_x = value;
            }
            if let Some(value) = padding.y {
                config.padding_y = value;
            }
        }
        if let Some(value) = self.opacity {
            config.opacity = value;
        }
        if let Some(value) = self.decorations {
            config.decorations = value;
        }
        if let Some(value) = self.startup_mode {
            config.startup_mode = value;
        }
    }
}

impl FontSection {
    fn apply(self, config: &mut FontConfig) {
        if let Some(value) = self.family {
            config.family = value;
        }
        if let Some(value) = self.size {
            config.size = value;
        }
        if let Some(value) = self.line_height {
            config.line_height = value;
        }
        if let Some(value) = self.ligatures {
            config.ligatures = value;
        }
        if let Some(value) = self.fallback {
            config.fallback = value;
        }
    }
}

impl NotificationsSection {
    fn apply(self, config: &mut crate::NotificationsConfig) {
        if let Some(value) = self.enabled {
            config.enabled = value;
        }
        if let Some(value) = self.after_seconds {
            config.after_seconds = value;
        }
        if let Some(value) = self.system {
            config.system = value;
        }
    }
}

impl UiSection {
    fn apply(self, config: &mut UiConfig) {
        if let Some(value) = self.language {
            config.language = value;
        }
        if let Some(value) = self.theme {
            config.theme = ThemeSelection::parse(&value);
        }
        if let Some(value) = self.theme_dark {
            config.theme_dark = value;
        }
        if let Some(value) = self.theme_light {
            config.theme_light = value;
        }
        if let Some(value) = self.tab_bar {
            config.tab_bar = value;
        }
        if let Some(value) = self.accent {
            config.accent = value;
        }
    }
}

// ---------------------------------------------------------------------------
// Embedded reference configuration
// ---------------------------------------------------------------------------

/// Fully commented reference printed by `cacharrito --default-config` (wiring lives in M5).
pub const DEFAULT_CONFIG_TOML: &str = r##"# Cacharrito configuration · schema-version 1
# Every value below is the built-in default; nothing is created on first run.
schema-version = 1

[general]
include = []                 # extra TOML files, loaded in order before this file
live-reload = true
# shell = "/bin/zsh --login"  # defaults to the login shell
powershell-cwd = true         # Windows interactive PowerShell only
cmd-cwd = true                # Windows interactive cmd.exe only
working-directory = "last"    # inherit | home | last
confirm-close = "multiple"   # never | multiple | always
scrollback = 10000

[window]
padding = { x = 16, y = 12 }
opacity = 1.0
decorations = "system"       # system | client | none
startup-mode = "windowed"    # windowed | maximized | fullscreen

[font]
family = "JetBrains Mono"
size = 14.0
line-height = 1.35
ligatures = false
fallback = []

[ui]
language = "auto"            # auto | en | es
theme = "auto"               # auto | theme name | path.toml
theme-dark = "cacharrito-dark"
theme-light = "cacharrito-ember-light"
tab-bar = "auto"             # always | auto | never
accent = "auto"              # auto | "#e86a33"

[notifications]
enabled = false               # mark tabs whose long commands finished unseen
after-seconds = 10            # minimum command duration (1-3600)
system = false                # reserved: system notifications are not implemented yet

[keybindings]
"ctrl+shift+c" = "copy"
"ctrl+shift+v" = "paste"
"ctrl+shift+comma" = "reload-config"
"##;

/// Reference configuration with defaults filled in.
pub fn default_config_toml() -> &'static str {
    DEFAULT_CONFIG_TOML
}

// ---------------------------------------------------------------------------
// JSON Schema
// ---------------------------------------------------------------------------

/// Generate the JSON Schema for `config.toml` (editor completion via Taplo/VS Code).
pub fn json_schema() -> serde_json::Value {
    serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://cacharrito.dev/schemas/config-v1.json",
        "title": "Cacharrito configuration",
        "description": format!("Cacharrito terminal configuration, schema version {SCHEMA_VERSION}."),
        "type": "object",
        "properties": properties(spec::ROOT),
        "additionalProperties": true
    })
}

fn properties(fields: &[spec::Field]) -> serde_json::Map<String, serde_json::Value> {
    fields
        .iter()
        .map(|field| (field.name.to_owned(), node_schema(&field.node)))
        .collect()
}

fn node_schema(node: &spec::Node) -> serde_json::Value {
    match node {
        spec::Node::Leaf(json) => leaf_schema(&json.kind),
        spec::Node::Table(children) => serde_json::json!({
            "type": "object",
            "properties": properties(children),
            "additionalProperties": true
        }),
        spec::Node::StringMap(description) => serde_json::json!({
            "type": "object",
            "description": description,
            "additionalProperties": { "type": "string" }
        }),
    }
}

fn leaf_schema(kind: &spec::JsonKind) -> serde_json::Value {
    match kind {
        spec::JsonKind::Boolean => serde_json::json!({ "type": "boolean" }),
        spec::JsonKind::Integer { min, max } => {
            serde_json::json!({ "type": "integer", "minimum": min, "maximum": max })
        }
        spec::JsonKind::Number { min, max } => {
            serde_json::json!({ "type": "number", "minimum": min, "maximum": max })
        }
        spec::JsonKind::String => serde_json::json!({ "type": "string" }),
        spec::JsonKind::Enum(variants) => serde_json::json!({ "enum": variants }),
        spec::JsonKind::StringArray => {
            serde_json::json!({ "type": "array", "items": { "type": "string" } })
        }
    }
}

/// Pretty-printed JSON Schema, ready to write next to the documentation.
pub fn json_schema_string() -> String {
    serde_json::to_string_pretty(&json_schema()).expect("the schema is serializable")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_source(source: &str) -> ParsedFile {
        parse(Path::new("config.toml"), source).expect("parses")
    }

    #[test]
    fn unknown_keys_warn_with_location_and_are_ignored() {
        let parsed =
            parse_source("schema-version = 1\n[general]\nscrollback = 5000\nbogus = true\n");
        assert_eq!(parsed.diagnostics.entries.len(), 1);
        let diagnostic = &parsed.diagnostics.entries[0];
        assert_eq!(diagnostic.kind, DiagnosticKind::UnknownKey);
        assert_eq!(diagnostic.location.as_ref().unwrap().line, 4);
        assert_eq!(parsed.config.general.unwrap().scrollback, Some(5000));
    }

    #[test]
    fn syntax_errors_carry_line_and_column() {
        let diagnostics =
            parse(Path::new("config.toml"), "[general\nscrollback = 1\n").unwrap_err();
        assert_eq!(diagnostics.entries.len(), 1);
        assert_eq!(diagnostics.entries[0].kind, DiagnosticKind::Syntax);
        assert!(diagnostics.entries[0].location.is_some());
    }

    #[test]
    fn newer_schema_loads_read_only_with_warning() {
        let parsed = parse_source("schema-version = 99\n[general]\nscrollback = 1234\n");
        assert!(parsed.newer_schema);
        assert!(
            parsed
                .diagnostics
                .entries
                .iter()
                .any(|d| d.message.contains("read-only"))
        );
        assert_eq!(parsed.config.general.unwrap().scrollback, Some(1234));
    }

    #[test]
    fn schema_version_zero_is_an_error() {
        let parsed = parse_source("schema-version = 0\n");
        assert!(parsed.diagnostics.has_errors());
        assert!(!parsed.newer_schema);
    }

    #[test]
    fn reference_config_parses_to_defaults() {
        let parsed = parse_source(DEFAULT_CONFIG_TOML);
        assert!(
            parsed.diagnostics.is_empty(),
            "{}",
            parsed.diagnostics.render()
        );
        let mut config = CacharritoConfig::default();
        parsed.config.apply(&mut config);
        assert_eq!(config, CacharritoConfig::default());
    }

    #[test]
    fn json_schema_covers_the_reference_sections() {
        let schema = json_schema();
        let properties = schema["properties"].as_object().unwrap();
        for key in [
            "schema-version",
            "general",
            "window",
            "font",
            "ui",
            "keybindings",
        ] {
            assert!(properties.contains_key(key), "missing {key}");
        }
        assert_eq!(
            schema["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
        assert!(json_schema_string().contains("\"font\""));
    }

    #[test]
    fn json_schema_ranges_match_the_shared_limits() {
        let schema = json_schema();
        let general = &schema["properties"]["general"]["properties"];
        assert_eq!(general["scrollback"]["minimum"], limits::SCROLLBACK_MIN);
        assert_eq!(general["scrollback"]["maximum"], limits::SCROLLBACK_MAX);
        assert_eq!(general["scrollback"]["maximum"], 100_000);

        let window = &schema["properties"]["window"]["properties"];
        assert_eq!(
            window["padding"]["properties"]["x"]["maximum"],
            limits::PADDING_MAX
        );
        assert_eq!(
            window["padding"]["properties"]["y"]["maximum"],
            limits::PADDING_MAX
        );
        assert_eq!(window["opacity"]["minimum"], limits::OPACITY_MIN);
        assert_eq!(window["opacity"]["maximum"], limits::OPACITY_MAX);

        let font = &schema["properties"]["font"]["properties"];
        assert_eq!(font["size"]["minimum"], limits::FONT_SIZE_MIN);
        assert_eq!(font["size"]["maximum"], limits::FONT_SIZE_MAX);
        assert_eq!(font["line-height"]["minimum"], limits::LINE_HEIGHT_MIN);
        assert_eq!(font["line-height"]["maximum"], limits::LINE_HEIGHT_MAX);
    }

    #[test]
    fn inline_tables_are_walked_for_unknown_keys() {
        let parsed = parse_source("[window]\npadding = { x = 4, z = 2 }\n");
        assert_eq!(parsed.diagnostics.entries.len(), 1);
        assert!(
            parsed.diagnostics.entries[0]
                .message
                .contains("window.padding.z")
        );
    }

    #[test]
    fn schema_version_diagnostic_points_at_the_real_key() {
        let source = "# schema-version = 99 in a comment\nschema-version = 0\n";
        let parsed = parse_source(source);
        let diagnostic = parsed
            .diagnostics
            .entries
            .iter()
            .find(|diagnostic| diagnostic.message.contains("at least 1"))
            .expect("schema-version diagnostic");
        assert_eq!(diagnostic.location.as_ref().unwrap().line, 2);
    }

    fn join(prefix: &str, key: &str) -> String {
        if prefix.is_empty() {
            key.to_owned()
        } else {
            format!("{prefix}.{key}")
        }
    }

    fn spec_paths(active_only: bool) -> std::collections::BTreeSet<String> {
        fn walk(
            fields: &[spec::Field],
            prefix: &str,
            active_only: bool,
            out: &mut std::collections::BTreeSet<String>,
        ) {
            for field in fields {
                let path = join(prefix, field.name);
                match &field.node {
                    spec::Node::Leaf(json) => {
                        if !active_only || json.in_reference {
                            out.insert(path);
                        }
                    }
                    spec::Node::StringMap(_) => {
                        out.insert(path);
                    }
                    spec::Node::Table(children) => walk(children, &path, active_only, out),
                }
            }
        }
        let mut out = std::collections::BTreeSet::new();
        walk(spec::ROOT, "", active_only, &mut out);
        out
    }

    fn reference_paths() -> std::collections::BTreeSet<String> {
        fn value_paths(
            value: &toml_edit::Value,
            prefix: &str,
            out: &mut std::collections::BTreeSet<String>,
        ) {
            if let Some(table) = value.as_inline_table() {
                for (key, value) in table.iter() {
                    value_paths(value, &join(prefix, key), out);
                }
            } else {
                out.insert(prefix.to_owned());
            }
        }
        fn item_paths(
            item: &toml_edit::Item,
            prefix: &str,
            out: &mut std::collections::BTreeSet<String>,
        ) {
            match item {
                toml_edit::Item::Table(table) => {
                    for (key, item) in table.iter() {
                        item_paths(item, &join(prefix, key), out);
                    }
                }
                toml_edit::Item::Value(value) => value_paths(value, prefix, out),
                _ => {
                    out.insert(prefix.to_owned());
                }
            }
        }
        let document: toml_edit::Document<String> =
            DEFAULT_CONFIG_TOML.parse().expect("reference parses");
        let mut paths = std::collections::BTreeSet::new();
        item_paths(document.as_item(), "", &mut paths);
        paths
            .into_iter()
            .map(|path| match path.strip_prefix("keybindings.") {
                Some(_) => String::from("keybindings"),
                None => path,
            })
            .collect()
    }

    fn partial_paths() -> std::collections::BTreeSet<String> {
        fn walk(
            value: &serde_json::Value,
            prefix: &str,
            out: &mut std::collections::BTreeSet<String>,
        ) {
            match value {
                serde_json::Value::Object(map) if !map.is_empty() => {
                    for (key, value) in map {
                        walk(value, &join(prefix, key), out);
                    }
                }
                _ => {
                    if !prefix.is_empty() {
                        out.insert(prefix.to_owned());
                    }
                }
            }
        }
        let partial = PartialConfig {
            schema_version: Some(SCHEMA_VERSION),
            general: Some(GeneralSection::default()),
            window: Some(WindowSection {
                padding: Some(PaddingSection::default()),
                ..Default::default()
            }),
            font: Some(FontSection::default()),
            ui: Some(UiSection::default()),
            notifications: Some(NotificationsSection::default()),
            keybindings: Some(BTreeMap::new()),
        };
        let mut out = std::collections::BTreeSet::new();
        walk(&serde_json::to_value(partial).unwrap(), "", &mut out);
        out
    }

    fn schema_paths() -> std::collections::BTreeSet<String> {
        fn walk(
            value: &serde_json::Value,
            prefix: &str,
            out: &mut std::collections::BTreeSet<String>,
        ) {
            if let Some(properties) = value
                .get("properties")
                .and_then(serde_json::Value::as_object)
            {
                for (key, child) in properties {
                    walk(child, &join(prefix, key), out);
                }
            } else if !prefix.is_empty() {
                out.insert(prefix.to_owned());
            }
        }
        let mut out = std::collections::BTreeSet::new();
        walk(&json_schema(), "", &mut out);
        out
    }

    #[test]
    fn spec_reference_partial_and_json_schema_agree() {
        let all = spec_paths(false);
        assert_eq!(
            spec_paths(true),
            reference_paths(),
            "DEFAULT_CONFIG_TOML and spec differ"
        );
        assert_eq!(all, partial_paths(), "PartialConfig and spec differ");
        assert_eq!(all, schema_paths(), "JSON Schema and spec differ");
    }

    #[test]
    fn json_schema_enums_match_serde_spellings() {
        fn walk(fields: &[spec::Field], section: &str) {
            for field in fields {
                match &field.node {
                    spec::Node::Leaf(spec::Json {
                        kind: spec::JsonKind::Enum(variants),
                        ..
                    }) => {
                        for variant in *variants {
                            let assignment = if section.is_empty() {
                                format!("{} = \"{variant}\"\n", field.name)
                            } else {
                                format!("[{section}]\n{} = \"{variant}\"\n", field.name)
                            };
                            assert!(
                                toml::from_str::<PartialConfig>(&assignment).is_ok(),
                                "serde rejects `{variant}`: {assignment}"
                            );
                            let bogus = if section.is_empty() {
                                format!("{} = \"not-a-variant\"\n", field.name)
                            } else {
                                format!("[{section}]\n{} = \"not-a-variant\"\n", field.name)
                            };
                            assert!(
                                toml::from_str::<PartialConfig>(&bogus).is_err(),
                                "serde accepts a bogus variant: {bogus}"
                            );
                        }
                    }
                    spec::Node::Table(children) => walk(children, &join(section, field.name)),
                    _ => {}
                }
            }
        }
        walk(spec::ROOT, "");
    }
}
