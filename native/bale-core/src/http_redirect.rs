//! Redirects for requests that carry the app's headers. ureq drops only Authorization and Cookie when it follows
//! one, so the profile token and the device details reached whatever host a redirect named. Here a redirect on the
//! same server keeps every header, and one that leaves it (a Silo media node with its token in the URL, or a login
//! page in front of the server) keeps none. The API's requests follow theirs by the same rules (`Api::follow`).

use crate::hls::split_url;
use crate::http::Pool;

type Request = ureq::RequestBuilder<ureq::typestate::WithoutBody>;
type Response = ureq::http::Response<ureq::Body>;

pub(crate) const MAX_REDIRECTS: usize = 10;

/// GETs `url` with `headers`, following redirects. `configure` adds what every host may see (Range, timeouts); it
/// runs again for each redirect.
pub fn get(
    pool: Pool,
    url: &str,
    headers: &[(String, String)],
    configure: impl Fn(Request) -> Request,
) -> Result<Response, ureq::Error> {
    let mut url = url.to_owned();
    // Once a redirect leaves the server, a later one back to it gets no headers either.
    let mut headers = headers;
    for _ in 0..=MAX_REDIRECTS {
        let response = crate::http::with_agent(pool, &url, |agent| {
            let mut request = configure(agent.get(&url));
            for (name, value) in headers {
                request = request.header(name, value);
            }
            request.config().max_redirects(0).build().call()
        })?;
        if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            return Ok(response);
        }
        let Some(location) = response.headers().get("location") else {
            return Ok(response);
        };
        // The error names no address: a redirect's target can carry a token.
        let next = location
            .to_str()
            .ok()
            .and_then(|location| resolve(&url, location))
            .ok_or_else(|| ureq::Error::BadUri("redirect target".into()))?;
        if !is_same_server(&url, &next) {
            headers = &[];
        }
        url = next;
    }
    Err(ureq::Error::TooManyRedirects)
}

/// The same scheme, host and port, or the default-port https of a default-port http address.
pub(crate) fn is_same_server(from: &str, to: &str) -> bool {
    let (
        Some((from_scheme, _, from_host, from_port, _)),
        Some((to_scheme, _, to_host, to_port, _)),
    ) = (split_url(from), split_url(to))
    else {
        return false;
    };
    from_host == to_host
        && (from_scheme == to_scheme && from_port == to_port
            || (from_scheme.as_str(), from_port, to_scheme.as_str(), to_port)
                == ("http", 80, "https", 443))
}

/// A Location against the URL that answered it (RFC 3986 section 5.2). None for anything but http(s) and for
/// addresses with user information.
pub(crate) fn resolve(base: &str, location: &str) -> Option<String> {
    let location = location.trim();
    let location = location.split('#').next().unwrap_or_default();
    let (scheme, authority, _, _, base_path) = split_url(base)?;
    let has_scheme = location
        .split(['/', '?'])
        .next()
        .is_some_and(|first| first.contains(':'));
    let absolute = if has_scheme {
        location.to_owned()
    } else if location.starts_with("//") {
        format!("{scheme}:{location}")
    } else {
        let base_only = base_path.split('?').next().unwrap_or("/");
        let path = if location.is_empty() {
            base_path.to_owned()
        } else if location.starts_with('/') {
            location.to_owned()
        } else if location.starts_with('?') {
            format!("{base_only}{location}")
        } else {
            let directory = &base_only[..base_only.rfind('/').map_or(0, |at| at + 1)];
            format!("{directory}{location}")
        };
        format!("{scheme}://{authority}{}", without_dot_segments(&path))
    };
    split_url(&absolute)?;
    Some(absolute)
}

