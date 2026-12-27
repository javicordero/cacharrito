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
    #[cfg(windows)]
    if config.powershell_cwd {
        enable_powershell_cwd(&mut shell);
    }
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
    #[cfg(windows)]
    if config.cmd_cwd {
        enable_cmd_cwd(&mut shell);
    }
    shell
}

#[cfg(windows)]
fn enable_cmd_cwd(shell: &mut ShellSpec) {
    let Some(name) = std::path::Path::new(&shell.program).file_name() else {
        return;
    };
    if !(name.eq_ignore_ascii_case("cmd") || name.eq_ignore_ascii_case("cmd.exe"))
        || !shell.args.iter().all(|arg| arg.eq_ignore_ascii_case("/d"))
    {
        return;
    }

    // cmd expands $E to ESC and $P to its current drive and path at each
    // prompt. Keep the existing visible prompt after the OSC terminator.
    const REPORT: &str = r"$E]9;9;$P$E\";
    let existing = shell
        .env
        .iter_mut()
        .rev()
        .find(|(key, _)| key.eq_ignore_ascii_case("PROMPT"));
    let mut prompt = existing
        .as_ref()
        .map(|(_, value)| value.clone())
        .or_else(|| std::env::var_os("PROMPT"))
        .unwrap_or_else(|| "$P$G".into());
    if !prompt.as_encoded_bytes().starts_with(REPORT.as_bytes()) {
        let mut wrapped = OsString::from(REPORT);
        wrapped.push(prompt);
        prompt = wrapped;
    }
    match existing {
        Some((_, value)) => *value = prompt,
        None => shell.env.push(("PROMPT".into(), prompt)),
    }
}

#[cfg(windows)]
fn enable_powershell_cwd(shell: &mut ShellSpec) {
    let Some(name) = std::path::Path::new(&shell.program)
        .file_name()
        .and_then(|s| s.to_str())
    else {
        return;
    };
    // Never append a command to a script, a non-interactive invocation or
    // a custom command line with unknown argument semantics.
    if !matches!(
        name.to_ascii_lowercase().as_str(),
        "pwsh" | "pwsh.exe" | "powershell" | "powershell.exe"
    ) || !shell
        .args
        .iter()
        .all(|arg| arg.eq_ignore_ascii_case("-NoLogo") || arg.eq_ignore_ascii_case("-NoProfile"))
    {
        return;
    }
    shell.args.extend(
        [
            "-NoExit",
            "-Command",
            include_str!("../../../../assets/shell-integration/windows-cwd.ps1"),
        ]
        .map(OsString::from),
    );
}

/// Split a shell command line into a program and its arguments.
///
/// POSIX-ish on Unix: whitespace separates words; single quotes keep everything literal;
/// double quotes keep spaces but honour backslash; a backslash escapes the next character.
///
/// On Windows the rules follow Windows command lines instead, so paths survive:
/// whitespace separates words, double quotes group words (and are removed), a backslash
/// is a literal character except `\"` inside quotes (a literal quote), and single
/// quotes have no special meaning. A quoted program path with spaces therefore parses
/// intact, where the POSIX rules would eat every backslash. Returns `None` for an
/// empty (or whitespace-only) line.
pub fn parse_command_line(line: &str) -> Option<ShellSpec> {
    parse_command_line_rules(line, cfg!(windows))
}

