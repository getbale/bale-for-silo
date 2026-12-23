//! What bale.log may hold: port of `src/Bale.Core/Text/LogRedaction.cs` (slice 27 of `docs/rust-port.md`).
//!
//! Each pass replaces one of the C# original's regular expressions (quoted above it) with a scanner that reads the
//! line once. They work on UTF-16 units, as .NET's regex does, so a lone surrogate passes through. A pass returns
//! `None` when nothing matched, and the next one reads its result.
//!
//! Nothing here may log, panic with, or return as an error any part of a line.

use crate::dotnet::{is_regex_boundary_word, is_regex_digit};

const REDACTED: &str = "[redacted]";
/// The only character outside ASCII that .NET's `IgnoreCase | CultureInvariant` counts as an ASCII letter (k).
const KELVIN_SIGN: u16 = 0x212A;

/// Every build: credentials masked, nothing else changed. `None` when the line has none.
pub fn mask_credentials(text: &[u16]) -> Option<Vec<u16>> {
    run_passes(
        text,
        &[
            credential_parameters,
            credential_segments,
            credential_json,
            authorization_headers,
            bearer_tokens,
        ],
    )
}

/// Production builds: URLs and query strings first (whole), then credentials and addresses.
pub fn for_production(text: &[u16]) -> Option<Vec<u16>> {
    run_passes(
        text,
        &[
            absolute_urls,
            path_queries,
            credential_parameters,
            credential_segments,
            credential_json,
            authorization_headers,
            bearer_tokens,
            ipv4_addresses,
            hosts_with_port,
        ],
    )
}

type Pass = fn(&[u16]) -> Option<Vec<u16>>;

fn run_passes(text: &[u16], passes: &[Pass]) -> Option<Vec<u16>> {
    let mut masked: Option<Vec<u16>> = None;
    for pass in passes {
        if let Some(next) = pass(masked.as_deref().unwrap_or(text)) {
            masked = Some(next);
        }
    }
    masked
}

/// A pass's output: the line with ranges replaced, left to right.
struct Replacer<'a> {
    text: &'a [u16],
    output: Vec<u16>,
    copied: usize,
}

impl<'a> Replacer<'a> {
    fn new(text: &'a [u16]) -> Self {
        Self {
            text,
            output: Vec::new(),
            copied: 0,
        }
    }

    /// Puts `replacement` in place of the units from `from` to `to`.
    fn replace(&mut self, from: usize, to: usize, replacement: &str) {
        if self.output.is_empty() {
            self.output.reserve(self.text.len() + 64);
        }
        self.output.extend_from_slice(&self.text[self.copied..from]);
        self.output.extend(replacement.encode_utf16());
        self.copied = to;
    }

    fn finish(mut self) -> Option<Vec<u16>> {
        if self.copied == 0 {
            return None;
        }
        self.output.extend_from_slice(&self.text[self.copied..]);
        Some(self.output)
    }
}

// (?<![A-Za-z0-9_])((?:[A-Za-z0-9_]*token|st|sig|signature|api_key|apikey|password|secret))=[^&\s"'<>;,)\]]+
// The name can't hold '=' and starts after a non-name unit, so it is the whole run of name units before a '='.
fn credential_parameters(text: &[u16]) -> Option<Vec<u16>> {
    const NAMES: [&str; 7] = [
        "st",
        "sig",
        "signature",
        "api_key",
        "apikey",
        "password",
        "secret",
    ];
    let mut result = Replacer::new(text);
    let mut run_start = 0;
    let mut i = 0;
    while i < text.len() {
        if is_name(text[i]) {
            i += 1;
            continue;
        }
        let name = &text[run_start..i];
        if is(text[i], b'=') && (ends_with_token(name) || NAMES.iter().any(|n| equals(name, n))) {
            let value = i + 1;
            let end = run_end(text, value, |u| !is_space(u) && !is_any(u, b"&\"'<>;,)]"));
            if end > value {
                result.replace(value, end, REDACTED);
                i = end;
                run_start = end;
                continue;
            }
        }
        i += 1;
        run_start = i;
    }
    result.finish()
}

