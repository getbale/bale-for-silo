//! Artwork addresses: `BrowseFeed.Resolve`, and which picture an address names (`ArtworkIdentity.Of`). .NET's `Uri`
//! writes an address in one normal form before anything compares it; [`Parts`] does the same for http addresses.

use std::sync::Arc;

use serde::{Serialize, Serializer};

/// An address a picture can be loaded from, and the picture it names. Cheap to copy.
#[derive(Clone, Debug)]
pub struct Address {
    url: Arc<str>,
    key: Arc<str>,
}

impl Address {
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Host and path without the signature, which rotates while the picture stays the same (`ArtworkIdentity.Of`).
    /// DiceBear avatars are generated from the query, so it stays in theirs.
    pub fn key(&self) -> &str {
        &self.key
    }
}

/// `Uri.Equals`: the same address in normal form, whatever its fragment.
impl PartialEq for Address {
    fn eq(&self, other: &Self) -> bool {
        self.url == other.url
            || self.key == other.key && Parts::of(&self.url) == Parts::of(&other.url)
    }
}

impl Serialize for Address {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.url)
    }
}

/// Turns the server's artwork addresses into ones that can be loaded.
pub struct Resolver {
    /// The server's address, ending in one slash.
    root: String,
}

impl Resolver {
    pub fn new(server: &str) -> Self {
        Self {
            root: format!("{}/", server.trim().trim_end_matches('/')),
        }
    }

    /// An absolute address as it came; everything else belongs to the server. An address nothing can load is absent.
    pub fn resolve(&self, url: Option<&str>) -> Option<Address> {
        let url = url.filter(|url| !url.is_empty())?;
        let trimmed = url.trim();
        let url = match scheme(trimmed) {
            Some(_) => trimmed.to_owned(),
            None => format!("{}{}", self.root, trimmed.trim_start_matches('/')),
        };
        let key = Parts::of(&url)?.key();
        Some(Address {
            url: url.into(),
            key: key.into(),
        })
    }
}

/// The scheme of an absolute address. One letter is a drive, not a scheme.
fn scheme(url: &str) -> Option<&str> {
    let (scheme, _) = url.split_once(':')?;
    let mut bytes = scheme.bytes();
    let starts = bytes.next().is_some_and(|b| b.is_ascii_alphabetic());
    let valid = bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
    (starts && valid && scheme.len() > 1).then_some(scheme)
}

#[derive(PartialEq, Eq)]
struct Parts {
    scheme: String,
    host: String,
    port: Option<u16>,
    path: String,
    query: String,
}

impl Parts {
    /// `scheme://host...` in normal form; `None` for anything else.
    fn of(url: &str) -> Option<Self> {
        let name = scheme(url)?;
        let rest = url[name.len()..].strip_prefix("://")?;
        let authority_end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
        let (authority, rest) = rest.split_at(authority_end);
        let host_and_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        // An IPv6 host has colons of its own, inside its brackets.
        let port_at = match host_and_port.rfind(':') {
            Some(at) if at > host_and_port.rfind(']').unwrap_or(0) => at,
            _ => host_and_port.len(),
        };
        let (host, port) = host_and_port.split_at(port_at);
        let host_char = |c: char| {
            c.is_alphanumeric() || matches!(c, '-' | '.' | '_' | '[' | ']' | ':') || !c.is_ascii()
        };
        if host.is_empty() || !host.chars().all(host_char) {
            return None;
        }
        let scheme = name.to_ascii_lowercase();
        let default_port = match scheme.as_str() {
            "http" => Some(80),
            "https" => Some(443),
            _ => None,
        };
        let port = match port.trim_start_matches(':') {
            "" => default_port,
            digits => Some(digits.parse().ok()?),
        };
        let rest = rest.split_once('#').map_or(rest, |(before, _)| before);
        let (path, query) = match rest.find('?') {
            Some(at) => rest.split_at(at),
            None => (rest, ""),
        };
        Some(Self {
            scheme,
            host: host.to_lowercase(),
            port,
            path: remove_dot_segments(&escape(&path.replace('\\', "/"))),
            query: escape(query),
        })
    }

    fn key(self) -> String {
        let mut key = self.host;
        let generated = key.ends_with("dicebear.com");
        key.push_str(&self.path);
        if generated {
            key.push_str(&self.query);
        }
        key
    }
}

