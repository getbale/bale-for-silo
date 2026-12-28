//! A server's address as a request needs it. The viewer may type a host name with letters of any language, and sees it like
//! that; on the network it has an ASCII form of its own (RFC 3492).

use crate::catalog::address::escape;

/// `address`: as [`to_base_url`](crate::saved_servers::to_base_url) gives it. An address that is ASCII stays as it is, but for
/// what has to be escaped in its path.
pub fn for_requests(address: &str) -> String {
    let Some((scheme, rest)) = address.split_once("://") else {
        return address.to_owned();
    };
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (user, host) = match authority.rsplit_once('@') {
        Some((user, host)) => (format!("{}@", escape(user)), host),
        None => (String::new(), authority),
    };
    let labels: Vec<_> = host.split('.').map(label).collect();
    let (host, path) = (labels.join("."), escape(path));
    format!("{scheme}://{user}{host}{path}")
}

/// One part of a host name; the last one may have the port with it.
fn label(text: &str) -> String {
    if text.is_ascii() {
        return text.to_owned();
    }
    let (name, port) = match text.split_once(':') {
        Some((name, port)) => (name, format!(":{port}")),
        None => (text, String::new()),
    };
    let letters: Vec<char> = name.to_lowercase().chars().collect();
    match punycode(&letters) {
        Some(ascii) => format!("xn--{ascii}{port}"),
        None => text.to_owned(),
    }
}

/// RFC 3492's numbers.
const BASE: u32 = 36;
const T_MIN: u32 = 1;
const T_MAX: u32 = 26;
const SKEW: u32 = 38;
const DAMP: u32 = 700;
const FIRST_BIAS: u32 = 72;
const FIRST_LETTER: u32 = 0x80;

/// RFC 3492 section 6.3. None: the name is longer than its numbers reach.
fn punycode(letters: &[char]) -> Option<String> {
    let mut written: String = letters.iter().filter(|c| c.is_ascii()).collect();
    let ascii = u32::try_from(written.len()).ok()?;
    if ascii > 0 {
        written.push('-');
    }
    let (mut letter, mut delta, mut bias, mut handled) = (FIRST_LETTER, 0u32, FIRST_BIAS, ascii);
    while (handled as usize) < letters.len() {
        let next = letters.iter().map(|c| *c as u32).filter(|c| *c >= letter);
        let next = next.min()?;
        delta = delta.checked_add((next - letter).checked_mul(handled + 1)?)?;
        letter = next;
        for of in letters.iter().map(|c| *c as u32) {
            if of < letter {
                delta = delta.checked_add(1)?;
            } else if of == letter {
                write_number(&mut written, delta, bias);
                bias = adapted(delta, handled + 1, handled == ascii);
                delta = 0;
                handled += 1;
            }
        }
        delta = delta.checked_add(1)?;
        letter += 1;
    }
    Some(written)
}

fn write_number(written: &mut String, number: u32, bias: u32) {
    let (mut rest, mut k) = (number, BASE);
    loop {
        let threshold = k.saturating_sub(bias).clamp(T_MIN, T_MAX);
        if rest < threshold {
            break;
        }
        written.push(digit(threshold + (rest - threshold) % (BASE - threshold)));
        rest = (rest - threshold) / (BASE - threshold);
        k += BASE;
    }
    written.push(digit(rest));
}

fn digit(value: u32) -> char {
    char::from_digit((value + 10) % BASE, BASE).unwrap_or_default()
}

fn adapted(delta: u32, count: u32, is_first: bool) -> u32 {
    let mut delta = if is_first { delta / DAMP } else { delta / 2 };
    delta += delta / count;
    let mut k = 0;
    while delta > (BASE - T_MIN) * T_MAX / 2 {
        delta /= BASE - T_MIN;
        k += BASE;
    }
    k + (BASE - T_MIN + 1) * delta / (delta + SKEW)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// tests/Bale.Core.Tests/NativeAddressTests.cs has the same for the requests that the player sends.
    #[test]
    fn a_host_with_other_letters_gets_its_ascii_form() {
        for (address, expected) in [
            (
                "https://filme.müller.example",
                "https://filme.xn--mller-kva.example",
            ),
            (
                "https://filme.MÜLLER.example:8443/mein server/ü",
                "https://filme.xn--mller-kva.example:8443/mein%20server/%C3%BC",
            ),
            ("http://映画.example", "http://xn--liv394a.example"),
            // RFC 3492 section 7.1, (A) and (L).
            (
                "https://ليهمابتكلموشعربي؟",
                "https://xn--egbpdaj6bu4bxfgehfvwxn",
            ),
            (
                "https://3年b組金八先生",
                "https://xn--3b-ww4c5e180e575a65lsy2b",
            ),
        ] {
            assert_eq!(for_requests(address), expected);
        }
    }

    #[test]
    fn any_other_address_stays_as_it_is() {
        for address in [
            "https://silo.example",
            "http://192.0.2.20:8096",
            "http://[2001:db8::1]:8096/silo",
            "https://silo.example/a%20b",
            "",
        ] {
            assert_eq!(for_requests(address), address);
        }
    }
}
