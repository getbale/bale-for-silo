//! A file that somebody names to the debug server, such as a subtitle file. No login goes with the request, and nothing that is
//! said of it names the address.

use std::fmt;
use std::io::Read;
use std::time::Duration;

use crate::hls::split_url;
use crate::http::Pool;
use crate::http_redirect;
use crate::http_request::{Failure, classify};

/// For the way to the server, for its answer and for the file: each of them.
const PATIENCE: Duration = Duration::from_secs(15);

/// Why there is no file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoFile {
    Status(u16),
    LargerThan(usize),
    Empty,
    Failed(Failure),
}

impl fmt::Display for NoFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status(status) => write!(f, "HTTP {status}"),
            Self::LargerThan(bytes) => write!(f, "larger than {bytes} bytes"),
            Self::Empty => f.write_str("empty response"),
            Self::Failed(Failure::Timeout | Failure::ConnectTimeout) => {
                write!(f, "timed out after {} s", PATIENCE.as_secs())
            }
            Self::Failed(failure) => write!(f, "{failure:?}"),
        }
    }
}

/// The path of an http(s) address that has no user in it, still escaped. None: it is no such address.
pub fn path(url: &str) -> Option<&str> {
    let (_, _, _, _, path_and_query) = split_url(url)?;
    path_and_query.split('?').next()
}

/// The file, if it has at most `largest` bytes.
pub fn download(url: &str, largest: usize) -> Result<Vec<u8>, NoFile> {
    let failed = |error| NoFile::Failed(classify(error));
    let answer = http_redirect::get(Pool::Menus, url, &[], |request| {
        request
            .config()
            .http_status_as_error(false)
            .timeout_connect(Some(PATIENCE))
            .timeout_recv_response(Some(PATIENCE))
            .timeout_recv_body(Some(PATIENCE))
            .build()
    })
    .map_err(failed)?;
    if !answer.status().is_success() {
        return Err(NoFile::Status(answer.status().as_u16()));
    }
    let body = answer.into_body();
    // One byte more shows that there is more.
    let limit = largest as u64 + 1;
    if body.content_length().is_some_and(|length| length >= limit) {
        return Err(NoFile::LargerThan(largest));
    }
    let mut file = Vec::new();
    let mut reader = body.into_with_config().limit(u64::MAX).reader().take(limit);
    let read = reader.read_to_end(&mut file);
    read.map_err(|error| failed(ureq::Error::from(error)))?;
    match file.len() {
        0 => Err(NoFile::Empty),
        length if length > largest => Err(NoFile::LargerThan(largest)),
        _ => Ok(file),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::{Reply, TestServer};

    fn serve(answer: impl Fn(&str) -> Reply + Send + Sync + 'static) -> TestServer {
        TestServer::start(move |request| answer(request.path()))
    }

    #[test]
    fn a_file_comes_with_all_its_bytes() {
        let server = serve(|path| match path {
            "/moved" => Reply::Full {
                status: 302,
                headers: vec![("location".to_owned(), "/file".to_owned())],
                body: Vec::new(),
            },
            "/chunked" => Reply::Chunked {
                headers: Vec::new(),
                body: b"abcd".to_vec(),
            },
            _ => Reply::ok(b"abcd".to_vec()),
        });
        for path in ["/file", "/moved", "/chunked"] {
            let file = download(&format!("{}{path}", server.base), 4);
            assert_eq!(file, Ok(b"abcd".to_vec()), "{path}");
            let refused = download(&format!("{}{path}", server.base), 3);
            assert_eq!(refused, Err(NoFile::LargerThan(3)), "{path}");
        }
    }

    #[test]
    fn what_goes_wrong_is_said_without_the_address() {
        let server = serve(|path| match path {
            "/none" => Reply::Full {
                status: 404,
                headers: Vec::new(),
                body: b"not here".to_vec(),
            },
            "/cut" => Reply::Cut {
                status: 200,
                headers: Vec::new(),
                body: b"abcd".to_vec(),
                sent: 2,
            },
            _ => Reply::ok(Vec::new()),
        });
        let why = |path| {
            download(&format!("{}{path}", server.base), 9)
                .unwrap_err()
                .to_string()
        };
        assert_eq!(why("/none"), "HTTP 404");
        assert_eq!(why("/empty"), "empty response");
        assert_eq!(why("/cut"), "Lost");
        assert_eq!(NoFile::LargerThan(8).to_string(), "larger than 8 bytes");
        for late in [Failure::Timeout, Failure::ConnectTimeout] {
            let late = NoFile::Failed(late).to_string();
            assert_eq!(late, "timed out after 15 s");
        }
    }

    #[test]
    fn only_a_web_address_without_a_user_is_one() {
        assert_eq!(path("https://a.test/b%20c.srt?x=/y"), Some("/b%20c.srt"));
        assert_eq!(path("HTTP://a.test:81"), Some("/"));
        for other in [
            "",
            "a.srt",
            "file:///a.srt",
            "ftp://a/b",
            "http://u:p@a.test/b",
            "http://",
        ] {
            assert_eq!(path(other), None, "{other}");
        }
    }
}
