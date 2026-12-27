//! Atomic, comment-preserving writes of `config.toml`.
//!
//! The file is canonical (ADR 02): a save reads the existing document, migrates it, merges
//! only the edited values and replaces the file through a temporary file in the same
//! directory. Comments, unknown keys and unrelated values survive. A file that cannot be
//! read or parsed, or that declares a newer schema version, is never overwritten.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use toml_edit::{Array, DocumentMut, Item, TableLike};

use crate::ConfigError;
use crate::schema::PartialConfig;
use crate::schema::migrate::{MigrationReport, migrate_document};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Outcome of a successful save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveReport {
    pub path: PathBuf,
    /// Schema migration applied before writing (`from == to` when the file was current).
    pub migration: MigrationReport,
    /// Copy of the previous file, kept when its content changed.
    pub backup: Option<PathBuf>,
    /// False when the serialized document equals what was already on disk.
    pub written: bool,
}

/// Merge `edits` into `path`, migrating an old file and preserving comments and unknown keys.
///
/// Only fields set in `edits` are touched; keybindings merge by chord instead of replacing
/// the map, and `schema-version` is owned by the migration chain. The original file is left
/// untouched on any error.
pub fn save(path: &Path, edits: &PartialConfig) -> Result<SaveReport, ConfigError> {
    let existing = match std::fs::read_to_string(path) {
        Ok(source) => Some(source),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(ConfigError::Io(error)),
    };
    let mut document = match &existing {
        Some(source) => source
            .parse::<DocumentMut>()
            .map_err(|error| ConfigError::Parse {
                path: path.to_path_buf(),
                message: error.message().to_owned(),
            })?,
        None => DocumentMut::new(),
    };
    let migration = migrate_document(&mut document, path)?;
    apply_edits(&mut document, edits).map_err(|message| ConfigError::Parse {
        path: path.to_path_buf(),
        message,
    })?;
    let serialized = document.to_string();

    if existing.as_deref() == Some(serialized.as_str()) {
        return Ok(SaveReport {
            path: path.to_path_buf(),
            migration,
            backup: None,
            written: false,
        });
    }

    let backup = match &existing {
        Some(previous) => {
            let backup = backup_path(path);
            std::fs::write(&backup, previous)?;
            Some(backup)
        }
        None => None,
    };
    atomic_write(path, serialized.as_bytes())?;

    Ok(SaveReport {
        path: path.to_path_buf(),
        migration,
        backup,
        written: true,
    })
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    PathBuf::from(name)
}

/// Write `contents` to `path` through a temporary file in the same directory.
fn atomic_write(path: &Path, contents: &[u8]) -> Result<(), ConfigError> {
    atomic_write_with_mode(path, contents, None, None).map_err(ConfigError::Io)
}

/// Atomic write shared by the configuration and the private session state.
///
/// `file_mode`/`dir_mode` are Unix permissions applied to the temporary file (before the
/// rename) and the parent directory; `None` keeps the configuration's behaviour of preserving
/// an existing file's permissions. The temporary file lives in the same directory so the
/// rename is atomic.
pub(crate) fn atomic_write_with_mode(
    path: &Path,
    contents: &[u8],
    file_mode: Option<u32>,
    dir_mode: Option<u32>,
) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    #[cfg(unix)]
    if let Some(mode) = dir_mode {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = dir_mode;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("config.toml"));
    let unique = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".{file_name}.tmp-{}-{unique}", std::process::id()));

    let result = (|| -> std::io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if let Some(mode) = file_mode {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(mode);
        }
        let mut file = options.open(&temp)?;
        if let Some(mode) = file_mode {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(mode))?;
            }
            #[cfg(not(unix))]
            let _ = mode;
        } else if let Ok(metadata) = std::fs::metadata(path) {
            std::fs::set_permissions(&temp, metadata.permissions())?;
        }
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)?;
        #[cfg(unix)]
        if let Ok(directory) = std::fs::File::open(parent) {
            let _ = directory.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn section<'a>(document: &'a mut DocumentMut, name: &str) -> Result<&'a mut dyn TableLike, String> {
    let item = document.entry(name).or_insert_with(toml_edit::table);
    item.as_table_like_mut()
        .ok_or_else(|| format!("`{name}` must be a table"))
}

fn child<'a>(table: &'a mut dyn TableLike, name: &str) -> Result<&'a mut dyn TableLike, String> {
    let item = table.entry(name).or_insert_with(toml_edit::table);
    item.as_table_like_mut()
        .ok_or_else(|| format!("`{name}` must be a table"))
}

