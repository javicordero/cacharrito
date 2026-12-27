//! OSC router: an incremental scanner for the OSC sequences Cacharrito owns.
//!
//! The engine's VT parser (\`vte\`) already understands many OSC commands, but
//! it only exposes a few of them as events and some policies (OSC 52, OSC 8)
//! belong to the terminal host. This router scans the same byte stream *before*
//! the parser, never rewrites it, and turns the sequences into
//! [\`TermEvent\`]s:
//!
//! | OSC | Meaning | Event |
//! |-----|---------|-------|
//! | 0, 2 | window title | [\`TermEvent::Title\`] |
//! | 7, 9;9 (Windows) | working directory | [\`TermEvent::WorkingDirectory\`] |
//! | 8 | hyperlink | [\`TermEvent::Hyperlink\`] |
//! | 52 | clipboard | [\`TermEvent::ClipboardStore\`] / [\`TermEvent::ClipboardLoad\`] |
//! | 133 | prompt marks | [\`TermEvent::PromptMark\`] |
//!
//! The scanner keeps its state between calls, so a sequence split at any byte
//! boundary (even one byte per call) produces exactly the same events as the
//! whole sequence at once. Payloads are capped: [\`OscLimits::payload\`] for
//! everything except OSC 52/8, which use [\`OscLimits::clipboard\`] and
//! [\`OscLimits::hyperlink\`]; oversized sequences are consumed and dropped.

use crate::{ClipboardTarget, Hyperlink, PromptMark, TermEvent};

/// Default payload cap for OSC sequences other than 52 and 8 (1 MiB).
pub const DEFAULT_PAYLOAD_LIMIT: usize = 1024 * 1024;

/// Default payload cap for OSC 52 and OSC 8 (8 MiB).
pub const DEFAULT_LARGE_PAYLOAD_LIMIT: usize = 8 * 1024 * 1024;

/// Payload caps for the OSC router, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OscLimits {
    /// Cap for OSC sequences other than 52/8.
    pub payload: usize,
    /// Cap for OSC 52 (clipboard) payloads.
    pub clipboard: usize,
    /// Cap for OSC 8 (hyperlink) payloads.
    pub hyperlink: usize,
}

impl Default for OscLimits {
    fn default() -> Self {
        Self {
            payload: DEFAULT_PAYLOAD_LIMIT,
            clipboard: DEFAULT_LARGE_PAYLOAD_LIMIT,
            hyperlink: DEFAULT_LARGE_PAYLOAD_LIMIT,
        }
    }
}

/// What the host allows an application to do with OSC 52.
///
/// The default is copy-only, mirroring \`alacritty_terminal\`'s own default: an
/// application may put text in the clipboard but cannot read it back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClipboardPolicy {
    /// Ignore OSC 52 in both directions.
    Deny,
    /// Allow stores, ignore loads.
    #[default]
    CopyOnly,
    /// Allow loads, ignore stores.
    PasteOnly,
    /// Allow both directions.
    CopyPaste,
}

impl ClipboardPolicy {
    /// Whether OSC 52 stores are allowed.
    pub const fn allows_copy(self) -> bool {
        matches!(self, Self::CopyOnly | Self::CopyPaste)
    }

    /// Whether OSC 52 loads are allowed.
    pub const fn allows_paste(self) -> bool {
        matches!(self, Self::PasteOnly | Self::CopyPaste)
    }
}

const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;
const C1_OSC: u8 = 0x9d;
const C1_ST: u8 = 0x9c;

/// Payload capacity kept between sequences. Bigger buffers (OSC 52 pastes,
/// long hyperlinks) are released when their sequence ends so the router does
/// not pin megabytes for the rest of the session.
const PAYLOAD_RETAIN_LIMIT: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    /// Saw ESC outside a sequence.
    Escape,
    /// Inside an OSC payload.
    Osc,
    /// Saw ESC inside an OSC payload (expects \`\\\` to terminate).
    OscEscape,
}

