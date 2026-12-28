//! What the debug server is asked: a method, a path and the values behind it, from the first line of an HTTP request.

use std::io::{ErrorKind, Read};
use std::str::FromStr;

use serde_json::{Map, Value, json};

/// A longer request is taken for what has come of it.
pub const LONGEST: usize = 16 * 1024;
const END: &[u8] = b"\r\n\r\n";
/// The most that a time in .NET holds, which the player's page once had: scripts are told of a slip as before.
const LONGEST_SECONDS: f64 = 922_337_203_685.477_5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    /// Without a slash at its end.
    pub path: String,
    pub query: Query,
    /// The query as it came, for a command whose keys may repeat.
    pub raw: String,
}

/// The values by their keys, in the order they came. A key that came twice has its last value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    values: Vec<(String, String)>,
    has_repeats: bool,
}

/// The first line of what comes on a connection. It has all come once there is an empty line, which has to be read: closing a
/// connection with something unread takes the answer away from the client.
pub fn first_line(mut from: impl Read) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    let mut part = [0; 1024];
    while bytes.len() < LONGEST && !bytes.windows(END.len()).any(|end| end == END) {
        match from.read(&mut part) {
            Ok(0) => break,
            Ok(length) => bytes.extend_from_slice(&part[..length]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let text = String::from_utf8_lossy(&bytes);
    let line = text.split_once("\r\n").map_or(&*text, |(line, _)| line);
    Ok(line.to_owned())
}

impl Request {
    /// `POST /press/down HTTP/1.1`. None: there is no address in it.
    pub fn read(line: &str) -> Option<Self> {
        let mut parts = line.split(' ');
        let (method, target) = (parts.next()?, parts.next()?);
        let target = target.split('#').next().unwrap_or_default();
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        Some(Self {
            method: method.to_owned(),
            path: path.trim_end_matches('/').to_owned(),
            query: Query::read(query),
            raw: query.to_owned(),
        })
    }

    pub fn is(&self, method: &str, path: &str) -> bool {
        self.method == method && self.path == path
    }

    /// For a host that answers what isn't answered here.
    pub fn json(&self) -> Value {
        let query: Map<_, _> = self
            .query
            .values
            .iter()
            .map(|(key, value)| (key.clone(), json!(value)))
            .collect();
        json!({"method": self.method, "path": self.path, "query": query, "raw": self.raw})
    }
}

impl Query {
    fn read(text: &str) -> Self {
        let mut query = Self::default();
        for pair in text.split('&').filter(|pair| !pair.is_empty()) {
            // A plus is a space in a value only.
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            query.set(unescaped(key), unescaped(&value.replace('+', " ")));
        }
        query
    }

    fn set(&mut self, key: String, value: String) {
        match self.values.iter_mut().find(|(known, _)| *known == key) {
            Some(known) => {
                known.1 = value;
                self.has_repeats = true;
            }
            None => self.values.push((key, value)),
        }
    }

    /// In the order they came.
    pub fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        let pairs = self.values.iter();
        pairs.map(|(key, value)| (key.as_str(), value.as_str()))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        let found = self.values.iter().find(|(known, _)| known == key);
        found.map(|(_, value)| value.as_str())
    }

    /// Whether a key came more than once.
    pub fn has_repeats(&self) -> bool {
        self.has_repeats
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether there is nothing but these.
    pub fn has_only(&self, keys: &[&str]) -> bool {
        self.values
            .iter()
            .all(|(known, _)| keys.contains(&known.as_str()))
    }
}

#[cfg(test)]
impl Query {
    pub fn of(pairs: &[(&str, &str)]) -> Self {
        let mut query = Self::default();
        for (key, value) in pairs {
            query.set((*key).to_owned(), (*value).to_owned());
        }
        query
    }
}

/// A number of digits alone.
pub fn whole<T: FromStr>(text: &str) -> Option<T> {
    let is_plain = text.bytes().all(|b| b.is_ascii_digit());
    text.parse().ok().filter(|_| is_plain)
}

/// Seconds, with nothing but digits and a point.
pub fn time(text: &str) -> Option<f64> {
    let is_plain = text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let seconds: f64 = text.parse().ok().filter(|_| is_plain)?;
    (seconds <= LONGEST_SECONDS).then_some(seconds)
}

/// `%XX` as the UTF-8 it stands for. What isn't one stays as it is.
pub fn unescaped(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        let hex = |at: usize| char::from(*after.get(at)?).to_digit(16);
        match (first, hex(0), hex(1)) {
            (b'%', Some(high), Some(low)) => {
                bytes.push((high * 16 + low) as u8);
                rest = &after[2..];
            }
            _ => {
                bytes.push(*first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str) -> Query {
        let line = format!("GET /x?{text} HTTP/1.1");
        Request::read(&line).unwrap().query
    }

    #[test]
    fn the_line_gives_the_method_the_path_and_the_values() {
        let request = Request::read("POST /press/down/?a=1&b=two#there HTTP/1.1").unwrap();
        assert!(request.is("POST", "/press/down"));
        assert_eq!(request.query, Query::of(&[("a", "1"), ("b", "two")]));
        assert_eq!(
            request.json(),
            json!({"method": "POST", "path": "/press/down", "query": {"a": "1", "b": "two"},
                "raw": "a=1&b=two"})
        );
        assert_eq!(Request::read("GET / HTTP/1.1").unwrap().path, "");
        assert_eq!(Request::read("GET /where").unwrap().path, "/where");
        assert_eq!(Request::read("GET"), None);
        assert_eq!(Request::read(""), None);
    }

    #[test]
    fn values_are_unescaped() {
        let query = query(
            "text=caf%C3%A9+au%20lait%2B&k%65y=v&plus+key=1&bad=100%&worse=%zz&empty=&bare&&url=http%3a%2F%2fh%2Fx%3Fst%3D1",
        );
        for (key, value) in [
            ("text", "café au lait+"),
            ("key", "v"),
            ("plus+key", "1"),
            ("bad", "100%"),
            ("worse", "%zz"),
            ("empty", ""),
            ("bare", ""),
            ("url", "http://h/x?st=1"),
        ] {
            assert_eq!(query.get(key), Some(value), "{key}");
        }
        assert_eq!(query.get("nothing"), None);
        assert_eq!(query.len(), 8);
    }

    #[test]
    fn a_key_that_comes_twice_is_told_of_and_has_its_last_value() {
        let once = query("a=1&b=2");
        assert!(!once.has_repeats() && !once.is_empty());
        assert!(once.has_only(&["a", "b", "c"]) && !once.has_only(&["a"]));
        let twice = query("a=1&%61=2");
        assert!(twice.has_repeats());
        assert_eq!((twice.get("a"), twice.len()), (Some("2"), 1));
        assert!(query("").is_empty());
    }

    /// Gives what it has in small parts, and then fails: nothing may be asked of it once the request is whole.
    struct Parts<'a>(&'a [u8]);

    impl Read for Parts<'_> {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() {
                return Err(ErrorKind::TimedOut.into());
            }
            let length = self.0.len().min(7).min(into.len());
            into[..length].copy_from_slice(&self.0[..length]);
            self.0 = &self.0[length..];
            Ok(length)
        }
    }

    #[test]
    fn a_request_is_read_to_its_empty_line_or_its_limit() {
        let whole = b"GET /where HTTP/1.1\r\nHost: x\r\n\r\n";
        assert_eq!(first_line(Parts(whole)).unwrap(), "GET /where HTTP/1.1");
        // The client went before the end of it.
        assert_eq!(first_line(&whole[..12]).unwrap(), "GET /where H");
        assert_eq!(first_line(&whole[..25]).unwrap(), "GET /where HTTP/1.1");
        // It never ends.
        let error = first_line(Parts(&whole[..25])).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::TimedOut);
        assert_eq!(
            first_line(std::io::repeat(b'x')).unwrap(),
            "x".repeat(LONGEST)
        );
    }

    #[test]
    fn a_number_is_digits_alone() {
        assert_eq!(whole::<u32>("007"), Some(7));
        for odd in ["", "-1", "+1", " 1", "1 ", "1.5", "4s", "99999999999"] {
            assert_eq!(whole::<u32>(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_time_is_plain_seconds() {
        assert_eq!(
            ["0", "12.5", ".5", "123"].map(time),
            [0.0, 12.5, 0.5, 123.0].map(Some)
        );
        let long = "9999999999999999999999999999";
        for odd in ["", ".", "-1", "NaN", "Infinity", "1e9", " 12", "12,5", long] {
            assert_eq!(time(odd), None, "{odd}");
        }
    }
}