// (?<=/st/)[^/?\s"'<>;,)\]]+
// The stream grant in the path of Silo's transcode addresses: the entries of a playlist would lose it from a query.
fn credential_segments(text: &[u16]) -> Option<Vec<u16>> {
    let mut result = Replacer::new(text);
    let mut i = 0;
    while let Some(slash) = find(text, i, b'/') {
        // The next one to look at may be the '/' behind "st".
        i = slash + 1;
        if unit_is(text, i, b's') && unit_is(text, i + 1, b't') && unit_is(text, i + 2, b'/') {
            let value = i + 3;
            let end = run_end(text, value, |u| !is_space(u) && !is_any(u, b"/?\"'<>;,)]"));
            if end > value {
                result.replace(value, end, REDACTED);
            }
        }
    }
    result.finish()
}

// "([A-Za-z0-9_]*token|password|secret)"\s*:\s*"[^"]*"
fn credential_json(text: &[u16]) -> Option<Vec<u16>> {
    let mut result = Replacer::new(text);
    let mut i = 0;
    while let Some(quote) = find(text, i, b'"') {
        i = quote + 1;
        let name_end = run_end(text, i, is_name);
        let name = &text[i..name_end];
        if !unit_is(text, name_end, b'"')
            || !(ends_with_token(name) || equals(name, "password") || equals(name, "secret"))
        {
            continue;
        }
        let colon = run_end(text, name_end + 1, is_space);
        if !unit_is(text, colon, b':') {
            continue;
        }
        let value = run_end(text, colon + 1, is_space);
        if !unit_is(text, value, b'"') {
            continue;
        }
        if let Some(close) = find(text, value + 1, b'"') {
            result.replace(name_end, close + 1, "\":\"[redacted]\"");
            i = close + 1;
        }
    }
    result.finish()
}

// ((?:proxy-)?authorization\s*[:=]\s*)(?:[A-Za-z]+\s+)?[^\s,;"']+
// "proxy-" is kept either way, so it needs no check.
fn authorization_headers(text: &[u16]) -> Option<Vec<u16>> {
    const NAME: &str = "authorization";
    let is_value = |u| !is_space(u) && !is_any(u, b",;\"'");
    let mut result = Replacer::new(text);
    let mut i = 0;
    while i < text.len() {
        if !starts_with(&text[i..], NAME) {
            i += 1;
            continue;
        }
        i += NAME.len();
        let separator = run_end(text, i, is_space);
        if !unit_is(text, separator, b':') && !unit_is(text, separator, b'=') {
            continue;
        }
        let value = run_end(text, separator + 1, is_space);
        // A scheme word and the credentials after it, else the one word there is.
        let scheme_end = run_end(text, value, is_letter_ignore_case);
        let credentials = run_end(text, scheme_end, is_space);
        let mut end = value;
        if scheme_end > value && credentials > scheme_end {
            end = run_end(text, credentials, is_value);
            if end == credentials {
                end = value;
            }
        }
        if end == value {
            end = run_end(text, value, is_value);
        }
        if end > value {
            result.replace(value, end, REDACTED);
            i = end;
        }
    }
    result.finish()
}

// \b(bearer)\s+(?!\[redacted\])[A-Za-z0-9\-._~+/]+=*
// A '[' never starts a token, so the lookahead needs no check.
fn bearer_tokens(text: &[u16]) -> Option<Vec<u16>> {
    const NAME: &str = "bearer";
    let mut result = Replacer::new(text);
    let mut i = 0;
    while i < text.len() {
        if !starts_with(&text[i..], NAME) || (i > 0 && is_word(text[i - 1])) {
            i += 1;
            continue;
        }
        i += NAME.len();
        let token = run_end(text, i, is_space);
        let token_end = run_end(text, token, |u| is_name(u) || is_any(u, b"-.~+/"));
        if token > i && token_end > token {
            let end = run_end(text, token_end, |u| is(u, b'='));
            result.replace(i, end, " [redacted]");
            i = end;
        }
    }
    result.finish()
}

