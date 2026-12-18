//! Cacharrito's own command-line arguments, separated from Rune's tooling flags.
//!
//! Rune consumes its own flags (`--scene`, `--snap`, ...) and leaves everything else in
//! `rune::extra_args()`; the updater consumes `--rune-update` and its helper flags before
//! this runs. Only `--working-directory DIR` and `--working-directory=DIR` are accepted.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Parsed Cacharrito arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cli {
    pub working_directory: Option<PathBuf>,
}

static ACTIVE: OnceLock<Cli> = OnceLock::new();

/// Store the arguments parsed once by `main` for the Rune app's `init`.
pub fn install(cli: Cli) {
    let _ = ACTIVE.set(cli);
}

/// Arguments parsed by `main`, or the defaults in tests that call the app directly.
pub fn current() -> Cli {
    ACTIVE.get().cloned().unwrap_or_default()
}

/// Parse Cacharrito arguments, resolving relative paths against the process directory.
pub fn parse(args: &[String]) -> Result<Cli, String> {
    let base = std::env::current_dir()
        .map_err(|error| format!("cannot determine the current directory: {error}"))?;
    parse_with_base(args, &base)
}

/// Parse Cacharrito arguments with an explicit base directory (used by tests).
pub fn parse_with_base(args: &[String], base: &Path) -> Result<Cli, String> {
    let mut working_directory = None;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        let raw = if arg == "--working-directory" {
            index += 1;
            args.get(index)
                .map(String::as_str)
                .ok_or_else(|| String::from("--working-directory needs a directory"))?
        } else if let Some(value) = arg.strip_prefix("--working-directory=") {
            value
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        };
        if raw.is_empty() {
            return Err(String::from(
                "--working-directory needs a non-empty directory",
            ));
        }
        working_directory = Some(resolve_directory(raw, base)?);
        index += 1;
    }
    Ok(Cli { working_directory })
}

fn resolve_directory(raw: &str, base: &Path) -> Result<PathBuf, String> {
    let candidate = Path::new(raw);
    let absolute = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base.join(candidate)
    };
    if !absolute.is_dir() {
        return Err(format!(
            "working directory `{raw}` does not exist or is not a directory"
        ));
    }
    std::fs::canonicalize(&absolute)
        .map_err(|error| format!("working directory `{raw}` is not accessible: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "cacharrito-cli-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn no_arguments_is_the_default() {
        let base = temp_dir("empty");
        assert_eq!(parse_with_base(&[], &base).unwrap(), Cli::default());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn both_working_directory_forms_resolve_absolute_and_relative() {
        let base = temp_dir("valid");
        let sub = base.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let canonical = std::fs::canonicalize(&sub).unwrap();

        let split = parse_with_base(&args(&["--working-directory", "sub"]), &base).unwrap();
        assert_eq!(
            split.working_directory.as_deref(),
            Some(canonical.as_path())
        );
        let joined = parse_with_base(
            &args(&[&format!("--working-directory={}", sub.display())]),
            &base,
        )
        .unwrap();
        assert_eq!(
            joined.working_directory.as_deref(),
            Some(canonical.as_path())
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn invalid_and_unexpected_arguments_are_rejected() {
        let base = temp_dir("invalid");
        let missing = base.join("missing");
        for values in [
            vec!["--working-directory"],
            vec!["--working-directory="],
            vec!["--working-directory", "missing-dir"],
            vec!["--working-directory", missing.to_str().unwrap()],
            vec![base.to_str().unwrap()],
            vec!["--bogus"],
        ] {
            assert!(
                parse_with_base(&args(&values), &base).is_err(),
                "accepted {values:?}"
            );
        }
        let _ = std::fs::remove_dir_all(base);
    }
}