/// RFC 3986 section 5.2.4 for a rooted path; the query stays as it is.
fn without_dot_segments(path_and_query: &str) -> String {
    let (path, query) = path_and_query
        .split_once('?')
        .map_or((path_and_query, None), |(path, query)| (path, Some(query)));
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
            _ => kept.push(segment),
        }
    }
    let path = format!("/{}", kept.join("/"));
    query.map_or(path.clone(), |query| format!("{path}?{query}"))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::progressive_stream::ProgressiveStream;
    use crate::range_stream::{BLOCK_SIZE, RangeStream};
    use crate::test_http::{Reply, Request, TestServer};

    const PRIVATE: [&str; 4] = [
        "authorization",
        "x-profile-id",
        "x-profile-token",
        "x-silo-device-id",
    ];

    fn app_headers() -> Vec<(String, String)> {
        PRIVATE
            .iter()
            .map(|name| ((*name).into(), "secret".into()))
            .collect()
    }

    fn redirect(status: u16, location: &str) -> Reply {
        Reply::Full {
            status,
            headers: vec![("Location".into(), location.into())],
            body: Vec::new(),
        }
    }

    fn private_headers(request: &Request) -> Vec<&str> {
        PRIVATE
            .into_iter()
            .filter(|name| {
                request
                    .headers
                    .iter()
                    .any(|(sent, _)| sent.eq_ignore_ascii_case(name))
            })
            .collect()
    }

    /// Two servers: the first redirects everything to the second, which serves `body`.
    fn redirecting(status: u16, body: &'static [u8]) -> (TestServer, TestServer) {
        let other = TestServer::start(move |request| Reply::ranged(body, request.range.as_deref()));
        let target = format!("{}/file?token=t", other.base);
        (TestServer::start(move |_| redirect(status, &target)), other)
    }

    #[test]
    fn a_range_stream_redirected_to_another_server_takes_no_app_headers_along() {
        let _faults = crate::media_fault::tests::exclusive();
        // The opening brings the first block; the second is a request of its own.
        let mut film = vec![0; BLOCK_SIZE as usize];
        film.extend_from_slice(b"0123456789");
        let film: &'static [u8] = film.leak();
        for status in [301, 302, 303, 307, 308] {
            let (silo, other) = redirecting(status, film);
            let stream =
                RangeStream::open(format!("{}/f", silo.base), app_headers(), 2, Duration::ZERO)
                    .unwrap();
            let mut buffer = [0; 4];
            assert_eq!(stream.read(BLOCK_SIZE + 3, &mut buffer), Ok(4));
            assert_eq!(&buffer, b"3456");
            let seen = other.requests();
            assert_eq!(seen.len(), 2);
            for request in &seen {
                assert_eq!(request.target, "/file?token=t");
                assert!(request.range.is_some());
                assert!(
                    private_headers(request).is_empty(),
                    "{status}: {:?}",
                    private_headers(request)
                );
            }
            assert!(
                silo.requests()
                    .iter()
                    .all(|r| private_headers(r) == PRIVATE)
            );
        }
    }

    #[test]
    fn a_progressive_stream_redirected_to_another_server_takes_no_app_headers_along() {
        let _faults = crate::media_fault::tests::exclusive();
        let (silo, other) = redirecting(307, b"body");
        ProgressiveStream::open(&format!("{}/f", silo.base), &app_headers()).unwrap();
        assert!(private_headers(&other.requests()[0]).is_empty());
    }

    #[test]
    fn a_redirect_on_the_same_server_keeps_the_headers() {
        let silo = TestServer::start(|request| match request.path() {
            "/a/old" => redirect(302, "../b/./new?q=1"),
            _ => Reply::ok(b"new".to_vec()),
        });
        let url = format!("{}/a/old", silo.base);
        let response = get(Pool::Menus, &url, &app_headers(), |request| request).unwrap();
        assert_eq!(response.status().as_u16(), 200);
        let last = silo.requests().pop().unwrap();
        assert_eq!(last.target, "/b/new?q=1");
        assert_eq!(private_headers(&last), PRIVATE);
    }

    #[test]
    fn a_way_back_to_the_server_does_not_bring_the_headers_back() {
        let home = std::sync::Arc::new(std::sync::OnceLock::<String>::new());
        let back = home.clone();
        let other = TestServer::start(move |_| redirect(302, back.get().unwrap()));
        let away = format!("{}/away", other.base);
        let silo = TestServer::start(move |request| match request.path() {
            "/f" => redirect(302, &away),
            _ => Reply::ok(Vec::new()),
        });
        home.set(format!("{}/back", silo.base)).unwrap();
        get(
            Pool::Menus,
            &format!("{}/f", silo.base),
            &app_headers(),
            |r| r,
        )
        .unwrap();
        assert!(private_headers(&silo.requests()[1]).is_empty());
    }

    #[test]
    fn a_redirect_loop_ends_and_a_location_that_is_no_web_address_is_refused() {
        let silo = TestServer::start(|request| match request.path() {
            "/loop" => redirect(302, "/loop"),
            _ => redirect(302, "file:///etc/x"),
        });
        let get = |path: &str| get(Pool::Menus, &format!("{}{path}", silo.base), &[], |r| r);
        assert!(matches!(get("/loop"), Err(ureq::Error::TooManyRedirects)));
        assert_eq!(silo.requests().len(), MAX_REDIRECTS + 1);
        assert!(matches!(get("/file"), Err(ureq::Error::BadUri(_))));
    }

    #[test]
    fn the_same_server_is_one_scheme_host_and_port_or_its_https_upgrade() {
        for (from, to, same) in [
            ("http://silo.test/a", "http://silo.test:80/b", true),
            ("http://silo.test/a", "https://SILO.test/b", true),
            ("https://silo.test/a", "http://silo.test/b", false),
            ("http://silo.test:8090/a", "https://silo.test/b", false),
            ("http://silo.test:8090/a", "http://silo.test:8091/b", false),
            (
                "https://silo.test/a",
                "https://silo.test.evil.test/b",
                false,
            ),
            (
                "https://silo.test/a",
                "https://silo.test@evil.test/b",
                false,
            ),
        ] {
            assert_eq!(is_same_server(from, to), same, "{from} {to}");
        }
    }

    #[test]
    fn locations_resolve_like_links() {
        let resolve = |location| resolve("http://h:1/a/b/c?x=1", location);
        for (location, expected) in [
            ("https://o/p?q#f", "https://o/p?q"),
            ("//o/p", "http://o/p"),
            ("/p/../q", "http://h:1/q"),
            ("d", "http://h:1/a/b/d"),
            ("../d/.", "http://h:1/a/d/"),
            ("../../../d", "http://h:1/d"),
            ("?y=a/../b", "http://h:1/a/b/c?y=a/../b"),
            ("d?t=a:b", "http://h:1/a/b/d?t=a:b"),
        ] {
            assert_eq!(resolve(location).as_deref(), Some(expected), "{location}");
        }
        assert_eq!(resolve("ftp://o/p"), None);
        assert_eq!(resolve("https://user@o/p"), None);
    }
}