// \b([A-Za-z][A-Za-z0-9+.\-]*)://[^\s"'<>)\]]+
// The scheme can't hold ':', so it ends at the "://"; any start in the run of scheme units before it will do.
fn absolute_urls(text: &[u16]) -> Option<Vec<u16>> {
    let is_scheme = |u| is_alphanumeric(u) || is_any(u, b"+.-");
    let mut result = Replacer::new(text);
    let mut run_start = 0;
    let mut i = 0;
    while i < text.len() {
        if is_scheme(text[i]) {
            i += 1;
            continue;
        }
        if is(text[i], b':') && unit_is(text, i + 1, b'/') && unit_is(text, i + 2, b'/') {
            let has_scheme =
                (run_start..i).any(|at| is_letter(text[at]) && (at == 0 || !is_word(text[at - 1])));
            let address = i + 3;
            let end = run_end(text, address, |u| !is_space(u) && !is_any(u, b"\"'<>)]"));
            if has_scheme && end > address {
                result.replace(address, end, REDACTED);
                i = end;
                run_start = end;
                continue;
            }
        }
        i += 1;
        run_start = i;
    }
    result.finish()
}

// (?<=/[^\s?"'<>]*)\?[^\s"'<>)\]]+
fn path_queries(text: &[u16]) -> Option<Vec<u16>> {
    let mut result = Replacer::new(text);
    // Whether a '/' came before this unit with none of the units that end a path in between.
    let mut in_path = false;
    let mut i = 0;
    while i < text.len() {
        let unit = text[i];
        if is(unit, b'?') {
            let query = i + 1;
            if in_path {
                let end = run_end(text, query, |u| !is_space(u) && !is_any(u, b"\"'<>)]"));
                if end > query {
                    result.replace(query, end, REDACTED);
                }
            }
            in_path = false;
            // The units of a replaced query still count for the path of a '?' after it.
        } else if is(unit, b'/') {
            in_path = true;
        } else if is_space(unit) || is_any(unit, b"\"'<>") {
            in_path = false;
        }
        i += 1;
        while i < result.copied {
            if is(text[i], b'/') {
                in_path = true;
            } else if is(text[i], b'?') {
                in_path = false;
            }
            i += 1;
        }
    }
    result.finish()
}

// (?<![\d.])(?:(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.){3}(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(?![\d.])
// An octet ends at a '.' or a non-digit, so it is always a whole run of digits.
fn ipv4_addresses(text: &[u16]) -> Option<Vec<u16>> {
    let mut result = Replacer::new(text);
    let mut i = 0;
    while i < text.len() {
        if !is_digit(text[i]) && !is(text[i], b'.') {
            i += 1;
            continue;
        }
        if let Some(end) = ipv4_end(text, i) {
            result.replace(i, end, REDACTED);
        }
        i = run_end(text, i, |u| is_digit(u) || is(u, b'.'));
    }
    result.finish()
}

/// Where the address that starts at `start` ends, if the run of digits and dots there is one.
fn ipv4_end(text: &[u16], start: usize) -> Option<usize> {
    let mut at = start;
    for octet in 0..4 {
        if octet > 0 {
            if !unit_is(text, at, b'.') {
                return None;
            }
            at += 1;
        }
        let end = at
            + text[at..]
                .iter()
                .take(4)
                .take_while(|&&u| is_digit(u))
                .count();
        if !is_octet(&text[at..end]) {
            return None;
        }
        at = end;
    }
    (!unit_is(text, at, b'.')).then_some(at)
}

/// 0 to 255 without a leading zero. `\d` takes any script's digits; the ranges take ASCII ones only.
fn is_octet(digits: &[u16]) -> bool {
    let between = |unit: u16, low: u8, high: u8| (u16::from(low)..=u16::from(high)).contains(&unit);
    match *digits {
        [_] => true,
        [first, _] => between(first, b'1', b'9'),
        [first, second, third] => {
            is(first, b'1')
                || is(first, b'2')
                    && (between(second, b'0', b'4')
                        || is(second, b'5') && between(third, b'0', b'5'))
        }
        _ => false,
    }
}

