//! Versioned migrations for `config.toml` documents.
//!
//! Version 0 means "unversioned": the file has no `schema-version` key (or an explicit
//! zero). A migration is one step `from -> to`; a document is only written back after the
//! whole chain to [`SCHEMA_VERSION`] succeeded, so a failed migration never loses user data.

use std::path::Path;

use toml_edit::DocumentMut;

use super::SCHEMA_VERSION;
use crate::ConfigError;

/// One versioned migration step.
pub struct Migration {
    pub from: u32,
    pub to: u32,
    pub description: &'static str,
    pub apply: fn(&mut DocumentMut),
}

/// The migration chain, oldest first. Add a step whenever `SCHEMA_VERSION` grows.
pub const MIGRATIONS: &[Migration] = &[Migration {
    from: 0,
    to: 1,
    description: "stamp the unversioned file with schema-version = 1",
    apply: migrate_unversioned_to_v1,
}];

fn migrate_unversioned_to_v1(document: &mut DocumentMut) {
    // Version 0 has no documented layout: keep every existing key untouched and only
    // record the version so later migrations have a base to work from.
    document["schema-version"] = toml_edit::value(i64::from(SCHEMA_VERSION));
}

/// What happened while bringing a document to the current schema version.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MigrationReport {
    pub from: u32,
    pub to: u32,
    pub steps: Vec<&'static str>,
}

impl MigrationReport {
    /// Whether at least one migration step ran.
    pub fn migrated(&self) -> bool {
        self.from != self.to
    }
}

/// Read the document's declared version (`0` when it has none).
pub fn document_version(document: &DocumentMut, path: &Path) -> Result<u32, ConfigError> {
    let Some(item) = document.get("schema-version") else {
        return Ok(0);
    };
    let Some(value) = item.as_integer() else {
        return Err(ConfigError::Parse {
            path: path.to_path_buf(),
            message: "`schema-version` must be an integer".to_owned(),
        });
    };
    u32::try_from(value).map_err(|_| ConfigError::Parse {
        path: path.to_path_buf(),
        message: format!("`schema-version` {value} is not a valid version"),
    })
}

/// Migrate `document` to [`SCHEMA_VERSION`] in memory.
///
/// Returns [`ConfigError::UnsupportedSchemaVersion`] for a file from the future (or a
/// version with no migration path) and [`ConfigError::Parse`] for a malformed
/// `schema-version`; in both cases the document is not modified.
pub fn migrate_document(
    document: &mut DocumentMut,
    path: &Path,
) -> Result<MigrationReport, ConfigError> {
    let from = document_version(document, path)?;
    let mut version = from;
    let mut steps = Vec::new();

    if version > SCHEMA_VERSION {
        return Err(ConfigError::UnsupportedSchemaVersion(version));
    }
    while version < SCHEMA_VERSION {
        let Some(migration) = MIGRATIONS
            .iter()
            .find(|migration| migration.from == version)
        else {
            return Err(ConfigError::UnsupportedSchemaVersion(version));
        };
        (migration.apply)(document);
        version = migration.to;
        steps.push(migration.description);
    }
    if version != from || document.get("schema-version").is_none() {
        document["schema-version"] = toml_edit::value(i64::from(version));
    }

    Ok(MigrationReport {
        from,
        to: version,
        steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn document(source: &str) -> DocumentMut {
        source.parse().expect("valid TOML")
    }

    #[test]
    fn unversioned_documents_migrate_to_current() {
        let mut doc = document("# keep me\n[font]\nsize = 9.0\n");
        let report = migrate_document(&mut doc, &PathBuf::from("config.toml")).unwrap();
        assert_eq!(report.from, 0);
        assert_eq!(report.to, SCHEMA_VERSION);
        assert!(report.migrated());
        assert_eq!(report.steps.len(), 1);
        assert_eq!(doc.get("schema-version").unwrap().as_integer(), Some(1));
        assert!(doc.to_string().contains("# keep me"));
        assert_eq!(doc["font"]["size"].as_float(), Some(9.0));
    }

    #[test]
    fn explicit_zero_is_migrated_too() {
        let mut doc = document("schema-version = 0\n[general]\nscrollback = 5000\n");
        let report = migrate_document(&mut doc, &PathBuf::from("config.toml")).unwrap();
        assert_eq!(report.from, 0);
        assert_eq!(doc.get("schema-version").unwrap().as_integer(), Some(1));
        assert_eq!(doc["general"]["scrollback"].as_integer(), Some(5000));
    }

    #[test]
    fn current_documents_are_left_alone() {
        let source = "schema-version = 1\n[font]\nsize = 9.0\n";
        let mut doc = document(source);
        let report = migrate_document(&mut doc, &PathBuf::from("config.toml")).unwrap();
        assert!(!report.migrated());
        assert!(report.steps.is_empty());
        assert_eq!(doc.to_string(), source);
    }

    #[test]
    fn newer_documents_are_unsupported_and_untouched() {
        let source = "schema-version = 9\n[font]\nsize = 9.0\n";
        let mut doc = document(source);
        let error = migrate_document(&mut doc, &PathBuf::from("config.toml")).unwrap_err();
        assert!(matches!(error, ConfigError::UnsupportedSchemaVersion(9)));
        assert_eq!(doc.to_string(), source);
    }

    #[test]
    fn malformed_schema_version_is_a_parse_error() {
        let mut doc = document("schema-version = \"one\"\n");
        let error = migrate_document(&mut doc, &PathBuf::from("config.toml")).unwrap_err();
        assert!(matches!(error, ConfigError::Parse { .. }));
    }

    #[test]
    fn negative_schema_version_is_a_parse_error() {
        let mut doc = document("schema-version = -1\n");
        let error = migrate_document(&mut doc, &PathBuf::from("config.toml")).unwrap_err();
        assert!(matches!(error, ConfigError::Parse { .. }));
    }
}
