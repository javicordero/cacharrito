//! Declarative description of the `config.toml` key tree.
//!
//! This is the single source for unknown-key detection and JSON Schema generation.
//! The tests in [`super`] cross-check it against `PartialConfig` (via serde), the embedded
//! reference TOML and the generated JSON Schema, so the four representations cannot drift
//! apart silently.

use super::{SCHEMA_VERSION, limits};

/// One named node of the configuration tree.
pub struct Field {
    pub name: &'static str,
    pub node: Node,
}

/// Shape of a field.
pub enum Node {
    /// A scalar or array value with a JSON type.
    Leaf(Json),
    /// A TOML table with a fixed set of children.
    Table(&'static [Field]),
    /// A TOML table with arbitrary string keys (the keybindings map).
    StringMap(&'static str),
}

/// JSON type of a leaf plus where it appears in the reference configuration.
pub struct Json {
    pub kind: JsonKind,
    /// The key is shown uncommented in `DEFAULT_CONFIG_TOML` (a test enforces this).
    #[cfg_attr(not(test), allow(dead_code))]
    pub in_reference: bool,
}

/// JSON type of one leaf value.
pub enum JsonKind {
    Boolean,
    Integer { min: i64, max: i64 },
    Number { min: f64, max: f64 },
    String,
    Enum(&'static [&'static str]),
    StringArray,
}

const fn leaf(name: &'static str, kind: JsonKind) -> Field {
    Field {
        name,
        node: Node::Leaf(Json {
            kind,
            in_reference: true,
        }),
    }
}

const fn commented(name: &'static str, kind: JsonKind) -> Field {
    Field {
        name,
        node: Node::Leaf(Json {
            kind,
            in_reference: false,
        }),
    }
}

const fn table(name: &'static str, fields: &'static [Field]) -> Field {
    Field {
        name,
        node: Node::Table(fields),
    }
}

const fn string_map(name: &'static str, description: &'static str) -> Field {
    Field {
        name,
        node: Node::StringMap(description),
    }
}

/// Every key `config.toml` accepts, in reference order.
pub const ROOT: &[Field] = &[
    leaf(
        "schema-version",
        JsonKind::Integer {
            min: 1,
            max: SCHEMA_VERSION as i64,
        },
    ),
    table(
        "general",
        &[
            leaf("include", JsonKind::StringArray),
            leaf("live-reload", JsonKind::Boolean),
            commented("shell", JsonKind::String),
            leaf("powershell-cwd", JsonKind::Boolean),
            leaf("cmd-cwd", JsonKind::Boolean),
            leaf(
                "working-directory",
                JsonKind::Enum(&["inherit", "home", "last"]),
            ),
            leaf(
                "confirm-close",
                JsonKind::Enum(&["never", "multiple", "always"]),
            ),
            leaf(
                "scrollback",
                JsonKind::Integer {
                    min: limits::SCROLLBACK_MIN,
                    max: limits::SCROLLBACK_MAX,
                },
            ),
        ],
    ),
    table(
        "window",
        &[
            table(
                "padding",
                &[
                    leaf(
                        "x",
                        JsonKind::Integer {
                            min: limits::PADDING_MIN,
                            max: limits::PADDING_MAX,
                        },
                    ),
                    leaf(
                        "y",
                        JsonKind::Integer {
                            min: limits::PADDING_MIN,
                            max: limits::PADDING_MAX,
                        },
                    ),
                ],
            ),
            leaf(
                "opacity",
                JsonKind::Number {
                    min: limits::OPACITY_MIN,
                    max: limits::OPACITY_MAX,
                },
            ),
            leaf("decorations", JsonKind::Enum(&["system", "client", "none"])),
            leaf(
                "startup-mode",
                JsonKind::Enum(&["windowed", "maximized", "fullscreen"]),
            ),
        ],
    ),
    table(
        "font",
        &[
            leaf("family", JsonKind::String),
            leaf(
                "size",
                JsonKind::Number {
                    min: limits::FONT_SIZE_MIN,
                    max: limits::FONT_SIZE_MAX,
                },
            ),
            leaf(
                "line-height",
                JsonKind::Number {
                    min: limits::LINE_HEIGHT_MIN,
                    max: limits::LINE_HEIGHT_MAX,
                },
            ),
            leaf("ligatures", JsonKind::Boolean),
            leaf("fallback", JsonKind::StringArray),
        ],
    ),
    table(
        "ui",
        &[
            leaf("language", JsonKind::Enum(&["auto", "en", "es"])),
            leaf("theme", JsonKind::String),
            leaf("theme-dark", JsonKind::String),
            leaf("theme-light", JsonKind::String),
            leaf("tab-bar", JsonKind::Enum(&["always", "auto", "never"])),
            leaf("accent", JsonKind::String),
        ],
    ),
    table(
        "notifications",
        &[
            leaf("enabled", JsonKind::Boolean),
            leaf(
                "after-seconds",
                JsonKind::Integer {
                    min: limits::NOTIFY_AFTER_MIN,
                    max: limits::NOTIFY_AFTER_MAX,
                },
            ),
            leaf("system", JsonKind::Boolean),
        ],
    ),
    string_map(
        "keybindings",
        "Map of chord (e.g. \"ctrl+shift+t\") to action id.",
    ),
];
