//! Plain-text link detection for one rendered terminal line.
//!
//! The detector is deliberately small and hand-written: no regex, no
//! scanning beyond the single line handed in, and it only ever runs when
//! the user Ctrl+clicks that line (the UI owns that gesture). It works
//! in character indices, never bytes, so wide and combining characters
//! before the link cannot shift the answer; mapping a terminal cell
//! column to a character index is the caller's job.
//!
//! What counts as a link:
//! - URLs with an explicit http:// or https:// scheme (and mailto:),
//!   with a non-empty host;
//! - file:// URIs (percent-decoded; only an empty or localhost authority
//!   resolves to a local path);
//! - absolute paths (/usr/bin/tool), home-relative paths (~/notes,
//!   expanded against the caller-supplied home directory), and relative
//!   paths containing a slash (src/main.rs, ./run.sh, ../shared/x).
//!
//! Bare domains (example.com), bare filenames (notes.txt) and any other
//! scheme (javascript:, data:, ftp:, ...) are not links here. Trailing
//! sentence punctuation and unmatched closing brackets are trimmed, so
//! "(see https://example.com/x)." opens exactly the URL.

use std::path::{Path, PathBuf};

/// A link found in plain terminal text. Relative paths stay relative:
/// resolving them against the pane working directory is the caller's
/// job (the detector has no session knowledge).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetectedLink {
    /// An http/https/mailto URL, exactly as written in the line.
    Url(String),
    /// A local filesystem path (absolute, home-expanded, or relative).
    LocalPath(PathBuf),
}

/// Find the link covering the character at char_index in line.
///
/// home expands a leading "~/" (pass None when HOME is unknown;
/// home-relative tokens then do not resolve). Returns None when the
/// click is outside any token, on trimmed trailing punctuation, or on a
/// token that is not an openable link under the rules above.
pub fn detect_link_at(line: &str, char_index: usize, home: Option<&Path>) -> Option<DetectedLink> {
    let chars: Vec<char> = line.chars().collect();
    if char_index >= chars.len() || is_break(chars[char_index]) {
        return None;
    }
    let mut start = char_index;
    while start > 0 && !is_break(chars[start - 1]) {
        start -= 1;
    }
    let mut end = char_index + 1;
    while end < chars.len() && !is_break(chars[end]) {
        end += 1;
    }
    // Leading punctuation glued to the token, e.g. "(https://..." or a
    // quoted path, is not part of the link.
    while start < end && matches!(chars[start], '(' | '[' | '{' | '<' | '"' | '\'' | '\u{60}') {
        start += 1;
    }
    end = trim_trailing(&chars, start, end);
    if char_index < start || char_index >= end {
        return None;
    }
    let token: String = chars[start..end].iter().collect();
    classify(&token, home)
}

fn is_break(ch: char) -> bool {
    ch.is_whitespace() || ch.is_control()
}

/// Trim sentence punctuation and unmatched closers from the right edge
/// of chars[start..end]. Returns the new end.
fn trim_trailing(chars: &[char], start: usize, mut end: usize) -> usize {
    while end > start {
        let ch = chars[end - 1];
        if matches!(ch, '.' | ',' | ';' | ':' | '!' | '?') {
            end -= 1;
            continue;
        }
        let opener = match ch {
            ')' => Some('('),
            ']' => Some('['),
            '}' => Some('{'),
            _ => None,
        };
        if let Some(open) = opener {
            let opens = chars[start..end].iter().filter(|&&c| c == open).count();
            let closes = chars[start..end].iter().filter(|&&c| c == ch).count();
            if closes > opens {
                end -= 1;
                continue;
            }
        }
        break;
    }
    end
}

fn classify(token: &str, home: Option<&Path>) -> Option<DetectedLink> {
    // A backslash anywhere makes the token ambiguous (Windows paths,
    // escapes); never guess at those.
    if token.contains('\\') {
        return None;
    }
    if let Some(scheme) = scheme_of(token) {
        let lower = scheme.to_ascii_lowercase();
        return match lower.as_str() {
            "http" | "https" => {
                valid_web_url(token, scheme.len()).then(|| DetectedLink::Url(token.to_owned()))
            }
            "mailto" => {
                let rest = &token[scheme.len() + 1..];
                (!rest.is_empty()).then(|| DetectedLink::Url(token.to_owned()))
            }
            "file" => file_uri_to_path(token).map(DetectedLink::LocalPath),
            // javascript:, data:, ftp:, ssh:, ... are never opened.
            _ => None,
        };
    }
    if let Some(rest) = token.strip_prefix("~/") {
        let home = home?;
        return Some(DetectedLink::LocalPath(home.join(rest)));
    }
    if token == "~" {
        return home.map(|h| DetectedLink::LocalPath(h.to_path_buf()));
    }
    if token.starts_with('/') {
        return Some(DetectedLink::LocalPath(PathBuf::from(token)));
    }
    let first = token.chars().next()?;
    if token.contains('/') && (first.is_ascii_alphanumeric() || first == '.' || first == '_') {
        return Some(DetectedLink::LocalPath(PathBuf::from(token)));
    }
    None
}

