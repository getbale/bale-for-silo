use crate::http::{Pool, with_agent};
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(serde::Deserialize)]
pub(crate) struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub timeout_ms: u64,
    pub max_body: usize,
    pub truncate: bool,
    /// Measures the download instead of keeping it; the answer's body is the report.
    pub speed_test: Option<crate::speed_test::SpeedTest>,
    /// Never sent again, whatever its method and whatever became of it.
    #[serde(default)]
    pub once: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum Failure {
    Cancelled = 1,
    ConnectTimeout,
    Timeout,
    HostNotFound,
    Refused,
    Unreachable,
    Tls,
    Lost,
    TooLarge,
    Other,
}

pub(crate) struct Response {
    pub status: u16,
    pub version: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub truncated: bool,
}

impl Response {
    /// The first header of that name (lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        headers
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The content type without its parameters, as the server writes it.
    pub fn media_type(&self) -> Option<&str> {
        let media_type = self.header("content-type")?.split(';').next()?.trim();
        (!media_type.is_empty()).then_some(media_type)
    }
}

pub(crate) fn execute(
    request: Request,
    body: &[u8],
    cancel: &AtomicBool,
) -> Result<Response, Failure> {
    if request.speed_test.is_some() {
        return crate::speed_test::run(request, cancel);
    }
    // A disconnect before ureq returns a complete head may include partial headers.
    // Only idempotent requests may be replayed at that point.
    let retry =
        !request.once && matches!(request.method.as_str(), "GET" | "HEAD" | "PUT" | "DELETE");
    let timeout = Duration::from_millis(request.timeout_ms);
    let start = Instant::now();
    for attempt in 0..=1 {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let remaining = timeout.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(Failure::Timeout);
        }
        match send(&request, body, remaining) {
            Ok(response) => return receive(&request, response, cancel),
            Err(error) => {
                let failure = classify(error);
                if attempt != 0 || !retry || failure != Failure::Lost {
                    return Err(failure);
                }
            }
        }
    }
    Err(Failure::Lost)
}

pub(crate) fn send(
    request: &Request,
    body: &[u8],
    timeout: Duration,
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    use ureq::config::AutoHeaderValue;
    with_agent(Pool::Menus, &request.url, |agent| {
        let mut builder = ureq::http::Request::builder()
            .method(request.method.as_str())
            .uri(&request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let headers = builder.headers_ref();
        if !headers.is_some_and(|h| h.contains_key("accept-encoding")) {
            builder = builder.header("accept-encoding", "br, gzip");
        }
        let supplied_length = builder.headers_ref().is_some_and(|h| {
            h.contains_key("content-length") || h.contains_key("transfer-encoding")
        });
        if body.is_empty()
            && !supplied_length
            && matches!(request.method.as_str(), "POST" | "PUT" | "PATCH")
        {
            builder = builder.header("content-length", "0");
        }
        let request = agent
            .configure_request(builder.body(())?)
            .timeout_global(Some(timeout))
            .max_redirects(0)
            .http_status_as_error(false)
            .accept(AutoHeaderValue::None)
            .accept_encoding(AutoHeaderValue::None)
            .build();
        if body.is_empty() && !supplied_length {
            agent.run(request)
        } else {
            agent.run(request.map(|()| body))
        }
    })
}

fn receive(
    request: &Request,
    response: ureq::http::Response<ureq::Body>,
    cancel: &AtomicBool,
) -> Result<Response, Failure> {
    let (parts, body) = response.into_parts();
    let has_body = request.method != "HEAD" && !matches!(parts.status.as_u16(), 204 | 304);
    let encoding = has_body
        .then(|| parts.headers.get("content-encoding"))
        .flatten()
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.rsplit(',')
                .next()
                .map(str::trim)
                .filter(|v| v.eq_ignore_ascii_case("gzip") || v.eq_ignore_ascii_case("br"))
        });
    let headers: Vec<_> = parts
        .headers
        .iter()
        .filter_map(|(name, value)| {
            if encoding.is_some() {
                if name == "content-length" {
                    return None;
                }
                if name == "content-encoding" {
                    return value
                        .to_str()
                        .ok()?
                        .rsplit_once(',')
                        .map(|(rest, _)| (name.to_string(), rest.trim_end().to_owned()));
                }
            }
            Some((
                name.to_string(),
                value.as_bytes().iter().copied().map(char::from).collect(),
            ))
        })
        .collect();
    let length = body.content_length();
    let mut raw = CountRead {
        inner: body.into_with_config().limit(u64::MAX).reader(),
        bytes: 0,
    };
    let outcome = match encoding {
        Some(value) if value.eq_ignore_ascii_case("gzip") => {
            read_body(&mut flate2::read::GzDecoder::new(&mut raw), request, cancel)
        }
        Some(_) => read_body(
            &mut brotli_decompressor::Decompressor::new(&mut raw, 8192),
            request,
            cancel,
        ),
        None => read_body(&mut raw, request, cancel),
    };
    // The pool takes a connection back only once a read has seen the end of the body. The decoders stop at
    // their own end marker, and a cancelled answer stops anywhere: read on when little can be left.
    const DRAIN_LIMIT: u64 = 256 * 1024;
    if matches!(outcome, Ok((_, false)) | Err(Failure::Cancelled))
        && length.is_none_or(|length| length.saturating_sub(raw.bytes) <= DRAIN_LIMIT)
    {
        let _ = io::copy(&mut raw.take(DRAIN_LIMIT + 1), &mut io::sink());
    }
    let (body, truncated) = outcome?;
    Ok(Response {
        status: parts.status.as_u16(),
        version: if parts.version == ureq::http::Version::HTTP_10 {
            10
        } else {
            11
        },
        headers,
        body,
        truncated,
    })
}

