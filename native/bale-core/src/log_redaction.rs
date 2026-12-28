//! What bale.log may hold (`app_log.rs` sends every line through here).
//!
//! Each pass does what the .NET regular expression above it does, with a scanner that reads the line once. They work on UTF-16
//! units, as .NET's regex does, so a lone surrogate passes through. A pass returns `None` when nothing matched, and the next one
//! reads its result. What .NET made of about a thousand lines is recorded in tests/fixtures/log-redaction.txt.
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

    /// What only a build with the debug server may keep, and what no build may.
    #[test]
    fn credentials_go_in_every_build() {
        for (line, masked) in [
            (
                "stream https://media.example.com/api/v2/stream/s/f?st=abc123&start=5",
                "stream https://media.example.com/api/v2/stream/s/f?st=[redacted]&start=5",
            ),
            (
                "hls /api/v2/playback/transcode/s1/st/abc123/master.m3u8 404",
                "hls /api/v2/playback/transcode/s1/st/[redacted]/master.m3u8 404",
            ),
            (
                "retry ?access_token=eyJ.x.y;refresh_token=r1 id_token=i2",
                "retry ?access_token=[redacted];refresh_token=[redacted] id_token=[redacted]",
            ),
            (
                "Authorization: Bearer eyJhbGciOi.payload.signature",
                "Authorization: [redacted]",
            ),
            (
                "headers authorization=abc, accept=*/*",
                "headers authorization=[redacted], accept=*/*",
            ),
            (
                "rejected Bearer abc.DEF-ghi_9~+/= after refresh",
                "rejected Bearer [redacted] after refresh",
            ),
            (
                r#"{"access_token":"abc","refresh_token": "def","expires_in":3600}"#,
                r#"{"access_token":"[redacted]","refresh_token":"[redacted]","expires_in":3600}"#,
            ),
            (
                "sig=1 signature=2 api_key=3 apikey=4 password=5 secret=6",
                "sig=[redacted] signature=[redacted] api_key=[redacted] apikey=[redacted] password=[redacted] secret=[redacted]",
            ),
        ] {
            assert_eq!(apply(mask_credentials, line), masked);
            // A release build keeps no more.
            let release = apply(for_production, line).replace(REDACTED, "");
            assert!(!release.contains("abc"), "{release}");
        }
    }

    #[test]
    fn ordinary_diagnostics_stay_as_they_are() {
        for line in [
            "back: key=GamepadB original=GamepadB",
            "player: transport key=179 play-pause",
            "frame: t=1234.5 pts=20000000 dur=417083 pos=1.958 lead=12 kind=video flags=0",
            "first=3 last=7 start=12 tokens are fine",
            "Launched 812 on Windows.Xbox, package 0.1.812.0, OS 10.0.26100.4652",
            "player: seek target=12.5 player=10.0 ranges=1 action=native",
            "HTTP 404 Not Found at 12:30:45",
            "at Bale.Xbox.PlayerPage.OnSeek() in PlayerPage.Seek.cs:line 42",
        ] {
            assert_eq!(apply(mask_credentials, line), line);
            assert_eq!(apply(for_production, line), line);
        }
    }

    #[test]
    fn a_release_build_drops_addresses_queries_and_servers() {
        for (line, redacted) in [
            (
                "Artwork 404 (https://media.example.com:8096/api/v2/images/item/abc/poster.jpg)",
                "Artwork 404 (https://[redacted])",
            ),
            (
                "open ms-appx:///Assets/x.png and http://192.0.2.20/x",
                "open ms-appx://[redacted] and http://[redacted]",
            ),
            (
                "range /api/v2/stream/s/f?st=abc&start=5 failed",
                "range /api/v2/stream/s/f?[redacted] failed",
            ),
            (
                "No connection could be made because the target machine actively refused it. (192.0.2.20:8096)",
                "No connection could be made because the target machine actively refused it. ([redacted]:8096)",
            ),
            (
                "No such host is known. (silo.example.com:443)",
                "No such host is known. ([redacted]:443)",
            ),
            (
                "discovered 198.51.100.7 and fe80 link",
                "discovered [redacted] and fe80 link",
            ),
            ("Was it /api/x? No.", "Was it /api/x? No."),
        ] {
            assert_eq!(apply(for_production, line), redacted);
        }
    }

    /// The fixture has a line for each: the text, then what is left of it in every build and in a release build. "=" stands for
    /// the same text, and \uXXXX for a unit that is no printable ASCII, or a space at the end of a text.
    #[test]
    fn every_recorded_line_is_masked_as_dotnet_did() {
        let read = |text: &str| {
            let mut units = Vec::new();
            let mut parts = text.split("\\u");
            units.extend(parts.next().unwrap().encode_utf16());
            for part in parts {
                units.push(u16::from_str_radix(&part[..4], 16).unwrap());
                units.extend(part[4..].encode_utf16());
            }
            units
        };
        let mut lines = 0;
        for line in include_str!("../tests/fixtures/log-redaction.txt").lines() {
            let [text, credentials, production] =
                line.split('\t').collect::<Vec<_>>().try_into().unwrap();
            let text = read(text);
            for (rule, expected) in [
                (mask_credentials as fn(&[u16]) -> _, credentials),
                (for_production, production),
            ] {
                let expected = (expected != "=").then(|| read(expected));
                assert_eq!(
                    rule(&text).filter(|masked| *masked != text),
                    expected,
                    "{line}"
                );
            }
            lines += 1;
        }
        assert_eq!(lines, 1096);
    }

    /// FNV-1a over whole texts, as the recording made it.
    struct Sum(u64);

    impl Sum {
        fn new() -> Self {
            Self(0xCBF2_9CE4_8422_2325)
        }

        fn add_unit(&mut self, unit: u64) {
            self.0 = (self.0 ^ unit).wrapping_mul(0x0100_0000_01B3);
        }

        fn add(&mut self, line: &[u16]) {
            for rule in [mask_credentials, for_production] {
                let masked = rule(line);
                for &unit in masked.as_deref().unwrap_or(line) {
                    self.add_unit(unit.into());
                }
                self.add_unit(0xF_FFFF);
            }
        }
    }

    /// Each unit where it decides: in and beside names, values, white space, digits and word boundaries.
    fn sum_of_units(units: impl Iterator<Item = u16>) -> u64 {
        let mut sum = Sum::new();
        for unit in units {
            for pattern in [
                "@st=a@b \"@token\"@:\"x\" to@en=1 authorization:@Ab@c @bearer@a@=",
                "@http://a@b /a@?b@ @1.2.3.@ @1.2.3.1@ @a.b:@ @a.b:1@ a.b@c:1",
            ] {
                let mark = u16::from(b'@');
                let line: Vec<u16> = pattern
                    .encode_utf16()
                    .map(|c| if c == mark { unit } else { c })
                    .collect();
                sum.add(&line);
            }
        }
        sum.0
    }

    #[test]
    fn every_unit_is_classed_as_dotnet_did() {
        // One for each eighth of the units.
        const RECORDED: [u64; 8] = [
            0x4647_5BAB_4EFD_5610,
            0x3B37_F76E_C27F_2C39,
            0xB08B_A3DA_2C87_0BA5,
            0x1892_96D7_B910_2325,
            0x642E_4C05_A810_A325,
            0x419F_9CFC_F8CB_45E5,
            0x7716_1AF4_979C_60D1,
            0x0224_0BF0_424E_1364,
        ];
        std::thread::scope(|threads| {
            for (eighth, recorded) in RECORDED.into_iter().enumerate() {
                threads.spawn(move || {
                    let first = eighth as u16 * 0x2000;
                    let sum = sum_of_units(first..=first + 0x1FFF);
                    assert_eq!(sum, recorded, "from {first:X}");
                });
            }
        });
    }

    #[test]
    fn very_long_lines_are_masked_as_dotnet_did() {
        let mut sum = Sum::new();
        for part in [
            "token",
            "\"token\" ",
            "authorization",
            "authorization ",
            "bearer ",
            "a://",
            "/?",
            "1.",
            "1.1.1.1 ",
            "a.",
            "a.b:1 ",
            "st=1 ",
            "/st",
            "/st/a",
            "\"",
            " ",
        ] {
            let line: Vec<u16> = part.repeat(20_000 / part.len()).encode_utf16().collect();
            sum.add(&line);
        }
        assert_eq!(sum.0, 0xC999_B324_18F8_06ED);
    }
}