// (?<![A-Za-z0-9.\-])(?=[A-Za-z0-9.\-]*[A-Za-z])[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)+:(\d{1,5})\b
// The host can't hold ':' and starts after a non-host unit, so it is a whole run of host units.
fn hosts_with_port(text: &[u16]) -> Option<Vec<u16>> {
    let is_host = |u| is_alphanumeric(u) || is_any(u, b".-");
    let mut result = Replacer::new(text);
    let mut i = 0;
    while i < text.len() {
        if !is_host(text[i]) {
            i += 1;
            continue;
        }
        let start = i;
        i = run_end(text, start, is_host);
        if !unit_is(text, i, b':') || !is_dotted_name(&text[start..i]) {
            continue;
        }
        let port = i + 1;
        let port_end = run_end(text, port, is_digit);
        let ends_there = text.get(port_end).is_none_or(|&u| !is_word(u));
        if (1..=5).contains(&(port_end - port)) && ends_there {
            result.replace(start, i, REDACTED);
            // An ASCII digit is a host unit too: what follows it can't start another host.
            i = if is_host(text[port_end - 1]) {
                run_end(text, port_end, is_host)
            } else {
                port_end
            };
        }
    }
    result.finish()
}

/// Two or more labels, none empty, with a letter somewhere.
fn is_dotted_name(host: &[u16]) -> bool {
    host.iter().any(|&u| is(u, b'.'))
        && host.iter().any(|&u| is_letter(u))
        && host.split(|&u| is(u, b'.')).all(|label| !label.is_empty())
}

fn is(unit: u16, ascii: u8) -> bool {
    unit == u16::from(ascii)
}

fn is_any(unit: u16, ascii: &[u8]) -> bool {
    ascii.iter().any(|&a| is(unit, a))
}

fn unit_is(text: &[u16], at: usize, ascii: u8) -> bool {
    text.get(at).is_some_and(|&u| is(u, ascii))
}

fn find(text: &[u16], from: usize, ascii: u8) -> Option<usize> {
    let found = text.get(from..)?.iter().position(|&u| is(u, ascii))?;
    Some(from + found)
}

/// The end of the run of units `matches` accepts that starts at `from` (`from` itself when there is none).
fn run_end(text: &[u16], from: usize, matches: impl Fn(u16) -> bool) -> usize {
    text[from..]
        .iter()
        .position(|&u| !matches(u))
        .map_or(text.len(), |length| from + length)
}

/// `[A-Za-z]`, case-sensitive.
fn is_letter(unit: u16) -> bool {
    u8::try_from(unit).is_ok_and(|b| b.is_ascii_alphabetic())
}

/// `[A-Za-z0-9]`, case-sensitive.
fn is_alphanumeric(unit: u16) -> bool {
    u8::try_from(unit).is_ok_and(|b| b.is_ascii_alphanumeric())
}

/// `[A-Za-z]` with IgnoreCase.
fn is_letter_ignore_case(unit: u16) -> bool {
    is_letter(unit) || unit == KELVIN_SIGN
}

/// `[A-Za-z0-9_]` with IgnoreCase.
fn is_name(unit: u16) -> bool {
    is_alphanumeric(unit) || is(unit, b'_') || unit == KELVIN_SIGN
}

/// `\s`; every white-space character is one UTF-16 unit.
fn is_space(unit: u16) -> bool {
    match u8::try_from(unit) {
        Ok(byte) if byte.is_ascii() => matches!(byte, b' ' | b'\t'..=b'\r'),
        _ => character(unit).is_some_and(char::is_whitespace),
    }
}

/// `\d`.
fn is_digit(unit: u16) -> bool {
    match u8::try_from(unit) {
        Ok(byte) if byte.is_ascii() => byte.is_ascii_digit(),
        _ => character(unit).is_some_and(is_regex_digit),
    }
}