fn parse_command_line_rules(line: &str, windows: bool) -> Option<ShellSpec> {
    let mut words: Vec<OsString> = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut in_double_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_double_quotes {
            in_word = true;
            match ch {
                '"' => in_double_quotes = false,
                // Windows: backslash is literal except before a quote.
                '\\' if windows && chars.peek() == Some(&'"') => {
                    chars.next();
                    word.push('"');
                }
                // POSIX: backslash escapes the next character.
                '\\' if !windows => {
                    if let Some(escaped) = chars.next() {
                        word.push(escaped);
                    }
                }
                quoted => word.push(quoted),
            }
            continue;
        }
        match ch {
            ch if ch.is_whitespace() => {
                if in_word {
                    words.push(OsString::from(std::mem::take(&mut word)));
                    in_word = false;
                }
            }
            '\'' if !windows => {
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
                in_double_quotes = true;
            }
            '\\' if !windows => {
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

/// Windows default shell from already-discovered candidates, in priority order:
/// `pwsh` > Windows PowerShell > `%COMSPEC%` (cmd) > a bare `cmd.exe` lookup.
///
/// Kept platform-free so the priority is testable on any host; `pty::windows`
/// gathers the candidates. An empty `%COMSPEC%` counts as missing.
pub fn default_shell_from(
    pwsh: Option<PathBuf>,
    powershell: Option<PathBuf>,
    comspec: Option<OsString>,
) -> ShellSpec {
    if let Some(pwsh) = pwsh {
        return ShellSpec::new(pwsh).arg("-NoLogo");
    }
    if let Some(powershell) = powershell {
        return ShellSpec::new(powershell).arg("-NoLogo");
    }
    if let Some(comspec) = comspec.filter(|value| !value.is_empty()) {
        return ShellSpec::new(comspec);
    }
    ShellSpec::new(OsString::from("cmd.exe"))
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

    #[cfg(windows)]
    #[test]
    fn cmd_wraps_the_prompt_once_and_skips_commands() {
        let mut config = CoreConfig {
            shell: Some(r"C:\Windows\System32\CMD.EXE".into()),
            env: vec![("PROMPT".into(), "$T $G".into())],
            ..CoreConfig::default()
        };
        let mut shell = from_config(&config);
        enable_cmd_cwd(&mut shell);
        assert_eq!(shell.env.last().unwrap().1, r"$E]9;9;$P$E\$T $G");
        for line in ["cmd /c echo test", "cmd.exe /K script.cmd", "other.exe"] {
            config.shell = Some(line.into());
            assert_eq!(from_config(&config).env.last().unwrap().1, "$T $G");
        }
        config.shell = Some("cmd".into());
        config.cmd_cwd = false;
        assert_eq!(from_config(&config).env.last().unwrap().1, "$T $G");
    }

    #[cfg(windows)]
    #[test]
    fn cwd_hook_respects_opt_out_and_custom_commands() {
        for line in [
            "pwsh -File script.ps1",
            "powershell -Command exit",
            "pwsh -NonInteractive",
            "cmd.exe",
        ] {
            let config = CoreConfig {
                shell: Some(line.into()),
                ..CoreConfig::default()
            };
            assert_eq!(
                from_config(&config).args,
                parse_command_line(line).unwrap().args
            );
        }
        let mut config = CoreConfig {
            shell: Some(r#""C:\Program Files\PowerShell\7\PWSH.EXE" -NoLogo"#.into()),
            ..CoreConfig::default()
        };
        assert_eq!(from_config(&config).args[1], "-NoExit");
        config.powershell_cwd = false;
        assert_eq!(from_config(&config).args, ["-NoLogo"]);
    }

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
        // POSIX rules explicitly: parse_command_line follows the host
        // platform, where single quotes are literal on Windows.
        let shell =
            parse_command_line_rules("/bin/zsh --login -o 'brace expand'", false).expect("parsed");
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
        let shell =
            parse_command_line_rules(r#"sh -c "echo \"hi there\"" 'a b'"#, false).expect("parsed");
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
    fn windows_command_line_keeps_backslashes_in_quoted_program() {
        let shell =
            parse_command_line_rules(r#""C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo"#, true)
                .expect("parsed");
        assert_eq!(
            shell.program,
            OsString::from(r"C:\Program Files\PowerShell\7\pwsh.exe")
        );
        assert_eq!(shell.args, vec![OsString::from("-NoLogo")]);
    }

    #[test]
    fn windows_command_line_keeps_unquoted_backslashes_and_single_quotes_literal() {
        let shell =
            parse_command_line_rules(r"C:\tools\pwsh.exe -NoLogo 'a b'", true).expect("parsed");
        assert_eq!(shell.program, OsString::from(r"C:\tools\pwsh.exe"));
        assert_eq!(
            shell.args,
            vec![
                OsString::from("-NoLogo"),
                OsString::from("'a"),
                OsString::from("b'"),
            ]
        );
    }

    #[test]
    fn windows_escaped_quote_inside_double_quotes_is_a_literal_quote() {
        let shell = parse_command_line_rules(r#"a "b\"c" d"#, true).expect("parsed");
        assert_eq!(
            shell.args,
            vec![OsString::from("b\"c"), OsString::from("d")]
        );
    }

    #[test]
    fn windows_default_shell_prefers_pwsh_then_powershell_then_comspec() {
        let pwsh = default_shell_from(
            Some(PathBuf::from("pwsh.exe")),
            Some(PathBuf::from("powershell.exe")),
            Some(OsString::from("cmd.exe")),
        );
        assert_eq!(pwsh.program, OsString::from("pwsh.exe"));
        assert_eq!(pwsh.args, vec![OsString::from("-NoLogo")]);

        let powershell = default_shell_from(
            None,
            Some(PathBuf::from("powershell.exe")),
            Some(OsString::from("cmd.exe")),
        );
        assert_eq!(powershell.program, OsString::from("powershell.exe"));
        assert_eq!(powershell.args, vec![OsString::from("-NoLogo")]);

        // An empty %COMSPEC% is missing, so the bare lookup wins.
        let bare = default_shell_from(None, None, Some(OsString::new()));
        assert_eq!(bare.program, OsString::from("cmd.exe"));
        assert!(bare.args.is_empty());

        let comspec = default_shell_from(None, None, Some(OsString::from(r"C:\Windows\cmd.exe")));
        assert_eq!(comspec.program, OsString::from(r"C:\Windows\cmd.exe"));
        assert!(comspec.args.is_empty());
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