/// The scheme of token when a ':' appears before any '/', '?', or '#'
/// and the prefix is a valid scheme (letter, then letters, digits,
/// '+', '-', '.'). "12:30" therefore has no scheme.
fn scheme_of(token: &str) -> Option<&str> {
    let mut first = true;
    for (index, ch) in token.char_indices() {
        if ch == ':' {
            return (!first).then_some(&token[..index]);
        }
        if matches!(ch, '/' | '?' | '#') {
            return None;
        }
        let valid = if first {
            ch.is_ascii_alphabetic()
        } else {
            ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.')
        };
        if !valid {
            return None;
        }
        first = false;
    }
    None
}

/// http:// or https:// followed by a non-empty host.
fn valid_web_url(token: &str, scheme_len: usize) -> bool {
    let Some(rest) = token[scheme_len..].strip_prefix("://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.is_empty() && host.bytes().any(|b| b.is_ascii_alphanumeric())
}

/// Resolve a file:// URI to a local path.
///
/// Only an empty authority or localhost is local; any other host
/// returns None. Percent-escapes are decoded ('+' stays a plus), and a
/// query/fragment suffix is dropped.
pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri
        .get(..7)
        .filter(|p| p.eq_ignore_ascii_case("file://"))
        .map(|_| &uri[7..])?;
    let path_part: String = if rest.starts_with('/') {
        // file:///abs/path: authority is empty, the leading slash belongs
        // to the path. Keep the whole remainder.
        rest.to_owned()
    } else {
        // file://host/path: only an empty or localhost host is local.
        // The split eats the slash before the path; put it back.
        let (host, tail) = rest.split_once('/')?;
        if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
            return None;
        }
        format!("/{tail}")
    };
    let path_part = path_part.split(['?', '#']).next().unwrap_or_default();
    if path_part.is_empty() {
        return None;
    }
    let decoded = percent_decode(path_part);
    if decoded.is_empty() {
        return None;
    }
    Some(PathBuf::from(
        String::from_utf8_lossy(&decoded).into_owned(),
    ))
}