/// A word character to `\b`.
fn is_word(unit: u16) -> bool {
    match u8::try_from(unit) {
        Ok(byte) if byte.is_ascii() => byte.is_ascii_alphanumeric() || byte == b'_',
        _ => character(unit).is_some_and(is_regex_boundary_word),
    }
}

/// `None` for a surrogate, which is no letter, digit or white space to .NET's regex.
fn character(unit: u16) -> Option<char> {
    char::from_u32(u32::from(unit))
}

/// Whether `text` starts with the lowercase ASCII `word`, ignoring case.
fn starts_with(text: &[u16], word: &str) -> bool {
    text.len() >= word.len()
        && word.bytes().zip(text).all(|(expected, &unit)| {
            is(unit, expected)
                || is(unit, expected.to_ascii_uppercase())
                || (expected == b'k' && unit == KELVIN_SIGN)
        })
}

fn equals(text: &[u16], word: &str) -> bool {
    text.len() == word.len() && starts_with(text, word)
}

fn ends_with_token(name: &[u16]) -> bool {
    name.len()
        .checked_sub("token".len())
        .is_some_and(|at| starts_with(&name[at..], "token"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(pass: fn(&[u16]) -> Option<Vec<u16>>, line: &str) -> String {
        let units: Vec<u16> = line.encode_utf16().collect();
        String::from_utf16(&pass(&units).unwrap_or(units)).unwrap()
    }

    // RustPortLogRedactionDifferentialTests compares every pass with .NET's regex; these pin the odd cases.
    #[test]
    fn credentials_go_in_every_form() {
        for (line, masked) in [
            (
                "?st=abc&start=5;my_TO\u{212A}EN=x=y,z",
                "?st=[redacted]&start=5;my_TO\u{212A}EN=[redacted],z",
            ),
            ("best=1 key=GamepadB st=", "best=1 key=GamepadB st="),
            (
                "/s1/st/abc/master.m3u8 /st/st/x, /st/ /ST/abc /st",
                "/s1/st/[redacted]/master.m3u8 /st/[redacted]/[redacted], /st/ /ST/abc /st",
            ),
            (
                "{\"a_token\" : \"x y\",\"token\":\"open",
                "{\"a_token\":\"[redacted]\",\"token\":\"open",
            ),
            (
                "Proxy-Authorization = Basic abc def",
                "Proxy-Authorization = [redacted] def",
            ),
            ("authorization: Basic , x", "authorization: [redacted] , x"),
            ("Bearer \t a.b== c", "Bearer [redacted] c"),
            ("forbearer abc Bearer", "forbearer abc Bearer"),
        ] {
            assert_eq!(apply(mask_credentials, line), masked);
        }
    }

    #[test]
    fn production_also_drops_servers() {
        for (line, masked) in [
            ("1http://a x+http://a)", "1http://a x+http://[redacted])"),
            ("/a?b/c?d /?", "/a?[redacted] /?"),
            (
                "at 255.249.1.0, 256.1.1.1 1.2.3.4.5 01.2.3.4",
                "at [redacted], 256.1.1.1 1.2.3.4.5 01.2.3.4",
            ),
            (
                "a.b:80 a..b:80 1.2:80 a.b:123456 a.b:80x",
                "[redacted]:80 a..b:80 1.2:80 a.b:123456 a.b:80x",
            ),
            ("a.b:\u{663}-c.d:5", "[redacted]:\u{663}[redacted]:5"),
            ("a.b:3-c.d:5", "[redacted]:3-c.d:5"),
        ] {
            assert_eq!(apply(for_production, line), masked);
        }
    }

    #[test]
    fn lone_surrogates_pass_and_unmatched_lines_are_not_copied() {
        let mut line: Vec<u16> = "\0 st=x".encode_utf16().collect();
        line[0] = 0xD800;
        let masked = mask_credentials(&line).unwrap();
        assert_eq!(masked[0], 0xD800);
        assert_eq!(mask_credentials(&line[..3]), None);
        assert_eq!(for_production(&[]), None);
    }
}