fn apply_edits(document: &mut DocumentMut, edits: &PartialConfig) -> Result<(), String> {
    if let Some(general) = &edits.general {
        let table = section(document, "general")?;
        set_string_array(table, "include", &general.include);
        set_bool(table, "live-reload", general.live_reload);
        set_string(table, "shell", &general.shell);
        set_bool(table, "powershell-cwd", general.powershell_cwd);
        set_bool(table, "cmd-cwd", general.cmd_cwd);
        set_enum(table, "working-directory", general.working_directory)?;
        set_enum(table, "confirm-close", general.confirm_close)?;
        set_integer(
            table,
            "scrollback",
            general.scrollback.map(|value| value as i64),
        );
    }
    if let Some(window) = &edits.window {
        let table = section(document, "window")?;
        if let Some(padding) = &window.padding {
            let padding_table = child(&mut *table, "padding")?;
            set_integer(padding_table, "x", padding.x.map(i64::from));
            set_integer(padding_table, "y", padding.y.map(i64::from));
        }
        set_float(table, "opacity", window.opacity.map(f64::from));
        set_enum(table, "decorations", window.decorations)?;
        set_enum(table, "startup-mode", window.startup_mode)?;
    }
    if let Some(font) = &edits.font {
        let table = section(document, "font")?;
        set_string(table, "family", &font.family);
        set_float(table, "size", font.size.map(f64::from));
        set_float(table, "line-height", font.line_height.map(f64::from));
        set_bool(table, "ligatures", font.ligatures);
        set_string_array(table, "fallback", &font.fallback);
    }
    if let Some(ui) = &edits.ui {
        let table = section(document, "ui")?;
        set_enum(table, "language", ui.language)?;
        set_string(table, "theme", &ui.theme);
        set_string(table, "theme-dark", &ui.theme_dark);
        set_string(table, "theme-light", &ui.theme_light);
        set_enum(table, "tab-bar", ui.tab_bar)?;
        set_string(table, "accent", &ui.accent);
    }
    if let Some(notifications) = &edits.notifications {
        let table = section(document, "notifications")?;
        set_bool(table, "enabled", notifications.enabled);
        set_integer(
            table,
            "after-seconds",
            notifications.after_seconds.map(i64::from),
        );
        set_bool(table, "system", notifications.system);
    }
    if let Some(keybindings) = &edits.keybindings {
        let table = section(document, "keybindings")?;
        for (chord, action) in keybindings {
            table.insert(chord, toml_edit::value(action.as_str()));
        }
    }
    Ok(())
}

fn set_string(table: &mut dyn TableLike, key: &str, value: &Option<String>) {
    if let Some(value) = value {
        table.insert(key, toml_edit::value(value.as_str()));
    }
}

fn set_bool(table: &mut dyn TableLike, key: &str, value: Option<bool>) {
    if let Some(value) = value {
        table.insert(key, toml_edit::value(value));
    }
}

fn set_integer(table: &mut dyn TableLike, key: &str, value: Option<i64>) {
    if let Some(value) = value {
        table.insert(key, toml_edit::value(value));
    }
}

fn set_float(table: &mut dyn TableLike, key: &str, value: Option<f64>) {
    if let Some(value) = value {
        table.insert(key, toml_edit::value(value));
    }
}

fn set_string_array(table: &mut dyn TableLike, key: &str, value: &Option<Vec<String>>) {
    if let Some(values) = value {
        let mut array = Array::new();
        for value in values {
            array.push(value.as_str());
        }
        table.insert(key, Item::Value(toml_edit::Value::Array(array)));
    }
}