fn percent_decode(input: &str) -> Vec<u8> {
    fn hex(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex(bytes[index + 1]), hex(bytes[index + 2]))
        {
            out.push(hi * 16 + lo);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> Option<&'static Path> {
        Some(Path::new("/home/tester"))
    }

    /// Character index of the first occurrence of needle in line.
    fn at(line: &str, needle: &str) -> usize {
        let byte = line.find(needle).expect("needle in line");
        line[..byte].chars().count()
    }

    #[test]
    fn finds_web_url_at_any_offset_inside_it() {
        let line = "see https://example.com/a?b=1 end";
        for needle in ["https", "example", "com/a", "?b=1"] {
            let found = detect_link_at(line, at(line, needle), home());
            assert_eq!(
                found,
                Some(DetectedLink::Url("https://example.com/a?b=1".into())),
                "offset inside {needle}"
            );
        }
        let http = "visit http://127.0.0.1:8080/x";
        assert_eq!(
            detect_link_at(http, at(http, "127"), home()),
            Some(DetectedLink::Url("http://127.0.0.1:8080/x".into()))
        );
    }

    #[test]
    fn trims_glued_sentence_punctuation_and_unbalanced_closers() {
        let line = "(see https://example.com/x).";
        let found = detect_link_at(line, at(line, "example"), home());
        assert_eq!(
            found,
            Some(DetectedLink::Url("https://example.com/x".into()))
        );
        // Clicking the trimmed punctuation itself finds nothing.
        let dot = line.chars().count() - 1;
        assert_eq!(detect_link_at(line, dot, home()), None);
        let close = line.find(')').unwrap();
        let close_char = line[..close].chars().count();
        assert_eq!(detect_link_at(line, close_char, home()), None);
    }

    #[test]
    fn keeps_balanced_parentheses_inside_a_url() {
        let line = "https://example.com/a_(b) done";
        assert_eq!(
            detect_link_at(line, at(line, "a_("), home()),
            Some(DetectedLink::Url("https://example.com/a_(b)".into()))
        );
    }

    #[test]
    fn finds_absolute_relative_and_home_paths() {
        let line =
            "run /usr/local/bin/tool, then src/main.rs or ../shared/x.toml or ~/notes/todo.md";
        assert_eq!(
            detect_link_at(line, at(line, "/usr"), home()),
            Some(DetectedLink::LocalPath(PathBuf::from(
                "/usr/local/bin/tool"
            )))
        );
        assert_eq!(
            detect_link_at(line, at(line, "src/main"), home()),
            Some(DetectedLink::LocalPath(PathBuf::from("src/main.rs")))
        );
        assert_eq!(
            detect_link_at(line, at(line, "../shared"), home()),
            Some(DetectedLink::LocalPath(PathBuf::from("../shared/x.toml")))
        );
        assert_eq!(
            detect_link_at(line, at(line, "~/notes"), home()),
            Some(DetectedLink::LocalPath(PathBuf::from(
                "/home/tester/notes/todo.md"
            )))
        );
        let dot = "exec ./run.sh";
        assert_eq!(
            detect_link_at(dot, at(dot, "run"), home()),
            Some(DetectedLink::LocalPath(PathBuf::from("./run.sh")))
        );
    }

    #[test]
    fn home_paths_need_a_home_directory() {
        let line = "~/notes/todo.md";
        assert_eq!(detect_link_at(line, 2, None), None);
    }

    #[test]
    fn file_uris_decode_to_local_paths() {
        let line = "open file:///tmp/my%20file.txt";
        assert_eq!(
            detect_link_at(line, at(line, "file"), home()),
            Some(DetectedLink::LocalPath(PathBuf::from("/tmp/my file.txt")))
        );
        assert_eq!(
            file_uri_to_path("file://localhost/etc/hosts"),
            Some(PathBuf::from("/etc/hosts"))
        );
        assert_eq!(file_uri_to_path("file://evil.example/etc/hosts"), None);
        assert_eq!(
            file_uri_to_path("file:///tmp/a+b"),
            Some(PathBuf::from("/tmp/a+b")),
            "plus is literal in a file URI"
        );
    }

    #[test]
    fn wide_characters_before_the_link_do_not_shift_the_click() {
        // Char indices, not bytes or cells: two wide glyphs, a space,
        // then the URL.
        let line = "界界 https://example.com";
        assert_eq!(
            detect_link_at(line, at(line, "example"), home()),
            Some(DetectedLink::Url("https://example.com".into()))
        );
        assert_eq!(detect_link_at(line, at(line, "界界") + 1, home()), None);
    }

    #[test]
    fn clicks_outside_tokens_find_nothing() {
        let line = "hello   world";
        assert_eq!(detect_link_at(line, 2, home()), None);
        assert_eq!(detect_link_at(line, 5, home()), None);
        assert_eq!(detect_link_at(line, 99, home()), None);
        assert_eq!(detect_link_at("", 0, home()), None);
    }

    #[test]
    fn bare_words_and_domains_are_not_links() {
        assert_eq!(detect_link_at("notes.txt", 2, home()), None);
        assert_eq!(detect_link_at("example.com", 2, home()), None);
        assert_eq!(detect_link_at("hello world", 2, home()), None);
    }

    #[test]
    fn ambiguous_and_forbidden_tokens_do_not_open() {
        // A clock time is not a scheme and has no slash.
        let clock = "at 12:30 today";
        assert_eq!(detect_link_at(clock, at(clock, "12"), home()), None);
        // Non-allowlisted schemes never classify as openable.
        assert_eq!(detect_link_at("javascript:alert(1)", 3, home()), None);
        assert_eq!(detect_link_at("ftp://host/file", 5, home()), None);
        assert_eq!(detect_link_at("data:text/plain,hi", 5, home()), None);
        // Windows paths with backslashes are ambiguous here.
        assert_eq!(detect_link_at("C:\\Users\\tester", 3, home()), None);
        // mailto is the one extra scheme open_url admits.
        assert_eq!(
            detect_link_at("mailto:a@example.com", 3, home()),
            Some(DetectedLink::Url("mailto:a@example.com".into()))
        );
    }
}