struct CountRead<R> {
    inner: R,
    bytes: u64,
}

impl<R: Read> Read for CountRead<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buffer)?;
        self.bytes += count as u64;
        Ok(count)
    }
}

fn read_body(
    reader: &mut dyn Read,
    request: &Request,
    cancel: &AtomicBool,
) -> Result<(Vec<u8>, bool), Failure> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let limit = request
            .max_body
            .saturating_sub(bytes.len())
            .saturating_add(1)
            .min(buffer.len());
        let result = reader.read(&mut buffer[..limit]);
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let count = result.map_err(|error| {
            if error.kind() == io::ErrorKind::TimedOut
                || error
                    .get_ref()
                    .and_then(|cause| cause.downcast_ref::<ureq::Error>())
                    .is_some_and(|cause| matches!(cause, ureq::Error::Timeout(_)))
            {
                Failure::Timeout
            } else {
                Failure::Lost
            }
        })?;
        if count == 0 {
            return Ok((bytes, false));
        }
        if bytes.len().saturating_add(count) > request.max_body {
            if !request.truncate {
                return Err(Failure::TooLarge);
            }
            bytes.extend_from_slice(&buffer[..request.max_body - bytes.len()]);
            return Ok((bytes, true));
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
}

pub(crate) fn classify(error: ureq::Error) -> Failure {
    use io::ErrorKind;
    if crate::http::tls_error(&error).is_some() {
        return Failure::Tls;
    }
    match error {
        ureq::Error::Timeout(ureq::Timeout::Connect) => Failure::ConnectTimeout,
        ureq::Error::Timeout(_) => Failure::Timeout,
        ureq::Error::HostNotFound => Failure::HostNotFound,
        ureq::Error::Tls(_) => Failure::Tls,
        ureq::Error::Io(error) => match error.kind() {
            ErrorKind::ConnectionRefused => Failure::Refused,
            ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable => Failure::Unreachable,
            ErrorKind::UnexpectedEof
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::BrokenPipe => Failure::Lost,
            ErrorKind::TimedOut => Failure::Timeout,
            _ => Failure::Other,
        },
        _ => Failure::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::{Reply, TestServer};
    use std::io::Write;

    const BROTLI_ABCDEF: [u8; 10] = [143, 2, 128, 97, 98, 99, 100, 101, 102, 3];

    fn request(server: &TestServer, method: &str) -> Request {
        Request {
            method: method.into(),
            url: format!("{}/request", server.base),
            headers: Vec::new(),
            timeout_ms: 2000,
            max_body: 1024,
            truncate: false,
            speed_test: None,
            once: false,
        }
    }

    #[test]
    fn sends_methods_with_bodies_and_empty_write_lengths() {
        let server = TestServer::start(|_| Reply::status(204));
        for method in ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"] {
            for body in [b"".as_slice(), b"request"] {
                let response =
                    execute(request(&server, method), body, &AtomicBool::new(false)).unwrap();
                assert_eq!(response.status, 204);
                let sent = server.requests().pop().unwrap();
                assert_eq!(sent.method, method);
                assert_eq!(sent.body, body);
                assert!(
                    !sent
                        .headers
                        .iter()
                        .any(|(key, _)| key.eq_ignore_ascii_case("accept"))
                );
                assert_eq!(user_agents(&sent), ["Bale"]);
                assert!(
                    sent.headers
                        .iter()
                        .any(|(key, value)| key.eq_ignore_ascii_case("accept-encoding")
                            && value == "br, gzip")
                );
                if body.is_empty() && matches!(method, "POST" | "PUT" | "PATCH") {
                    assert!(
                        sent.headers
                            .iter()
                            .any(|(key, value)| key.eq_ignore_ascii_case("content-length")
                                && value == "0")
                    );
                }
            }
        }
    }

    fn user_agents(sent: &crate::test_http::Request) -> Vec<&str> {
        let named = |(key, _): &&(String, String)| key.eq_ignore_ascii_case("user-agent");
        let headers = sent.headers.iter();
        headers.filter(named).map(|(_, v)| v.as_str()).collect()
    }

    #[test]
    fn the_callers_user_agent_replaces_the_default() {
        let server = TestServer::start(|_| Reply::status(204));
        let mut named = request(&server, "GET");
        named.headers.push(("User-Agent".into(), "kiota".into()));
        execute(named, b"", &AtomicBool::new(false)).unwrap();
        assert_eq!(user_agents(&server.requests()[0]), ["kiota"]);
    }

    #[test]
    fn only_repeats_idempotent_requests_without_a_complete_head() {
        for (method, attempts) in [
            ("GET", 2),
            ("HEAD", 2),
            ("PUT", 2),
            ("DELETE", 2),
            ("POST", 1),
            ("PATCH", 1),
        ] {
            let server = TestServer::start(|_| Reply::Drop);
            assert_eq!(
                execute(request(&server, method), b"", &AtomicBool::new(false)).err(),
                Some(Failure::Lost)
            );
            assert_eq!(server.requests().len(), attempts, "{method}");
            let mut once = request(&server, method);
            once.once = true;
            let lost = execute(once, b"", &AtomicBool::new(false)).err();
            assert_eq!(lost, Some(Failure::Lost));
            assert_eq!(server.requests().len(), attempts + 1, "{method}");
        }
        let partial = TestServer::start(|_| Reply::PartialHead);
        assert_eq!(
            execute(request(&partial, "GET"), b"", &AtomicBool::new(false)).err(),
            Some(Failure::Lost)
        );
        assert_eq!(partial.requests().len(), 2);
        let server = TestServer::start(|_| Reply::Cut {
            status: 200,
            headers: Vec::new(),
            body: vec![1, 2, 3],
            sent: 1,
        });
        assert_eq!(
            execute(request(&server, "GET"), b"", &AtomicBool::new(false)).err(),
            Some(Failure::Lost)
        );
        assert_eq!(server.requests().len(), 1);
    }

    #[test]
    fn gzip_limits_decoded_bytes_and_removes_encoding_and_length() {
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(b"abcdef").unwrap();
        let compressed = gzip.finish().unwrap();
        let server = TestServer::start(move |_| Reply::Full {
            status: 200,
            headers: vec![("Content-Encoding".into(), "gzip".into())],
            body: compressed.clone(),
        });
        let cancel = AtomicBool::new(false);
        let response = execute(request(&server, "GET"), b"", &cancel).unwrap();
        assert_eq!(response.body, b"abcdef");
        assert_eq!(response.header("content-encoding"), None);
        assert_eq!(response.header("content-length"), None);
        let mut limited = request(&server, "GET");
        limited.max_body = 3;
        assert_eq!(
            execute(limited, b"", &cancel).err(),
            Some(Failure::TooLarge)
        );
        let mut limited = request(&server, "GET");
        limited.max_body = 3;
        limited.truncate = true;
        let response = execute(limited, b"", &cancel).unwrap();
        assert_eq!(response.body, b"abc");
        assert!(response.truncated);
    }

    #[test]
    fn whole_answers_keep_their_connection() {
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(b"abcdef").unwrap();
        for (encoding, body) in [
            ("identity", b"abcdef".to_vec()),
            ("gzip", gzip.finish().unwrap()),
            ("br", BROTLI_ABCDEF.to_vec()),
        ] {
            for chunked in [false, true] {
                let body = body.clone();
                let server = TestServer::start(move |_| {
                    let headers = vec![("Content-Encoding".into(), encoding.into())];
                    let body = body.clone();
                    if chunked {
                        Reply::Chunked { headers, body }
                    } else {
                        Reply::Full {
                            status: 200,
                            headers,
                            body,
                        }
                    }
                });
                for _ in 0..3 {
                    let response =
                        execute(request(&server, "GET"), b"", &AtomicBool::new(false)).unwrap();
                    assert_eq!(response.body, b"abcdef");
                }
                let connections: Vec<_> = server.requests().iter().map(|r| r.connection).collect();
                assert_eq!(connections, [0, 0, 0], "{encoding}, chunked: {chunked}");
            }
        }
    }

    #[test]
    fn brotli_decodes_and_an_explicit_accept_encoding_is_preserved() {
        let server = TestServer::start(|_| Reply::Full {
            status: 403,
            headers: vec![("Content-Encoding".into(), "br".into())],
            body: BROTLI_ABCDEF.to_vec(),
        });
        let mut spec = request(&server, "GET");
        spec.headers.push(("accept-encoding".into(), "br".into()));
        let response = execute(spec, b"", &AtomicBool::new(false)).unwrap();
        assert_eq!(response.status, 403);
        assert_eq!(response.body, b"abcdef");
        let sent = server.requests().pop().unwrap();
        let encodings: Vec<_> = sent
            .headers
            .iter()
            .filter(|(key, _)| key.eq_ignore_ascii_case("accept-encoding"))
            .collect();
        assert_eq!(encodings.len(), 1);
        assert_eq!(encodings[0].1, "br");
    }

    #[test]
    fn timeout_includes_waiting_for_the_body() {
        let (ready, _seen) = std::sync::mpsc::channel();
        let (resume, blocked) = std::sync::mpsc::channel();
        let blocked = std::sync::Mutex::new(Some(blocked));
        let server = TestServer::start(move |_| Reply::PausedBody {
            body: vec![1],
            ready: ready.clone(),
            resume: blocked.lock().unwrap().take().unwrap(),
        });
        let mut spec = request(&server, "GET");
        spec.timeout_ms = 100;
        let result = execute(spec, b"", &AtomicBool::new(false));
        let _ = resume.send(());
        assert_eq!(result.err(), Some(Failure::Timeout));
    }

    #[test]
    fn a_refused_certificate_is_a_tls_failure() {
        let refused = rustls::Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer);
        let direct = ureq::Error::Rustls(refused.clone());
        assert_eq!(classify(direct), Failure::Tls);
        // The handshake runs inside the first write, which reports it as an I/O error.
        let inside = io::Error::new(io::ErrorKind::InvalidData, refused);
        assert_eq!(classify(ureq::Error::Io(inside)), Failure::Tls);
    }

    #[test]
    fn a_failed_lookup_is_host_not_found() {
        let server = TestServer::start(|_| Reply::status(200));
        let mut request = request(&server, "GET");
        request.url = "http://bale-test.invalid/".into();
        let result = execute(request, b"", &AtomicBool::new(false));
        assert_eq!(result.err(), Some(Failure::HostNotFound));
    }

    #[test]
    fn cancelled_before_start_sends_nothing() {
        let server = TestServer::start(|_| Reply::status(200));
        assert_eq!(
            execute(request(&server, "GET"), b"", &AtomicBool::new(true)).err(),
            Some(Failure::Cancelled)
        );
        assert!(server.requests().is_empty());
    }
}
