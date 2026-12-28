//! Where a subtitle file may come from. The address in a plan is the server's own text, and the request for it carries the
//! viewer's login: so it has to be one of silo-server's subtitle routes on that server, and nothing else
//! (subtitle_inventory_v3.go: `/stream/{session}/subtitles/{track}[.ext|/fonts]`, with the queries that
//! SubtitleStreamURLV3 and DownloadedSubtitleStreamURLV3 give it).

use crate::dotnet::format_fixed;
use crate::hls::{is_safe_path, split_url};
use crate::pgs_schedule::PgsRange;

const ROUTE: &str = "/api/v2/stream/";
/// The keys that say which window of a file is wanted.
const WINDOW: [&str; 3] = ["windowed", "position", "duration"];

/// The whole address of a plan's subtitle file or font bundle, if it is one.
pub fn resolve(raw: Option<&str>, server: &str) -> Option<String> {
    let raw = raw?.trim();
    // An absolute address isn't taken either, not even of the same server.
    if !raw.starts_with('/') || raw.starts_with("//") || raw.contains("://") || raw.contains('#') {
        return None;
    }
    let (path, query) = match raw.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (raw, None),
    };
    let is_allowed = is_subtitle_route(path) && is_safe_path(path) && query.is_none_or(is_query);
    if !is_allowed || !is_server(server) {
        return None;
    }
    let mut address = server.trim_end_matches('/').to_owned();
    push_escaped(&mut address, path);
    if let Some(query) = query {
        address.push('?');
        address.push_str(query);
    }
    Some(address)
}

/// The path of an address that [`resolve`] gave.
pub fn path_of(address: &str) -> &str {
    let path = split_url(address).map_or("", |(_, _, _, _, path)| path);
    path.split('?').next().unwrap_or_default()
}

/// The address of `range` of the .sup file at `address`, which may name another window already.
pub fn window(address: &str, range: PgsRange) -> String {
    let (file, query) = address.split_once('?').unwrap_or((address, ""));
    let is_kept = |pair: &&str| {
        let key = pair.split('=').next().unwrap_or_default();
        !pair.is_empty() && !WINDOW.contains(&key)
    };
    let mut pairs: Vec<&str> = query.split('&').filter(is_kept).collect();
    let position = format!("position={}", seconds(range.start));
    let duration = format!("duration={}", seconds(range.end - range.start));
    pairs.extend(["windowed=1", &position, &duration]);
    format!("{file}?{}", pairs.join("&"))
}

/// Thousandths at most, without zeros at the end.
fn seconds(value: f64) -> String {
    let text = format_fixed(value, 3);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub(crate) fn is_server(server: &str) -> bool {
    split_url(server).is_some_and(|(_, _, host, _, path)| {
        !host.is_empty() && !path.contains('?') && is_safe_path(path)
    })
}

/// Nothing lies deeper than a track's fonts.
fn is_subtitle_route(path: &str) -> bool {
    let Some(rest) = path.strip_prefix(ROUTE) else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    let (session, track) = match parts[..] {
        [session, "subtitles", track] | [session, "subtitles", track, "fonts"] => (session, track),
        _ => return false,
    };
    !session.is_empty() && !track.is_empty()
}

/// The keys that the server gives such an address, each once.
fn is_query(query: &str) -> bool {
    let mut seen = Vec::new();
    query.split('&').all(|pair| {
        let Some((key, value)) = pair.split_once('=') else {
            return false;
        };
        let is_new = !seen.contains(&key);
        seen.push(key);
        is_new && is_value(key, value)
    })
}

fn is_value(key: &str, value: &str) -> bool {
    let is_within = |longest| (1..=longest).contains(&value.len());
    match key {
        "file_id" | "downloaded_subtitle_id" | "embedded_stream_index" => {
            is_within(18) && value.bytes().all(|b| b.is_ascii_digit())
        }
        "position" => is_within(32) && decimal(value).is_some(),
        "duration" => {
            is_within(32) && decimal(value).is_some_and(|value| value > 0.0 && value <= 3600.0)
        }
        // `original` marks SubRip as the file has it.
        "windowed" | "original" => value == "1",
        // The SHA-256 of a file's path beside the film (subtitles.ExternalPathKey).
        "external_subtitle_key" => is_within(128) && value.bytes().all(|b| b.is_ascii_hexdigit()),
        _ => false,
    }
}

/// Digits and at most one point: no sign and no exponent.
fn decimal(value: &str) -> Option<f64> {
    let is_plain = value.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let value = value.parse::<f64>().ok().filter(|_| is_plain)?;
    value.is_finite().then_some(value)
}

/// Writes `path` as a request needs it: what may not stand in an address is escaped, and what needn't be escaped isn't.
pub(crate) fn push_escaped(address: &mut String, path: &str) {
    let bytes = path.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        at += 1;
        let escaped = (byte == b'%').then(|| hex_pair(&bytes[at..])).flatten();
        match escaped {
            Some(plain) if is_unreserved(plain) => address.push(plain.into()),
            Some(_) => address.push('%'),
            None if is_unreserved(byte) || b"/:@!$&'()*+,;=[]".contains(&byte) => {
                address.push(byte.into());
                continue;
            }
            None => {
                address.push_str(&format!("%{byte:02X}"));
                continue;
            }
        }
        if escaped.is_some_and(is_unreserved) {
            at += 2;
        }
    }
}

fn hex_pair(bytes: &[u8]) -> Option<u8> {
    let digits = bytes.get(..2)?;
    let value = |digit: u8| (digit as char).to_digit(16);
    u8::try_from(value(digits[0])? * 16 + value(digits[1])?).ok()
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~".contains(&byte)
}
