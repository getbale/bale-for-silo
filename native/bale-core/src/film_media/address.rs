//! Where a film may come from. A plan's address is the server's own text, and the requests for it carry the viewer's
//! login: so it has to be one of silo-server's two media routes on that server. Bale never asks for media from elsewhere
//! (`authorized_media_origins_v1`), so even an absolute address of the same server is refused.

use crate::hls::is_safe_path;
use crate::player_subtitles::address::{is_server, push_escaped};

const ROUTES: [&str; 2] = ["/api/v2/stream/", "/api/v2/playback/transcode/"];

/// The whole address of a plan's film, if it is one.
pub fn resolve(raw: Option<&str>, server: &str) -> Option<String> {
    let raw = raw?.trim();
    if raw.starts_with("//") || raw.contains("://") || raw.contains('#') {
        return None;
    }
    let (path, query) = match raw.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (raw, None),
    };
    let is_film = ROUTES.iter().any(|route| path.starts_with(route)) && is_safe_path(path);
    if !is_film || !query.is_none_or(is_query) || !is_server(server) {
        return None;
    }
    let mut address = server.trim_end_matches('/').to_owned();
    push_escaped(&mut address, path);
    if let Some(query) = query {
        address.push('?');
        push_query(&mut address, query);
    }
    Some(address)
}

/// The keys the server gives a film's address, each at most once: the place where it starts, the session's own token
/// (a credential), and the word that a range past the start is to be refused (progressive_range_refusal_v1).
fn is_query(query: &str) -> bool {
    let mut seen = Vec::new();
    query.split('&').all(|pair| {
        let Some((key, value)) = pair.split_once('=') else {
            return false;
        };
        let (key, value) = (plain(key), plain(value));
        let is_new = !seen.contains(&key);
        let is_known = match key.as_slice() {
            b"seek" => std::str::from_utf8(&value).is_ok_and(is_seconds),
            b"st" => !String::from_utf8_lossy(&value).trim().is_empty(),
            b"remux_range" => value == b"refuse",
            _ => false,
        };
        seen.push(key);
        is_new && is_known
    })
}

fn is_seconds(value: &str) -> bool {
    let seconds = value.trim().parse::<f64>();
    seconds.is_ok_and(|seconds| seconds.is_finite() && seconds >= 0.0)
}

/// Without its escapes.
fn plain(text: &str) -> Vec<u8> {
    let digit = |byte: Option<&u8>| byte.and_then(|&byte| char::from(byte).to_digit(16));
    let bytes = text.as_bytes();
    let mut plain = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let escaped = digit(bytes.get(at + 1)).zip(digit(bytes.get(at + 2)));
        let escaped = escaped.and_then(|(high, low)| u8::try_from(high * 16 + low).ok());
        match escaped.filter(|_| byte == b'%') {
            Some(escaped) => {
                plain.push(escaped);
                at += 3;
            }
            None => {
                plain.push(byte);
                at += 1;
            }
        }
    }
    plain
}

/// A query may be signed, so only what can't stand in an address at all is changed.
fn push_query(address: &mut String, query: &str) {
    for byte in query.bytes() {
        if byte.is_ascii_graphic() && !b"\"<>\\^`{|}".contains(&byte) {
            address.push(byte.into());
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
}
