//! Shell discovery and the environment Cacharrito gives its children.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::CoreConfig;

/// Program, arguments, working directory and environment for one PTY child.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShellSpec {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(OsString, OsString)>,
}

impl ShellSpec {
    pub fn new(program: impl Into<OsString>) -> Self {
        Self {
            program: program.into(),
            ..Self::default()
        }
    }

    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn cwd(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }
}

/// Shell and environment derived from [`CoreConfig`].
///
/// `CoreConfig::shell` wins when set; a value like `/bin/zsh --login` is split into
/// program and arguments. Otherwise the platform default is used (passwd entry on Unix,
/// pwsh/powershell/cmd on Windows). The child starts in the current directory unless a
/// caller overrides [`ShellSpec::cwd`].
pub fn from_config(config: &CoreConfig) -> ShellSpec {
    let mut shell = match &config.shell {
        Some(line) => parse_command_line(line).unwrap_or_else(default_shell),
        None => default_shell(),
    };
    if shell.cwd.is_none()
        && let Ok(cwd) = std::env::current_dir()
    {
        shell = shell.cwd(cwd);
    }
    shell = shell
        .env("TERM", config.term.clone())
        .env("COLORTERM", "truecolor")
        .env("TERM_PROGRAM", "cacharrito")
        .env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
    for (key, value) in &config.env {
        shell = shell.env(key.clone(), value.clone());
    }
    shell
}

/// Split a shell command line into a program and its arguments.
///
/// POSIX-ish: whitespace separates words; single quotes keep everything literal; double
/// quotes keep spaces but honour backslash; a backslash escapes the next character.
/// Returns `None` for an empty (or whitespace-only) line.
pub fn parse_command_line(line: &str) -> Option<ShellSpec> {
    let mut words: Vec<OsString> = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match ch {
            ch if ch.is_whitespace() => {
                if in_word {
                    words.push(OsString::from(std::mem::take(&mut word)));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                for quoted in chars.by_ref() {
                    if quoted == '\'' {
                        break;
                    }
                    word.push(quoted);
                }
            }
            '"' => {
                in_word = true;
                while let Some(quoted) = chars.next() {
                    match quoted {
                        '"' => break,
                        '\\' => {
                            if let Some(escaped) = chars.next() {
                                word.push(escaped);
                            }
                        }
                        quoted => word.push(quoted),
                    }
                }
            }
            '\\' => {
                in_word = true;
                if let Some(escaped) = chars.next() {
                    word.push(escaped);
                }
            }
            ch => {
                in_word = true;
                word.push(ch);
            }
        }
    }
    if in_word {
        words.push(OsString::from(word));
    }
    let mut words = words.into_iter();
    let program = words.next()?;
    Some(ShellSpec::new(program).args(words))
}

/// Platform default shell.
#[cfg(unix)]
pub fn default_shell() -> ShellSpec {
    let program = super::unix::passwd_shell()
        .or_else(|| std::env::var_os("SHELL").filter(|shell| !shell.is_empty()))
        .unwrap_or_else(|| OsString::from("/bin/sh"));
    ShellSpec::new(program)
}

/// Platform default shell.
#[cfg(windows)]
pub fn default_shell() -> ShellSpec {
    super::windows::default_shell()
}

/// A WSL shell. `distro` `None` means the default distribution.
#[cfg(windows)]
pub fn wsl(distro: Option<&str>) -> ShellSpec {
    let mut spec = ShellSpec::new("wsl.exe");
    if let Some(distro) = distro {
        spec = spec.args(["-d", distro]);
    }
    spec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_environment_is_applied_last() {
        let config = CoreConfig {
            term: String::from("cacharrito"),
            env: vec![(String::from("TERM"), String::from("xterm"))],
            ..CoreConfig::default()
        };
        let shell = from_config(&config);
        assert_eq!(shell.env.last(), Some(&("TERM".into(), "xterm".into())));
        assert!(
            shell
                .env
                .iter()
                .any(|(key, value)| key == "TERM_PROGRAM" && value == "cacharrito")
        );
    }

    #[test]
    fn command_line_is_split_into_program_and_arguments() {
        let shell = parse_command_line("/bin/zsh --login -o 'brace expand'").expect("parsed");
        assert_eq!(shell.program, OsString::from("/bin/zsh"));
        assert_eq!(
            shell.args,
            vec![
                OsString::from("--login"),
                OsString::from("-o"),
                OsString::from("brace expand"),
            ]
        );
    }

    #[test]
    fn quotes_and_escapes_are_honoured() {
        let shell = parse_command_line(r#"sh -c "echo \"hi there\"" 'a b'"#).expect("parsed");
        assert_eq!(shell.program, OsString::from("sh"));
        assert_eq!(
            shell.args,
            vec![
                OsString::from("-c"),
                OsString::from("echo \"hi there\""),
                OsString::from("a b"),
            ]
        );
    }

    #[test]
    fn empty_command_line_has_no_shell() {
        assert!(parse_command_line("   ").is_none());
        assert!(parse_command_line("").is_none());
    }

    #[test]
    fn config_shell_keeps_arguments_and_sets_cwd() {
        let config = CoreConfig {
            shell: Some(String::from("/bin/zsh --login")),
            ..CoreConfig::default()
        };
        let shell = from_config(&config);
        assert_eq!(shell.program, OsString::from("/bin/zsh"));
        assert_eq!(shell.args, vec![OsString::from("--login")]);
        assert!(shell.cwd.is_some());
    }
}