/// Incremental OSC scanner. Feed it every byte the VT parser sees, in order.
#[derive(Clone, Debug)]
pub struct OscRouter {
    state: State,
    payload: Vec<u8>,
    overflow: bool,
    policy: ClipboardPolicy,
    limits: OscLimits,
}

impl Default for OscRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl OscRouter {
    /// A router with the default clipboard policy (copy-only) and payload caps.
    pub fn new() -> Self {
        Self {
            state: State::Ground,
            payload: Vec::new(),
            overflow: false,
            policy: ClipboardPolicy::default(),
            limits: OscLimits::default(),
        }
    }

    /// The current OSC 52 policy.
    pub const fn policy(&self) -> ClipboardPolicy {
        self.policy
    }

    /// Change the OSC 52 policy. Takes effect for the next sequence.
    pub fn set_policy(&mut self, policy: ClipboardPolicy) {
        self.policy = policy;
    }

    /// The current payload caps.
    pub const fn limits(&self) -> OscLimits {
        self.limits
    }

    /// Change the payload caps.
    pub fn set_limits(&mut self, limits: OscLimits) {
        self.limits = limits;
    }

    /// True when no partial sequence is buffered.
    pub fn is_idle(&self) -> bool {
        self.state == State::Ground && self.payload.is_empty()
    }

    /// Drop any partial sequence and return to the ground state.
    pub fn reset(&mut self) {
        self.state = State::Ground;
        self.payload.clear();
        self.overflow = false;
        self.release_large_payload();
    }

    /// Scan \`bytes\` and return the events completed by them, in stream order.
    ///
    /// Bytes are only observed: the caller still feeds the same slice to the
    /// VT parser unchanged.
    pub fn advance(&mut self, bytes: &[u8]) -> Vec<TermEvent> {
        let mut events = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if self.state == State::Ground {
                // Ordinary text dominates the stream: skip ahead to the
                // next byte that can start a sequence instead of
                // dispatching the state machine per byte.
                match bytes[i..].iter().position(|&b| b == ESC || b == C1_OSC) {
                    Some(off) => i += off,
                    None => break,
                }
            }
            let byte = bytes[i];
            i += 1;
            match self.state {
                State::Ground => match byte {
                    ESC => self.state = State::Escape,
                    C1_OSC => self.begin(),
                    _ => {}
                },
                State::Escape => match byte {
                    b']' => self.begin(),
                    ESC => {}
                    _ => self.state = State::Ground,
                },
                State::Osc => match byte {
                    BEL | C1_ST => self.dispatch(&mut events),
                    ESC => self.state = State::OscEscape,
                    _ => self.push(byte),
                },
                State::OscEscape => {
                    if byte == b'\\' {
                        self.dispatch(&mut events);
                    } else {
                        // ESC without '\' aborts the OSC. The byte after it may
                        // already start a new sequence.
                        self.abort();
                        self.state = State::Ground;
                        match byte {
                            ESC => self.state = State::Escape,
                            C1_OSC => self.begin(),
                            _ => {}
                        }
                    }
                }
            }
        }
        events
    }

    fn begin(&mut self) {
        self.state = State::Osc;
        self.payload.clear();
        self.overflow = false;
    }

    fn abort(&mut self) {
        self.payload.clear();
        self.overflow = false;
        self.release_large_payload();
    }

    /// Cap that applies to the payload accumulated so far.
    fn cap(&self) -> usize {
        if self.payload.starts_with(b"52") {
            self.limits.clipboard
        } else if self.payload.starts_with(b"8;") {
            self.limits.hyperlink
        } else {
            self.limits.payload
        }
    }

    fn push(&mut self, byte: u8) {
        if self.overflow {
            return;
        }
        if self.payload.len() >= self.cap() {
            self.overflow = true;
            // Release the memory; the rest of the sequence is dropped.
            self.payload = Vec::new();
            return;
        }
        self.payload.push(byte);
    }

    fn dispatch(&mut self, events: &mut Vec<TermEvent>) {
        let overflow = std::mem::replace(&mut self.overflow, false);
        self.state = State::Ground;
        if !overflow {
            let (command, rest) = split_command(&self.payload);
            match command {
                Some(0) | Some(2) => {
                    events.push(TermEvent::Title(String::from_utf8_lossy(rest).into_owned()));
                }
                Some(7) => {
                    if let Some(directory) = working_directory(rest) {
                        events.push(TermEvent::WorkingDirectory(directory));
                    }
                }
                Some(8) => {
                    if let Some(event) = hyperlink(rest) {
                        events.push(event);
                    }
                }
                #[cfg(windows)]
                Some(9) => {
                    if let Some(directory) = windows_directory(rest) {
                        events.push(TermEvent::WorkingDirectory(directory.to_owned()));
                    }
                }
                Some(52) => self.clipboard(rest, events),
                Some(133) => {
                    if let Some(mark) = prompt_mark(rest) {
                        events.push(TermEvent::PromptMark(mark));
                    }
                }
                _ => {}
            }
        }
        // Reuse the buffer for the next sequence instead of reallocating it.
        self.payload.clear();
        self.release_large_payload();
    }

    /// Drop the payload buffer when a sequence grew it past the retain limit.
    fn release_large_payload(&mut self) {
        if self.payload.capacity() > PAYLOAD_RETAIN_LIMIT {
            self.payload = Vec::new();
        }
    }

    fn clipboard(&self, rest: &[u8], events: &mut Vec<TermEvent>) {
        let (targets, data) = match rest.iter().position(|&byte| byte == b';') {
            Some(index) => (&rest[..index], &rest[index + 1..]),
            None => (rest, &[][..]),
        };

        let mut selected = Vec::new();
        for &byte in targets {
            if let Some(target) = clipboard_target(byte) {
                selected.push(target);
            }
        }
        if selected.is_empty() {
            selected.push(ClipboardTarget::Clipboard);
        }

        if data == b"?" && self.policy.allows_paste() {
            for target in selected {
                events.push(TermEvent::ClipboardLoad { target });
            }
        } else if self.policy.allows_copy()
            && let Some(text) = decode_base64(data).and_then(|bytes| String::from_utf8(bytes).ok())
        {
            for target in selected {
                events.push(TermEvent::ClipboardStore {
                    target,
                    text: text.clone(),
                });
            }
        }
    }
}

