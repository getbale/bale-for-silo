//! The address somebody types to sign in to a server: what is tried for it, and whether that is without encryption
//! (ServerSetupAddress.kt, CleartextConsentStore.kt).

use std::net::{Ipv4Addr, Ipv6Addr};

use sha2::{Digest, Sha256};

/// Where a Silo server listens when nothing stands before it.
const SILO_PORT: u16 = 8090;

/// Advanced's choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scheme {
    /// The one that was typed; else HTTPS first, then HTTP.
    #[default]
    Auto,
    Https,
    Http,
}

/// Why there is no address to try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unusable {
    NoHost,
    NotAnAddress,
    /// `in_its_field`: it is the port of the Port field that is wrong. A port that stands in the address is the address's.
    Port {
        in_its_field: bool,
    },
}

impl Unusable {
    pub fn text(self) -> &'static str {
        match self {
            Self::NoHost => "Please enter a server host.",
            Self::NotAnAddress => "Enter a valid server address.",
            Self::Port { .. } => "Port must be a number between 1 and 65535.",
        }
    }
}

/// The addresses to try, in their order, each without a slash at its end. `port` is the Port field's.
pub fn candidates(typed: &str, scheme: Scheme, port: &str) -> Result<Vec<String>, Unusable> {
    let typed = Typed::read(typed)?;
    // A port in the address wins over the field, also one that is the scheme's own.
    let port = match typed.port {
        Some(port) => port_number(port, false)?,
        None => port_number(port, true)?,
    };
    let schemes: &[&str] = match (scheme, typed.scheme) {
        (Scheme::Https, _) | (Scheme::Auto, Some("https")) => &["https"],
        (Scheme::Http, _) | (Scheme::Auto, Some(_)) => &["http"],
        (Scheme::Auto, None) => &["https", "http"],
    };
    let tried = schemes.iter().map(|scheme| typed.address(scheme, port));
    let mut tried: Vec<_> = tried.collect();
    if scheme == Scheme::Auto && typed.scheme.is_none() && port.is_none() {
        tried.push(typed.address("http", Some(SILO_PORT)));
    }
    Ok(tried)
}

/// What is typed is sure to be asked without encryption. Auto that only falls back to that isn't.
pub fn uses_cleartext(typed: &str, scheme: Scheme, port: &str) -> bool {
    match scheme {
        _ if typed.trim().is_empty() => false,
        Scheme::Http => true,
        Scheme::Https => false,
        Scheme::Auto => candidates(typed, scheme, port)
            .is_ok_and(|tried| matches!(&tried[..], [only] if only.starts_with("http://"))),
    }
}

/// What stands for an address without encryption in the list of those that the viewer agreed to: its scheme, host and
/// port, whatever the path. None: the address is encrypted.
pub fn http_origin_digest(server: &str) -> Option<String> {
    let origin = server.to_lowercase().strip_prefix("http://").map(|rest| {
        rest.split(['/', '?', '#'])
            .next()
            .unwrap_or_default()
            .to_owned()
    })?;
    let origin = origin.strip_suffix(":80").unwrap_or(&origin);
    let digest = Sha256::digest(format!("http://{origin}").as_bytes());
    Some(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The parts of what was typed.
struct Typed<'a> {
    /// `http` or `https`; None: none was typed.
    scheme: Option<&'static str>,
    host: String,
    /// What follows the host's colon, whatever it is.
    port: Option<&'a str>,
    /// Without a slash at its end.
    path: String,
}

impl<'a> Typed<'a> {
    fn read(typed: &'a str) -> Result<Self, Unusable> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Err(Unusable::NoHost);
        }
        let not_an_address = Err(Unusable::NotAnAddress);
        if typed.contains(|c: char| c.is_whitespace() || c.is_control()) {
            return not_an_address;
        }
        let (scheme, rest) = match typed.split_once("://") {
            None => (None, typed),
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => (Some("https"), rest),
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => (Some("http"), rest),
            Some(_) => return not_an_address,
        };
        let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
        let (authority, path) = rest.split_at(end);
        let colon = match authority.find(']') {
            Some(end) => end + 1,
            None => authority.find(':').unwrap_or(authority.len()),
        };
        let (host, port) = authority.split_at(colon);
        let port = match port.strip_prefix(':') {
            // Beyond any port it isn't an address at all; 0 is a port, though not one to connect to.
            Some(port) if !port.is_empty() && port.parse::<u16>().is_err() => {
                return not_an_address;
            }
            None if !port.is_empty() => return not_an_address,
            port => port,
        };
        let Some(host) = host_name(host) else {
            return not_an_address;
        };
        Ok(Self {
            scheme,
            host,
            port,
            path: clean_path(path),
        })
    }

    fn address(&self, scheme: &str, port: Option<u16>) -> String {
        let own = if scheme == "https" { 443 } else { 80 };
        let port = port.filter(|port| *port != own);
        let port = port.map_or_else(String::new, |port| format!(":{port}"));
        format!("{scheme}://{}{port}{}", self.host, self.path)
    }
}

