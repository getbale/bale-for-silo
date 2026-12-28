//! What `open`, `play` and `play-url` are asked for. Whatever could be read in two ways is refused before anything happens.

use bale_core::server_address::{Scheme, candidates};

use crate::debug_server::ids::is_id;
use crate::debug_server::request::Query;

pub const TITLE_USAGE: &str = "open/play requires id=<content-id>, optional file=<file-id>; only play accepts start=<finite non-negative seconds>\n";
pub const FILE_USAGE: &str = "play-url requires url=<absolute http(s) file URL without user info or fragment>, optional start=<finite non-negative seconds>, optional sub=<FFmpeg stream index 0..65535 of an embedded image subtitle>\n";

/// The most that a time in .NET holds, which the player's page once had: scripts are told of a slip as before.
const LONGEST_SECONDS: f64 = 922_337_203_685.477_5;
const LONGEST_ADDRESS: usize = 8192;

/// A title of the server's.
#[derive(Clone, Debug, PartialEq)]
pub struct AskedTitle {
    pub id: String,
    /// None: Auto.
    pub file: Option<String>,
    /// None: where the viewer is in it.
    pub start: Option<f64>,
}

/// A file that no server knows.
#[derive(Clone, PartialEq)]
pub struct AskedFile {
    pub address: String,
    pub start: Option<f64>,
    /// FFmpeg's number of an image subtitle in the file, which is shown.
    pub subtitle: Option<i32>,
}

impl std::fmt::Debug for AskedFile {
    /// Without the address, which may let somebody in.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AskedFile").finish_non_exhaustive()
    }
}

impl AskedTitle {
    pub fn read(query: &Query, plays: bool) -> Option<Self> {
        let keys: &[&str] = if plays {
            &["id", "file", "start"]
        } else {
            &["id", "file"]
        };
        let id = query.get("id").filter(|id| is_id(id))?;
        let file = query.get("file");
        if !query.has_only(keys) || !file.is_none_or(is_id) {
            return None;
        }
        Some(Self {
            id: id.to_owned(),
            file: file.map(str::to_owned),
            start: seconds(query)?,
        })
    }

    /// An episode's page is its series', whose Play has to be that episode. Never does the one that comes next play in its place.
    pub fn is_of(&self, page: Option<&str>, play: Option<&str>) -> bool {
        [page, play].contains(&Some(&self.id))
    }
}

impl AskedFile {
    pub fn read(query: &Query) -> Option<Self> {
        if !query.has_only(&["url", "start", "sub"]) {
            return None;
        }
        Some(Self {
            address: address(query.get("url")?)?,
            start: seconds(query)?,
            subtitle: match query.get("sub") {
                Some(number) => Some(stream(number)?),
                None => None,
            },
        })
    }
}

/// `start`. The outer None: it is there, but no time.
fn seconds(query: &Query) -> Option<Option<f64>> {
    let Some(start) = query.get("start") else {
        return Some(None);
    };
    let is_plain = start.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let seconds: f64 = start.parse().ok().filter(|_| is_plain)?;
    (seconds <= LONGEST_SECONDS).then_some(Some(seconds))
}

fn stream(number: &str) -> Option<i32> {
    let is_plain = (1..=5).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit());
    let number: u16 = number.parse().ok().filter(|_| is_plain)?;
    Some(number.into())
}

