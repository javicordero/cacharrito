//! Diagnostics with `file:line:column` locations and caret snippets.
//!
//! Every load collects all problems instead of stopping at the first one; `--check-config`
//! turns the collection into an exit code (0 valid, 2 invalid, 1 I/O).

use std::fmt;
use std::path::{Path, PathBuf};

/// Severity of one configuration diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warning,
    Error,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Warning => f.write_str("warning"),
            Self::Error => f.write_str("error"),
        }
    }
}

/// What kind of problem a diagnostic reports; the kind decides the `--check-config` exit code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiagnosticKind {
    /// The file could not be read or an include is missing.
    Io,
    /// The TOML could not be parsed.
    Syntax,
    /// The values parsed but are invalid.
    #[default]
    Semantic,
    /// An unknown key: warned and ignored.
    UnknownKey,
}

impl DiagnosticKind {
    /// Stable machine-readable code (logs, Settings UI and bug reports; never translated).
    pub const fn code(self) -> &'static str {
        match self {
            Self::Io => "MD100",
            Self::Syntax => "MD101",
            Self::Semantic => "MD102",
            Self::UnknownKey => "MD103",
        }
    }
}

/// Where a diagnostic came from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceLocation {
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
}

impl SourceLocation {
    pub fn new(file: impl Into<PathBuf>, line: usize, column: usize) -> Self {
        Self {
            file: file.into(),
            line,
            column,
        }
    }

    /// Convert a byte offset in `source` into a 1-based line and column (columns count chars).
    ///
    /// Offsets past the end or inside a multi-byte character are clamped to the nearest
    /// character boundary instead of panicking.
    pub fn from_offset(file: &Path, source: &str, offset: usize) -> Self {
        let mut offset = offset.min(source.len());
        while offset > 0 && !source.is_char_boundary(offset) {
            offset -= 1;
        }
        let mut line = 1;
        let mut line_start = 0;
        for (index, byte) in source.bytes().enumerate().take(offset) {
            if byte == b'\n' {
                line += 1;
                line_start = index + 1;
            }
        }
        let column = source[line_start..offset].chars().count() + 1;
        Self::new(file, line, column)
    }
}

impl fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file.display(), self.line, self.column)
    }
}

/// One problem found while loading configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub kind: DiagnosticKind,
    pub message: String,
    pub location: Option<SourceLocation>,
}

impl Diagnostic {
    pub fn new(severity: Severity, kind: DiagnosticKind, message: impl Into<String>) -> Self {
        Self {
            severity,
            kind,
            message: message.into(),
            location: None,
        }
    }

    pub fn error(kind: DiagnosticKind, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, kind, message)
    }

    pub fn warning(kind: DiagnosticKind, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, kind, message)
    }

    pub fn at(mut self, location: SourceLocation) -> Self {
        self.location = Some(location);
        self
    }

    /// Stable machine-readable code for this diagnostic (see [`DiagnosticKind::code`]).
    pub fn code(&self) -> &'static str {
        self.kind.code()
    }

    /// Render one diagnostic, followed by a caret snippet when the source can be read.
    pub fn render(&self) -> String {
        let mut out = String::new();
        let code = self.kind.code();
        match &self.location {
            Some(location) => {
                out.push_str(&format!(
                    "{}[{code}]: {location}: {}\n",
                    self.severity, self.message
                ));
                if let Some(snippet) = snippet(location) {
                    out.push_str(&snippet);
                }
            }
            None => out.push_str(&format!("{}[{code}]: {}\n", self.severity, self.message)),
        }
        out
    }
}

fn snippet(location: &SourceLocation) -> Option<String> {
    let source = std::fs::read_to_string(&location.file).ok()?;
    let line = source.lines().nth(location.line.checked_sub(1)?)?;
    // Expand tabs identically in the shown line and the caret padding so they stay aligned.
    fn expand(text: &str) -> String {
        let mut out = String::new();
        for character in text.chars() {
            if character == '\t' {
                out.push_str("    ");
            } else {
                out.push(character);
            }
        }
        out
    }
    let prefix: String = line
        .chars()
        .take(location.column.saturating_sub(1))
        .collect();
    let caret_padding = expand(&prefix);
    Some(format!("  {}\n  {caret_padding}^\n", expand(line)))
}

/// Every diagnostic from one load, never just the first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diagnostics {
    pub entries: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn has_errors(&self) -> bool {
        self.entries
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }

    pub fn has_io_errors(&self) -> bool {
        self.entries.iter().any(|diagnostic| {
            diagnostic.severity == Severity::Error && diagnostic.kind == DiagnosticKind::Io
        })
    }

    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.entries.push(diagnostic);
    }

    pub fn extend(&mut self, other: Diagnostics) {
        self.entries.extend(other.entries);
    }

    /// All rendered diagnostics, one per block.
    pub fn render(&self) -> String {
        self.entries.iter().map(Diagnostic::render).collect()
    }
}

impl FromIterator<Diagnostic> for Diagnostics {
    fn from_iter<T: IntoIterator<Item = Diagnostic>>(iter: T) -> Self {
        Self {
            entries: iter.into_iter().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_maps_to_line_and_column() {
        let source = "a = 1\nbb = 2\nccc = 3\n";
        let offset = source.find("ccc").unwrap();
        let location = SourceLocation::from_offset(Path::new("config.toml"), source, offset);
        assert_eq!(location.line, 3);
        assert_eq!(location.column, 1);
    }

    #[test]
    fn offset_counts_chars_not_bytes() {
        let source = "ní = 1\nerror here";
        let offset = source.find("error").unwrap();
        let location = SourceLocation::from_offset(Path::new("x.toml"), source, offset);
        assert_eq!(location.line, 2);
        assert_eq!(location.column, 1);
    }

    #[test]
    fn offset_inside_a_multibyte_character_is_clamped() {
        let source = "á = 1\n";
        // `á` is two bytes: offset 1 falls inside it and must not panic.
        let location = SourceLocation::from_offset(Path::new("x.toml"), source, 1);
        assert_eq!(location.line, 1);
        assert_eq!(location.column, 1);
    }

    #[test]
    fn offset_past_the_end_is_clamped() {
        let source = "a = 1\n";
        let location = SourceLocation::from_offset(Path::new("x.toml"), source, 999);
        assert_eq!(location.line, 2);
        assert_eq!(location.column, 1);
    }

    #[test]
    fn kinds_have_stable_codes() {
        assert_eq!(DiagnosticKind::Io.code(), "MD100");
        assert_eq!(DiagnosticKind::Syntax.code(), "MD101");
        assert_eq!(DiagnosticKind::Semantic.code(), "MD102");
        assert_eq!(DiagnosticKind::UnknownKey.code(), "MD103");
        let diagnostic = Diagnostic::error(DiagnosticKind::Syntax, "bad toml");
        assert_eq!(diagnostic.code(), "MD101");
        assert!(diagnostic.render().contains("error[MD101]"));
    }

    #[test]
    fn io_errors_are_distinct_from_semantic_errors() {
        let mut diagnostics = Diagnostics::default();
        diagnostics.push(Diagnostic::error(DiagnosticKind::Semantic, "bad value"));
        assert!(diagnostics.has_errors());
        assert!(!diagnostics.has_io_errors());
        diagnostics.push(Diagnostic::error(DiagnosticKind::Io, "missing include"));
        assert!(diagnostics.has_io_errors());
    }
}