/// A host's name or address as it is compared. None: it can't be one, as with a user's name before it.
fn host_name(host: &str) -> Option<String> {
    if let Some(address) = host.strip_prefix('[') {
        let address: Ipv6Addr = address.strip_suffix(']')?.parse().ok()?;
        return Some(format!("[{address}]"));
    }
    if let Ok(address) = host.parse::<Ipv4Addr>() {
        return Some(address.to_string());
    }
    let is_label = |label: &str| {
        (1..=63).contains(&label.len())
            && label
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
    };
    let labels = host.strip_suffix('.').unwrap_or(host);
    labels.split('.').all(is_label).then(|| host.to_lowercase())
}

/// The path of an address, without its query, and without the slash at its end.
fn clean_path(path: &str) -> String {
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let mut kept: Vec<String> = Vec::new();
    for segment in path.split(['/', '\\']).skip(1) {
        match segment {
            "." => {}
            ".." => _ = kept.pop(),
            _ => kept.push(escaped(segment)),
        }
    }
    let path: String = kept.iter().map(|segment| format!("/{segment}")).collect();
    path.trim_end_matches('/').to_owned()
}

/// What can't stand in an address, as its UTF-8 bytes in hex.
fn escaped(segment: &str) -> String {
    let mut text = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii() && !b"\"<>^`{|}".contains(&byte) {
            text.push(char::from(byte));
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

fn port_number(port: &str, in_its_field: bool) -> Result<Option<u16>, Unusable> {
    let port = port.trim();
    if port.is_empty() {
        return Ok(None);
    }
    let is_number = port.bytes().all(|byte| byte.is_ascii_digit());
    let number = port.parse().ok().filter(|port| is_number && *port > 0);
    number.map(Some).ok_or(Unusable::Port { in_its_field })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tried(typed: &str) -> Vec<String> {
        candidates(typed, Scheme::Auto, "").unwrap()
    }

    #[test]
    fn a_bare_host_is_tried_with_https_then_http_then_silos_port() {
        assert_eq!(
            tried("  EXAMPLE.com/Prefix/  "),
            [
                "https://example.com/Prefix",
                "http://example.com/Prefix",
                "http://example.com:8090/Prefix"
            ]
        );
    }

    #[test]
    fn a_scheme_and_a_port_are_taken_from_the_address_first() {
        for (typed, scheme, port, expected) in [
            ("http://example.com", Scheme::Auto, "", "http://example.com"),
            (
                "https://example.com:8443/path",
                Scheme::Http,
                "8090",
                "http://example.com:8443/path",
            ),
            (
                "example.com/path",
                Scheme::Https,
                "8090",
                "https://example.com:8090/path",
            ),
            (
                "http://192.0.2.10:8090/",
                Scheme::Auto,
                "",
                "http://192.0.2.10:8090",
            ),
            (
                "HTTPS://example.com:443",
                Scheme::Auto,
                "8443",
                "https://example.com",
            ),
            ("example.com:", Scheme::Https, "8443", "https://example.com"),
            (
                "[2001:DB8:0:0::1]:8090",
                Scheme::Http,
                "1",
                "http://[2001:db8::1]:8090",
            ),
            (
                "[2001:db8::1]",
                Scheme::Https,
                "8443",
                "https://[2001:db8::1]:8443",
            ),
            (
                "example.com",
                Scheme::Https,
                " 8443 ",
                "https://example.com:8443",
            ),
        ] {
            let tried = candidates(typed, scheme, port).unwrap();
            assert_eq!(tried, [expected], "{typed}");
        }
    }

    #[test]
    fn the_port_field_counts_for_both_schemes_and_leaves_out_silos_port() {
        assert_eq!(
            candidates("example.com", Scheme::Auto, "8443").unwrap(),
            ["https://example.com:8443", "http://example.com:8443"]
        );
        assert_eq!(
            tried("example.com:8443"),
            ["https://example.com:8443", "http://example.com:8443"]
        );
    }

    #[test]
    fn what_cant_be_tried_says_why_and_whose_fault_it_is() {
        let port = |in_its_field| Unusable::Port { in_its_field };
        for (typed, field, expected) in [
            ("", "", Unusable::NoHost),
            ("  ", "", Unusable::NoHost),
            ("https://", "", Unusable::NotAnAddress),
            ("ftp://example.com", "", Unusable::NotAnAddress),
            ("exam ple.com", "", Unusable::NotAnAddress),
            ("example.com/a b", "", Unusable::NotAnAddress),
            ("name:word@example.com", "", Unusable::NotAnAddress),
            ("name@example.com", "", Unusable::NotAnAddress),
            ("example..com", "", Unusable::NotAnAddress),
            ("[example.com]", "", Unusable::NotAnAddress),
            ("example.com:65536", "", Unusable::NotAnAddress),
            ("example.com:abc", "", Unusable::NotAnAddress),
            ("example.com", "0", port(true)),
            ("example.com", "65536", port(true)),
            ("example.com", "abc", port(true)),
            ("example.com", "+1", port(true)),
            ("https://example.com:0", "", port(false)),
            ("https://example.com:0", "8443", port(false)),
        ] {
            assert_eq!(
                candidates(typed, Scheme::Auto, field),
                Err(expected),
                "{typed} {field}"
            );
        }
        assert_eq!(Unusable::NoHost.text(), "Please enter a server host.");
        assert_eq!(
            Unusable::NotAnAddress.text(),
            "Enter a valid server address."
        );
        assert_eq!(
            port(true).text(),
            "Port must be a number between 1 and 65535."
        );
    }

    #[test]
    fn a_path_keeps_its_letters_and_loses_what_is_no_path() {
        for (typed, expected) in [
            ("https://example.com//", "https://example.com"),
            ("https://example.com/a/../B/./c/", "https://example.com/B/c"),
            ("https://example.com/a?b=c", "https://example.com/a"),
            ("https://example.com?b#c", "https://example.com"),
            ("https://example.com\\a", "https://example.com/a"),
            ("https://example.com/ä%20", "https://example.com/%C3%A4%20"),
        ] {
            assert_eq!(tried(typed), [expected]);
        }
    }

    #[test]
    fn the_hint_about_http_doesnt_guess_what_auto_falls_back_to() {
        for (typed, scheme, expected) in [
            ("example.com", Scheme::Auto, false),
            ("HTTP://example.com", Scheme::Auto, true),
            ("http://example.com", Scheme::Https, false),
            ("example.com", Scheme::Http, true),
            ("", Scheme::Http, false),
            ("http://", Scheme::Auto, false),
        ] {
            assert_eq!(uses_cleartext(typed, scheme, ""), expected, "{typed}");
        }
        assert!(!uses_cleartext("http://example.com", Scheme::Auto, "0"));
    }

    #[test]
    fn consent_is_for_a_host_and_port_whatever_the_path() {
        let digest = http_origin_digest("http://example.com").unwrap();
        // SHA-256 of "http://example.com", as the lists on consoles have it.
        assert_eq!(
            digest,
            "f0e6a6a97042a4f1f1c87f5f7d44315b2d852c2df5c7991cc66241bf7072d1c4"
        );
        for same in ["http://EXAMPLE.com/other", "http://example.com:80/"] {
            assert_eq!(http_origin_digest(same).as_ref(), Some(&digest));
        }
        for other in ["http://example.com:8090", "http://other.example.com"] {
            assert_ne!(http_origin_digest(other).as_ref(), Some(&digest));
        }
        assert_eq!(http_origin_digest("https://example.com"), None);
    }
}