fn split_command(payload: &[u8]) -> (Option<u32>, &[u8]) {
    let mut value: u32 = 0;
    let mut digits = 0;
    for (index, &byte) in payload.iter().enumerate() {
        match byte {
            b'0'..=b'9' => {
                value = value
                    .saturating_mul(10)
                    .saturating_add(u32::from(byte - b'0'));
                digits += 1;
            }
            b';' if digits > 0 => return (Some(value), &payload[index + 1..]),
            _ => return (None, payload),
        }
    }
    // No separator: the whole payload is the command (e.g. "2").
    if digits > 0 {
        (Some(value), &[])
    } else {
        (None, payload)
    }
}

fn clipboard_target(byte: u8) -> Option<ClipboardTarget> {
    match byte {
        b'c' => Some(ClipboardTarget::Clipboard),
        b'p' => Some(ClipboardTarget::Primary),
        b's' => Some(ClipboardTarget::Selection),
        _ => None,
    }
}

fn hyperlink(rest: &[u8]) -> Option<TermEvent> {
    let (params, uri) = match rest.iter().position(|&byte| byte == b';') {
        Some(index) => (&rest[..index], &rest[index + 1..]),
        None => (rest, &[][..]),
    };

    if uri.is_empty() {
        return Some(TermEvent::Hyperlink(None));
    }

    let id = params
        .split(|&byte| byte == b':')
        .find_map(|field| field.strip_prefix(b"id="))
        .map(|value| String::from_utf8_lossy(value).into_owned());

    Some(TermEvent::Hyperlink(Some(Hyperlink {
        uri: String::from_utf8_lossy(uri).into_owned(),
        id,
    })))
}