fn set_enum<T: serde::Serialize>(
    table: &mut dyn TableLike,
    key: &str,
    value: Option<T>,
) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    let serialized = serde_json::to_value(value).map_err(|error| error.to_string())?;
    let serde_json::Value::String(text) = serialized else {
        return Err(format!("`{key}` is not a string enum"));
    };
    table.insert(key, toml_edit::value(text));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{FontSection, GeneralSection};
    use crate::test_support::TempDir;
    use crate::{ConfigError, SCHEMA_VERSION};

    #[test]
    fn notifications_save_and_preserve_other_keys() {
        use crate::schema::NotificationsSection;
        let dir = TempDir::new("save-notifications");
        let path = dir.paths().config_file;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "schema-version = 1\n[font]\nsize = 9.0\n").unwrap();
        let edits = PartialConfig {
            notifications: Some(NotificationsSection {
                enabled: Some(true),
                after_seconds: Some(30),
                system: Some(false),
            }),
            ..Default::default()
        };
        save(&path, &edits).expect("saves");
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("enabled = true"), "{written}");
        assert!(written.contains("after-seconds = 30"), "{written}");
        assert!(written.contains("size = 9.0"), "{written}");
    }

    fn font_size(size: f32) -> PartialConfig {
        PartialConfig {
            font: Some(FontSection {
                size: Some(size),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn creates_the_file_and_its_directory() {
        let dir = TempDir::new("save-create");
        let path = dir.paths().config_file;
        let report = save(&path, &font_size(13.0)).expect("saves");
        assert!(report.written);
        assert!(report.backup.is_none());
        assert_eq!(report.migration.from, 0);
        assert_eq!(report.migration.to, SCHEMA_VERSION);
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("schema-version = 1"));
        assert!(written.contains("size = 13.0"));
    }

    #[test]
    fn preserves_comments_unknown_keys_and_keeps_one_backup() {
        let dir = TempDir::new("save-preserve");
        let path = dir.paths().config_file;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original =
            "# my comment\nschema-version = 1\n[general]\nbogus = true\n[font]\nsize = 9.0\n";
        std::fs::write(&path, original).unwrap();

        let report = save(&path, &font_size(12.0)).expect("saves");
        assert!(report.written);
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("# my comment"));
        assert!(written.contains("bogus = true"));
        assert!(written.contains("size = 12.0"));
        assert_eq!(
            std::fs::read_to_string(report.backup.unwrap()).unwrap(),
            original
        );

        // A second save replaces the single backup instead of piling up files.
        save(&path, &font_size(14.0)).expect("saves again");
        let entries: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            entries.iter().filter(|name| name.ends_with(".bak")).count(),
            1
        );
        assert_eq!(
            entries.iter().filter(|name| name.contains(".tmp-")).count(),
            0
        );
    }

    #[test]
    fn migrates_unversioned_files_without_losing_values() {
        let dir = TempDir::new("save-migrate");
        let path = dir.paths().config_file;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "[font]\nsize = 9.0\n").unwrap();

        let report = save(&path, &PartialConfig::default()).expect("saves");
        assert!(report.migration.migrated());
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("schema-version = 1"));
        assert!(written.contains("size = 9.0"));
        assert!(report.backup.is_some());
    }

    #[test]
    fn refuses_newer_schema_and_leaves_the_file_untouched() {
        let dir = TempDir::new("save-newer");
        let path = dir.paths().config_file;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = "schema-version = 99\n[font]\nsize = 9.0\n";
        std::fs::write(&path, original).unwrap();

        let error = save(&path, &font_size(12.0)).unwrap_err();
        assert!(matches!(error, ConfigError::UnsupportedSchemaVersion(99)));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        assert!(!backup_path(&path).exists());
    }

    #[test]
    fn refuses_unparsable_files_and_leaves_them_untouched() {
        let dir = TempDir::new("save-invalid");
        let path = dir.paths().config_file;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = "[font\nsize = 9.0\n";
        std::fs::write(&path, original).unwrap();

        let error = save(&path, &font_size(12.0)).unwrap_err();
        assert!(matches!(error, ConfigError::Parse { .. }));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        assert!(!backup_path(&path).exists());
    }

    #[test]
    fn keybindings_merge_by_chord() {
        let dir = TempDir::new("save-keybindings");
        let path = dir.paths().config_file;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "schema-version = 1\n[keybindings]\n\"ctrl+shift+x\" = \"close-tab\"\n",
        )
        .unwrap();

        let edits = PartialConfig {
            keybindings: Some(
                [("ctrl+shift+t".to_owned(), "new-tab".to_owned())]
                    .into_iter()
                    .collect(),
            ),
            ..Default::default()
        };
        save(&path, &edits).expect("saves");
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"ctrl+shift+x\" = \"close-tab\""));
        assert!(written.contains("\"ctrl+shift+t\" = \"new-tab\""));
    }

    #[test]
    fn setting_include_writes_an_array() {
        let dir = TempDir::new("save-include");
        let path = dir.paths().config_file;
        let edits = PartialConfig {
            general: Some(GeneralSection {
                include: Some(vec!["extra.toml".to_owned()]),
                ..Default::default()
            }),
            ..Default::default()
        };
        save(&path, &edits).expect("saves");
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("include = [\"extra.toml\"]"));
    }
}