/// One spelling for every escaped text: letters, digits and `-._~` never escaped, what isn't allowed in an address
/// always, and other escapes as they came.
fn escape(text: &str) -> String {
    // Almost every address is already in that form.
    if !text.contains('%') && text.bytes().all(is_plain) {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let mut output = String::with_capacity(text.len() + 16);
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        if byte != b'%' {
            push_byte(&mut output, byte);
            i += 1;
            continue;
        }
        let Some(value) = escaped_byte(&bytes[i..]) else {
            output.push_str("%25");
            i += 1;
            continue;
        };
        if value.is_ascii_alphanumeric() || matches!(value, b'-' | b'.' | b'_' | b'~') {
            output.push(char::from(value));
            i += 3;
        } else if let Some(length) = escaped_character(&bytes[i..]) {
            output.push_str(&text[i..i + 3 * length].to_ascii_uppercase());
            i += 3 * length;
        } else {
            output.push_str(&text[i..i + 3]);
            i += 3;
        }
    }
    output
}

fn is_plain(byte: u8) -> bool {
    byte.is_ascii_graphic()
        && !matches!(
            byte,
            b'"' | b'<' | b'>' | b'^' | b'`' | b'{' | b'|' | b'}' | b'\\'
        )
}

fn push_byte(output: &mut String, byte: u8) {
    if is_plain(byte) {
        output.push(char::from(byte));
    } else {
        output.push_str(&format!("%{byte:02X}"));
    }
}

/// The byte of a `%xx` at the start of `text`.
fn escaped_byte(text: &[u8]) -> Option<u8> {
    let [b'%', high, low, ..] = text else {
        return None;
    };
    let digit = |b: &u8| char::from(*b).to_digit(16);
    Some((digit(high)? * 16 + digit(low)?) as u8)
}

/// How many escaped bytes at the start of `text` make one character outside ASCII.
fn escaped_character(text: &[u8]) -> Option<usize> {
    let length = match escaped_byte(text)? {
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return None,
    };
    let mut character = [0; 4];
    for (index, byte) in character.iter_mut().take(length).enumerate() {
        *byte = escaped_byte(text.get(3 * index..)?)?;
    }
    std::str::from_utf8(&character[..length])
        .ok()
        .map(|_| length)
}

/// `/a/../b/./c` as `/b/c`; an empty path is the root.
fn remove_dot_segments(path: &str) -> String {
    if !path.contains("/.") {
        return if path.is_empty() { "/" } else { path }.to_owned();
    }
    let mut kept: Vec<&str> = Vec::new();
    let mut segments = path.split('/').skip(1).peekable();
    while let Some(segment) = segments.next() {
        let last = segments.peek().is_none();
        match segment {
            "." | ".." => {
                if segment == ".." {
                    kept.pop();
                }
                if last {
                    kept.push("");
                }
            }
            segment => kept.push(segment),
        }
    }
    format!("/{}", kept.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(url: &str) -> Option<Address> {
        Resolver::new("https://srv.example:8443/base/").resolve(Some(url))
    }

    fn key(url: &str) -> String {
        resolve(url).unwrap().key().to_owned()
    }

    #[test]
    fn relative_addresses_belong_to_the_server_and_absolute_ones_stay_as_they_came() {
        assert_eq!(
            resolve("/art/x.png?e=1").unwrap().url(),
            "https://srv.example:8443/base/art/x.png?e=1"
        );
        assert_eq!(resolve(" /art/x.png"), resolve("/art/x.png"));
        assert_eq!(resolve(" HTTPS://H/X?y ").unwrap().url(), "HTTPS://H/X?y");
        assert!(Resolver::new("https://s").resolve(None).is_none());
        for absent in [
            "",
            "https://",
            "https://a b/x",
            "https://h:99999/x",
            "data:,x",
        ] {
            assert!(resolve(absent).is_none(), "{absent}");
        }
    }

    // The expected keys are ArtworkIdentity.Of's; RustPortCatalogDifferentialTests compares random addresses.
    #[test]
    fn a_picture_is_its_host_and_path_in_normal_form() {
        assert_eq!(
            key("HTTPS://Art.Example:443/a b.png?sig=1#f"),
            "art.example/a%20b.png"
        );
        assert_eq!(
            key("https://h/%41%7e%2f%25%zz/%c3%bc/ü%ff"),
            "h/A~%2f%25%25zz/%C3%BC/%C3%BC%ff"
        );
        assert_eq!(key("https://h/a/../b/./c//d/%2e%2e"), "h/b/c//");
        assert_eq!(key("https://u:p@[::1]:80"), "[::1]/");
        assert_eq!(
            key("https://api.dicebear.com/9.x/png?seed=a b"),
            "api.dicebear.com/9.x/png?seed=a%20b"
        );
    }

    #[test]
    fn addresses_compare_in_normal_form() {
        assert_eq!(resolve("https://H/a b#x"), resolve("https://h:443/a%20b"));
        assert_ne!(resolve("https://h/a?x=1"), resolve("https://h/a?x=2"));
        assert_ne!(resolve("https://h/a"), resolve("https://h:8443/a"));
        assert_ne!(resolve("https://h/a"), resolve("http://h/a"));
    }
}