fn prompt_mark(rest: &[u8]) -> Option<PromptMark> {
    let kind = *rest.first()?;
    let payload = rest.get(1..).unwrap_or(&[]);
    match kind {
        // A, B and C may carry `;options`; the first field is all Cacharrito needs.
        b'A' => Some(PromptMark::PromptStart),
        b'B' => Some(PromptMark::CommandStart),
        b'C' => Some(PromptMark::CommandOutput),
        b'D' => {
            let code = payload
                .strip_prefix(b";")
                .and_then(|code| code.split(|&byte| byte == b';').next())
                .and_then(|code| std::str::from_utf8(code).ok())
                .and_then(|code| code.trim().parse::<i32>().ok());
            Some(PromptMark::CommandFinished(code))
        }
        _ => None,
    }
}

#[cfg(windows)]
fn windows_directory(rest: &[u8]) -> Option<&str> {
    let path = std::str::from_utf8(rest.strip_prefix(b"9;")?).ok()?;
    let path = path
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(path);
    // Reject relative paths, device namespaces and network shares before
    // the UI probes the directory. OSC 9;9 carries a literal path, not a URI.
    let bytes = path.as_bytes();
    (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
        && !path.contains('"')
        && !path.chars().any(char::is_control))
    .then_some(path)
}

fn working_directory(rest: &[u8]) -> Option<String> {
    let rest = rest.strip_prefix(b"file://")?;
    // A Windows drive path may arrive without an authority (`file://C:/Users/...`)
    // or with one (`file://host/C:/Users/...`); keep the drive in both cases.
    if rest.len() >= 2 && rest[0].is_ascii_alphabetic() && rest[1] == b':' {
        return Some(normalize_windows_drive(&percent_decode(rest)));
    }
    // Skip the (usually empty) authority and keep the absolute path.
    let slash = rest.iter().position(|&byte| byte == b'/')?;
    Some(normalize_windows_drive(&percent_decode(&rest[slash..])))
}

/// Strip the leading slash from `/C:/...` drive paths (the usual Windows OSC 7
/// shape, `file://host/C:/Users/...`): `/C:/...` is root-relative, not absolute,
/// on Windows, while `C:/...` names the drive. POSIX paths are untouched.
fn normalize_windows_drive(path: &str) -> String {
    let bytes = path.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        path[1..].to_owned()
    } else {
        path.to_owned()
    }
}