/// A web address of one file, with nobody's name in it, as a request has it.
fn address(typed: &str) -> Option<String> {
    let is_odd = |c: char| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '#');
    if typed.len() > LONGEST_ADDRESS || typed.contains(is_odd) {
        return None;
    }
    let (scheme, rest) = typed.split_once("://")?;
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, rest) = rest.split_at(end);
    candidates(&format!("{scheme}://{host}"), Scheme::Auto, "").ok()?;
    let path = rest.split('?').next().unwrap_or_default();
    // A playlist is no file.
    if path.to_ascii_lowercase().ends_with(".m3u8") {
        return None;
    }
    let mut address = format!("{scheme}://{host}");
    for byte in rest.bytes() {
        if byte.is_ascii() {
            address.push(char::from(byte));
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    Some(address)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "https://example.invalid/clip.mkv";

    fn title(pairs: &[(&str, &str)], plays: bool) -> Option<AskedTitle> {
        AskedTitle::read(&Query::of(pairs), plays)
    }

    fn file(pairs: &[(&str, &str)]) -> Option<AskedFile> {
        AskedFile::read(&Query::of(pairs))
    }

    #[test]
    fn a_title_a_version_and_a_place_are_read() {
        let asked = title(&[("id", "movie-imdb-tt0000000"), ("file", "file-1")], false).unwrap();
        assert_eq!(asked.id, "movie-imdb-tt0000000");
        assert_eq!((asked.file.as_deref(), asked.start), (Some("file-1"), None));
        let id = "episode-imdb-tt0000000-s01e02";
        let asked = title(&[("id", id), ("file", "file-1"), ("start", "123.5")], true).unwrap();
        assert_eq!((asked.id.as_str(), asked.start), (id, Some(123.5)));
        let asked = title(&[("id", "a"), ("start", "0")], true).unwrap();
        assert_eq!((asked.file, asked.start), (None, Some(0.0)));
    }

    #[test]
    fn what_is_odd_goes_nowhere() {
        for (key, value) in [
            ("id", ""),
            ("id", "movie/id"),
            ("id", "movie\nnext"),
            ("id", "https://example.org/?token=private"),
            ("file", ""),
            ("file", "file?token=private"),
            ("start", "NaN"),
            ("start", "Infinity"),
            ("start", "-1"),
            ("start", "+1"),
            ("start", "1e3"),
            ("start", "1,5"),
            ("start", "."),
            ("start", "1.2.3"),
            ("start", " 1"),
            ("start", ""),
            ("start", "99999999999999999999999999999999999999"),
            ("unknown", "anything"),
        ] {
            let mut pairs = vec![("id", "movie-1")];
            pairs.retain(|(known, _)| *known != key);
            pairs.push((key, value));
            assert_eq!(title(&pairs, true), None, "{key}={value}");
        }
        assert_eq!(title(&[], true), None);
        // Only a play has a place.
        assert_eq!(title(&[("id", "movie-1"), ("start", "0")], false), None);
        assert!(title(&[("id", "movie-1")], false).is_some());
    }

    #[test]
    fn an_episode_has_to_be_what_the_page_plays() {
        let asked = title(&[("id", "episode-1")], true).unwrap();
        assert!(asked.is_of(Some("episode-1"), Some("episode-1")));
        assert!(asked.is_of(Some("series-1"), Some("episode-1")));
        assert!(!asked.is_of(Some("series-1"), Some("episode-2")));
        assert!(!asked.is_of(Some("series-1"), None));
    }

    #[test]
    fn a_file_keeps_its_address() {
        for (url, start) in [
            ("https://example.invalid/clip.mp4?key=private", None),
            ("http://example.invalid/a%20clip.mkv", Some("12.5")),
            ("https://example.invalid:8443/clip.webm", Some("0")),
            ("http://192.0.2.1:8000/film.m3u8.mkv", None),
        ] {
            let mut pairs = vec![("url", url)];
            pairs.extend(start.map(|start| ("start", start)));
            let asked = file(&pairs).unwrap();
            assert_eq!(asked.address, url);
            assert_eq!(asked.start, start.map(|start| start.parse().unwrap()));
            assert!(!format!("{asked:?}").contains("example"));
        }
        let asked = file(&[("url", "https://example.invalid/é.mkv")]).unwrap();
        assert_eq!(asked.address, "https://example.invalid/%C3%A9.mkv");
    }

    #[test]
    fn only_a_files_plain_web_address_is_one() {
        for url in [
            "file:///clip.mkv",
            "ftp://example.invalid/clip.mp4",
            "/clip.mp4",
            "//example.invalid/clip.mp4",
            "http:///clip.mp4",
            "http://user:pass@example.invalid/clip.mp4",
            "http://user@example.invalid/clip.mp4",
            "http://example.invalid/clip.mp4#private",
            "http://example.invalid:99999/clip.mp4",
            "https://example.invalid/clip.m3u8",
            "https://example.invalid/clip.M3U8?key=private",
            "https://example.invalid/clip.mp4\n",
            "https://example.invalid/a clip.mp4",
            "https:\\example.invalid\\clip.mp4",
            "",
        ] {
            assert_eq!(file(&[("url", url)]), None, "{url}");
        }
        assert_eq!(file(&[]), None);
        let long = format!("https://example.invalid/{}", "a".repeat(LONGEST_ADDRESS));
        assert_eq!(file(&[("url", &long)]), None);
    }

    #[test]
    fn a_file_has_no_choice_of_the_servers() {
        for (key, value) in [
            ("start", "-1"),
            ("start", "NaN"),
            ("start", "Infinity"),
            ("start", "1e3"),
            ("start", "1,5"),
            ("start", "999999999999999999999999"),
            ("id", "content"),
            ("file", "file"),
        ] {
            assert_eq!(file(&[("url", FILE), (key, value)]), None, "{key}={value}");
        }
    }

    #[test]
    fn a_subtitle_of_the_file_goes_by_its_number() {
        for (text, number) in [("0", 0), ("1", 1), ("65535", 65535)] {
            let asked = file(&[("url", FILE), ("start", "4"), ("sub", text)]).unwrap();
            assert_eq!((asked.subtitle, asked.start), (Some(number), Some(4.0)));
        }
        assert_eq!(file(&[("url", FILE)]).unwrap().subtitle, None);
        for text in ["", "-1", "+1", "65536", "1.0", " 1", "000001"] {
            assert_eq!(file(&[("url", FILE), ("sub", text)]), None, "{text}");
        }
    }
}
