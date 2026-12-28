//! A server's address as two kinds of stored names have it. Bale named them after what .NET made of the address, so these two
//! texts lead to what is stored already. They differ only for an address whose path has escaped characters.

/// The address as somebody reads it, as `Uri.ToString` gave it: for what a library's Browse keeps and for the menu's
/// audiobooks.
pub fn readable(address: &str) -> String {
    let (host, path) = parts(address);
    let mut text = host.to_owned();
    for piece in Pieces(path) {
        match piece {
            Piece::Letter('%') => text.push_str("%25"),
            Piece::Letter(letter) => text.push(letter),
            Piece::Escaped(letter, _) if is_readable(letter) => text.push(letter),
            Piece::Escaped(_, as_written) | Piece::Byte(as_written) => text.push_str(as_written),
        }
    }
    text
}

/// The address as a request has it, as `Uri.AbsoluteUri` gave it: for the settings of the server that this Xbox remembers.
pub fn escaped(address: &str) -> String {
    let (host, path) = parts(address);
    let mut text = host.to_owned();
    for piece in Pieces(path) {
        match piece {
            Piece::Letter(letter) if letter == '%' || needs_escape(letter) => {
                push_escaped(&mut text, letter);
            }
            Piece::Letter(letter) => text.push(letter),
            Piece::Escaped(letter, _) if is_plain(letter) => text.push(letter),
            Piece::Escaped(letter, _) if !letter.is_ascii() && !letter.is_control() => {
                push_escaped(&mut text, letter);
            }
            Piece::Escaped(_, as_written) | Piece::Byte(as_written) => text.push_str(as_written),
        }
    }
    text
}

/// They never needed an escape.
fn is_plain(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || matches!(letter, '-' | '.' | '_' | '~')
}

fn needs_escape(letter: char) -> bool {
    !letter.is_ascii() || " \"<>^`{|}".contains(letter)
}

fn is_readable(letter: char) -> bool {
    is_plain(letter) || needs_escape(letter) && !letter.is_control()
}

fn push_escaped(text: &mut String, letter: char) {
    let mut bytes = [0; 4];
    for byte in letter.encode_utf8(&mut bytes).bytes() {
        text.push_str(&format!("%{byte:02X}"));
    }
}

/// What a path is made of.
enum Piece<'a> {
    Letter(char),
    /// A letter whose bytes are all escaped, and how they are written.
    Escaped(char, &'a str),
    /// An escaped byte that is no letter's.
    Byte(&'a str),
}

struct Pieces<'a>(&'a str);

impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Piece<'a>> {
        let first = self.0.chars().next()?;
        let (letter, length) = match (escaped_letter(self.0), escaped_byte(self.0)) {
            (Some((letter, length)), _) => (Some(letter), length),
            (None, Some(_)) => (None, 3),
            (None, None) => {
                self.0 = &self.0[first.len_utf8()..];
                return Some(Piece::Letter(first));
            }
        };
        let (as_written, rest) = self.0.split_at(length);
        self.0 = rest;
        Some(letter.map_or(Piece::Byte(as_written), |letter| {
            Piece::Escaped(letter, as_written)
        }))
    }
}

/// The scheme and the host, and the path, which is a slash where the address has none.
fn parts(address: &str) -> (&str, &str) {
    let host = address.find("://").map_or(0, |scheme| scheme + 3);
    match address[host..].find('/') {
        Some(path) => address.split_at(host + path),
        None => (address, "/"),
    }
}

/// The byte that `text` begins with, if it is escaped.
fn escaped_byte(text: &str) -> Option<u8> {
    let digits = text.strip_prefix('%')?.get(..2)?;
    let is_hex = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_hex
        .then(|| u8::from_str_radix(digits, 16).ok())
        .flatten()
}

/// The letter whose bytes `text` begins with, and how long they are there.
fn escaped_letter(text: &str) -> Option<(char, usize)> {
    let mut bytes = Vec::with_capacity(4);
    while bytes.len() < 4 {
        bytes.push(escaped_byte(text.get(bytes.len() * 3..)?)?);
        if let Ok(letter) = std::str::from_utf8(&bytes) {
            return Some((letter.chars().next()?, bytes.len() * 3));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Recorded with .NET 11: the address, `Uri.ToString` and `Uri.AbsoluteUri`, without the host.
    #[test]
    fn the_texts_are_those_of_dotnet() {
        for (path, readable_path, escaped_path) in [
            ("", "/", "/"),
            ("/silo", "/silo", "/silo"),
            ("/a%20b", "/a b", "/a%20b"),
            ("/%7Euser", "/~user", "/~user"),
            ("/%C3%BC", "/ü", "/%C3%BC"),
            ("/%c3%bc", "/ü", "/%C3%BC"),
            ("/x%2Fy", "/x%2Fy", "/x%2Fy"),
            ("/x%23y", "/x%23y", "/x%23y"),
            ("/%41%2D%5F", "/A-_", "/A-_"),
            (
                "/%22%3C%3E%5E%60%7B%7C%7D",
                "/\"<>^`{|}",
                "/%22%3C%3E%5E%60%7B%7C%7D",
            ),
            // Neither a letter nor UTF-8.
            ("/%C2%85", "/%C2%85", "/%C2%85"),
            ("/%c2%85", "/%c2%85", "/%c2%85"),
            ("/%FF", "/%FF", "/%FF"),
            ("/%c3x", "/%c3x", "/%c3x"),
            ("/%2f", "/%2f", "/%2f"),
            ("/%f0%9f%98%80", "/😀", "/%F0%9F%98%80"),
            ("/100%", "/100%25", "/100%25"),
        ] {
            for host in ["https://silo.example", "http://bücher.example:8090"] {
                let address = format!("{host}{path}");
                assert_eq!(readable(&address), format!("{host}{readable_path}"));
                assert_eq!(escaped(&address), format!("{host}{escaped_path}"));
            }
        }
    }

    #[test]
    fn a_letter_that_was_never_escaped_is_escaped_for_a_request_only() {
        let address = "https://silo.example/ü b";
        assert_eq!(readable(address), address);
        assert_eq!(escaped(address), "https://silo.example/%C3%BC%20b");
    }
}