fn percent_decode(bytes: &[u8]) -> String {
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = hex_value(bytes[index + 1]);
            let low = hex_value(bytes[index + 2]);
            if let (Some(high), Some(low)) = (high, low) {
                out.push(high << 4 | low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Standard base64 decoder (RFC 4648, padding optional).
fn decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let mut accumulator: u32 = 0;
    let mut bits = 0;

    for &byte in input {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        accumulator = accumulator << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((accumulator >> bits) as u8);
            accumulator &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(router: &mut OscRouter, bytes: &[u8]) -> Vec<TermEvent> {
        router.advance(bytes)
    }

    #[test]
    fn title_with_bel_and_st() {
        let mut router = OscRouter::new();
        assert_eq!(
            collect(&mut router, b"\x1b]0;cacharrito\x07"),
            vec![TermEvent::Title("cacharrito".into())]
        );
        assert_eq!(
            collect(&mut router, b"\x1b]2;otro\x1b\\"),
            vec![TermEvent::Title("otro".into())]
        );
        // 8-bit OSC/ST (C1) is accepted too.
        assert_eq!(
            collect(&mut router, b"\x9d2;c1\x9c"),
            vec![TermEvent::Title("c1".into())]
        );
        assert!(router.is_idle());
    }

    #[test]
    fn split_at_every_byte_boundary() {
        let input = b"\x1b]8;id=abc;https://example.com/x\x1b\\\x1b]52;c;aGVsbG8=\x07";
        let mut whole = OscRouter::new();
        let expected = whole.advance(input);

        for split in 0..=input.len() {
            let mut router = OscRouter::new();
            let mut events = router.advance(&input[..split]);
            events.extend(router.advance(&input[split..]));
            assert_eq!(events, expected, "split at {split}");
        }

        let mut byte_by_byte = OscRouter::new();
        let mut events = Vec::new();
        for byte in input {
            events.extend(byte_by_byte.advance(std::slice::from_ref(byte)));
        }
        assert_eq!(events, expected);
    }

    #[test]
    fn clipboard_policy_gates_both_directions() {
        let store = b"\x1b]52;c;aGVsbG8=\x07";
        let load = b"\x1b]52;c;?\x07";

        let mut router = OscRouter::new();
        assert_eq!(
            collect(&mut router, store),
            vec![TermEvent::ClipboardStore {
                target: ClipboardTarget::Clipboard,
                text: "hello".into()
            }]
        );
        assert!(collect(&mut router, load).is_empty());

        router.set_policy(ClipboardPolicy::PasteOnly);
        assert!(collect(&mut router, store).is_empty());
        assert_eq!(
            collect(&mut router, load),
            vec![TermEvent::ClipboardLoad {
                target: ClipboardTarget::Clipboard
            }]
        );

        router.set_policy(ClipboardPolicy::Deny);
        assert!(collect(&mut router, store).is_empty());
        assert!(collect(&mut router, load).is_empty());

        router.set_policy(ClipboardPolicy::CopyPaste);
        assert_eq!(collect(&mut router, load).len(), 1);
    }

    #[test]
    fn clipboard_targets_and_invalid_base64() {
        let mut router = OscRouter::new();
        assert_eq!(
            collect(&mut router, b"\x1b]52;ps;aGVsbG8=\x07"),
            vec![
                TermEvent::ClipboardStore {
                    target: ClipboardTarget::Primary,
                    text: "hello".into()
                },
                TermEvent::ClipboardStore {
                    target: ClipboardTarget::Selection,
                    text: "hello".into()
                }
            ]
        );
        assert!(collect(&mut router, b"\x1b]52;c;***\x07").is_empty());
        assert!(collect(&mut router, b"\x1b]52;c;/w==\x07").is_empty()); // invalid UTF-8
    }

    #[test]
    fn hyperlink_id_and_close() {
        let mut router = OscRouter::new();
        assert_eq!(
            collect(&mut router, b"\x1b]8;id=42;https://cacharrito.dev\x1b\\"),
            vec![TermEvent::Hyperlink(Some(Hyperlink {
                uri: "https://cacharrito.dev".into(),
                id: Some("42".into())
            }))]
        );
        assert_eq!(
            collect(&mut router, b"\x1b]8;;\x1b\\"),
            vec![TermEvent::Hyperlink(None)]
        );
    }

    #[test]
    fn payload_caps_drop_oversized_sequences() {
        let mut router = OscRouter::new();
        router.set_limits(OscLimits {
            payload: 8,
            clipboard: 8,
            hyperlink: 8,
        });

        assert!(collect(&mut router, b"\x1b]2;0123456789\x07").is_empty());
        // The router recovers after an oversized sequence.
        assert_eq!(
            collect(&mut router, b"\x1b]2;ok\x07"),
            vec![TermEvent::Title("ok".into())]
        );
        // OSC 52 uses its own cap.
        router.set_limits(OscLimits {
            payload: 8,
            clipboard: 64,
            hyperlink: 8,
        });
        assert_eq!(collect(&mut router, b"\x1b]52;c;aGVsbG8=\x07").len(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn windows_osc_9_9_accepts_literal_local_paths_only() {
        let mut router = OscRouter::new();
        assert!(router.advance(b"\x1b]9;9;\"D:\\a ").is_empty());
        assert_eq!(
            router.advance("ñ;%20\"\x1b\\".as_bytes()),
            vec![TermEvent::WorkingDirectory("D:\\a ñ;%20".into())]
        );
        for invalid in [
            "4;1;10",
            "9;C:relative",
            "9;\\\\host\\share",
            "9;\"C:\\bad",
            "9;C:\\bad\n",
        ] {
            assert!(
                router
                    .advance(format!("\x1b]9;{invalid}\x07").as_bytes())
                    .is_empty()
            );
        }
    }

    #[test]
    fn windows_working_directory_keeps_the_drive_letter() {
        let mut router = OscRouter::new();
        // file://host/C:/... (PowerShell/Windows emitters) and file://C:/...
        // must both yield an absolute drive path, not a root-relative one.
        assert_eq!(
            collect(&mut router, b"\x1b]7;file://HOST/C:/Users/Javi%20X\x07"),
            vec![TermEvent::WorkingDirectory("C:/Users/Javi X".into())]
        );
        assert_eq!(
            collect(&mut router, b"\x1b]7;file://C:/Users/Javi\x07"),
            vec![TermEvent::WorkingDirectory("C:/Users/Javi".into())]
        );
        // A percent-encoded colon decodes to the same drive path.
        assert_eq!(
            working_directory(b"file:///c%3A/Users/Javi"),
            Some("c:/Users/Javi".into())
        );
        // POSIX paths are untouched.
        assert_eq!(
            working_directory(b"file://host/home/javi"),
            Some("/home/javi".into())
        );
    }

    #[test]
    fn working_directory_and_prompt_marks() {
        let mut router = OscRouter::new();
        assert_eq!(
            collect(&mut router, b"\x1b]7;file://host/home/javi%20c\x07"),
            vec![TermEvent::WorkingDirectory("/home/javi c".into())]
        );
        assert_eq!(
            collect(&mut router, b"\x1b]133;A\x07"),
            vec![TermEvent::PromptMark(PromptMark::PromptStart)]
        );
        assert_eq!(
            collect(&mut router, b"\x1b]133;D;130\x07"),
            vec![TermEvent::PromptMark(PromptMark::CommandFinished(Some(
                130
            )))]
        );
    }

    #[test]
    fn prompt_marks_cover_b_c_and_ignore_options() {
        let mut router = OscRouter::new();
        assert_eq!(
            collect(&mut router, b"\x1b]133;B;aid=1\x07"),
            vec![TermEvent::PromptMark(PromptMark::CommandStart)]
        );
        assert_eq!(
            collect(&mut router, b"\x1b]133;C;cmdline_url=file:///tmp\x07"),
            vec![TermEvent::PromptMark(PromptMark::CommandOutput)]
        );
        assert_eq!(
            collect(&mut router, b"\x1b]133;A;aid=7\x07"),
            vec![TermEvent::PromptMark(PromptMark::PromptStart)]
        );
        assert_eq!(
            collect(&mut router, b"\x1b]133;D;0;aid=7\x07"),
            vec![TermEvent::PromptMark(PromptMark::CommandFinished(Some(0)))]
        );
        assert_eq!(
            collect(&mut router, b"\x1b]133;D;aid=7\x07"),
            vec![TermEvent::PromptMark(PromptMark::CommandFinished(None))]
        );
    }

    #[test]
    fn prompt_marks_b_c_and_options_split_across_chunks() {
        let mut router = OscRouter::new();
        let mut events = Vec::new();
        for byte in
            b"\x1b]133;B;aid=1\x07\x1b]133;C;cmdline_url=file:///tmp\x07\x1b]133;D;2;aid=1\x07"
        {
            events.extend(collect(&mut router, &[*byte]));
        }
        assert_eq!(
            events,
            vec![
                TermEvent::PromptMark(PromptMark::CommandStart),
                TermEvent::PromptMark(PromptMark::CommandOutput),
                TermEvent::PromptMark(PromptMark::CommandFinished(Some(2))),
            ]
        );
    }

    #[test]
    fn osc_aborted_by_bare_escape() {
        let mut router = OscRouter::new();
        assert!(collect(&mut router, b"\x1b]0;dropped\x1bX").is_empty());
        assert_eq!(
            collect(&mut router, b"\x1b]0;kept\x07"),
            vec![TermEvent::Title("kept".into())]
        );
    }

    #[test]
    fn reset_drops_partial_sequence() {
        let mut router = OscRouter::new();
        router.advance(b"\x1b]0;par");
        assert!(!router.is_idle());
        router.reset();
        assert!(router.is_idle());
        assert_eq!(
            collect(&mut router, b"\x1b]0;ok\x07"),
            vec![TermEvent::Title("ok".into())]
        );
    }
}
