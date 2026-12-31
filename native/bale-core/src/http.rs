//! The HTTP client of every Rust request. Its connection pools share DNS and working addresses for the
//! life of the app.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use rustls::crypto::CryptoProvider;
use rustls::crypto::ring::{
    self,
    kx_group::{SECP256R1, SECP384R1, X25519},
};
use ureq::tls::{RootCerts, TlsConfig};

/// Whose connections a request takes.
///
/// ureq hands out the connection that has rested longest, so requests that share connections take turns on all of them.
/// A film that shared the menus' came back to each only after seconds, and a server sends slowly at first on a
/// connection that has rested (RFC 5681, section 4.1): on a far line every block took as long as on a new connection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pool {
    Menus,
    /// What plays, and nothing else.
    Film,
}

/// Runs `call` with the agent for `url`'s host: the one with bundled roots, or, once it found
/// an unknown issuer on this host, the one that asks the system (which can fetch an intermediate).
pub fn with_agent<T>(
    pool: Pool,
    url: &str,
    call: impl Fn(&ureq::Agent) -> Result<T, ureq::Error>,
) -> Result<T, ureq::Error> {
    if crate::media_fault::server_is_gone() {
        return Err(std::io::Error::from(std::io::ErrorKind::ConnectionRefused).into());
    }
    match pool {
        Pool::Menus => MENUS.with_agent(url, call),
        Pool::Film => FILM.with_agent(url, call),
    }
}

static HOSTS: LazyLock<Hosts> = LazyLock::new(Hosts::default);

static MENUS: LazyLock<AgentPair> = LazyLock::new(|| AgentPair::of(Pool::Menus));
static FILM: LazyLock<AgentPair> = LazyLock::new(|| AgentPair::of(Pool::Film));

pub(crate) fn shared_resolver() -> CachingResolver {
    HOSTS.resolver.clone()
}

/// What was learnt of the hosts that were asked.
#[derive(Clone, Default)]
struct Hosts {
    resolver: CachingResolver,
    /// Those whose issuer only the system knows.
    platform: Arc<Mutex<HashSet<String>>>,
}

/// How many idle connections stay open.
#[derive(Clone, Copy)]
struct Idle {
    per_host: usize,
    all: usize,
}

impl Pool {
    fn idle(self) -> Idle {
        match self {
            // A burst of API calls can leave a dozen connections ready for the next burst.
            Pool::Menus => Idle {
                per_host: 16,
                all: 32,
            },
            // The film reader has three requests on their way (range_stream.rs), to the server or, when that sends
            // them there, to a media node.
            Pool::Film => Idle {
                per_host: 3,
                all: 6,
            },
        }
    }
}

struct AgentPair {
    bundled: ureq::Agent,
    platform: OnceLock<ureq::Agent>,
    platform_roots: RootCerts,
    idle: Idle,
    hosts: Hosts,
}

impl AgentPair {
    fn of(pool: Pool) -> Self {
        Self::new(
            HOSTS.clone(),
            pool.idle(),
            RootCerts::WebPki,
            RootCerts::PlatformVerifier,
        )
    }

    fn new(hosts: Hosts, idle: Idle, bundled_roots: RootCerts, platform_roots: RootCerts) -> Self {
        Self {
            bundled: make_agent(hosts.resolver.clone(), idle, bundled_roots),
            platform: OnceLock::new(),
            platform_roots,
            idle,
            hosts,
        }
    }

    fn platform(&self) -> &ureq::Agent {
        self.platform.get_or_init(|| {
            let (resolver, roots) = (self.hosts.resolver.clone(), self.platform_roots.clone());
            make_agent(resolver, self.idle, roots)
        })
    }

    fn with_agent<T>(
        &self,
        url: &str,
        call: impl Fn(&ureq::Agent) -> Result<T, ureq::Error>,
    ) -> Result<T, ureq::Error> {
        let uri = url.parse::<ureq::http::Uri>().ok();
        let Some(host) = uri.as_ref().and_then(|uri| uri.host()) else {
            // Let ureq report the original URL error.
            return call(&self.bundled);
        };
        let host = host.to_ascii_lowercase();
        let prefers_platform = self
            .hosts
            .platform
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&host);
        if prefers_platform {
            return call(self.platform());
        }
        match call(&self.bundled) {
            Err(error) if unknown_issuer(&error) => {
                // Certificate verification failed during TLS, before the request was sent.
                self.hosts
                    .platform
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(host);
                call(self.platform())
            }
            outcome => outcome,
        }
    }
}

fn unknown_issuer(error: &ureq::Error) -> bool {
    matches!(
        certificate_error(error),
        Some(rustls::CertificateError::UnknownIssuer)
    )
}

/// The TLS error behind `error`: rustls reports it directly or, from inside a read or write, as an I/O error.
pub(crate) fn tls_error(error: &ureq::Error) -> Option<&rustls::Error> {
    match error {
        ureq::Error::Rustls(error) => Some(error),
        ureq::Error::Io(error) => error.get_ref().and_then(|inner| inner.downcast_ref()),
        _ => None,
    }
}

fn certificate_error(error: &ureq::Error) -> Option<&rustls::CertificateError> {
    match tls_error(error) {
        Some(rustls::Error::InvalidCertificate(error)) => Some(error),
        _ => None,
    }
}

/// ring with X25519 first. rustls sends a key for the first group its provider lists, and a server that wants
/// another one asks again: a round trip more for every new connection. ring's own list starts with P-384.
// Deprecated for having no post-quantum key exchange; the alternative, aws-lc-rs, is a C build.
#[allow(deprecated)]
pub(crate) fn tls_provider() -> CryptoProvider {
    CryptoProvider {
        kx_groups: vec![X25519, SECP256R1, SECP384R1],
        ..ring::default_provider()
    }
}

fn make_agent(resolver: CachingResolver, idle: Idle, roots: RootCerts) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .root_certs(roots)
        // ureq is built without a provider and panics if it gets none.
        .unversioned_rustls_crypto_provider(Arc::new(tls_provider()))
        .build();
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .tls_config(tls)
        .max_idle_connections(idle.all)
        .max_idle_connections_per_host(idle.per_host)
        // SocketsHttpHandler's PooledConnectionIdleTimeout; ureq's default is 15 s, which let a
        // spare connection expire between seeks.
        .max_idle_age(Duration::from_secs(60))
        // For requests that name no app themselves: probes, and redirects that leave the server. Never
        // override it per request: ureq then keeps that request out of the pool, one connection each.
        .user_agent("Bale")
        .build();
    ureq::Agent::with_parts(
        config,
        crate::http_connect::connector(resolver.clone()),
        resolver,
    )
}

/// ureq resolves the host before it looks in its connection pool, so every request paid a DNS
/// lookup (on a spawned thread, with a timeout set) even on a warm connection. Resolve each host
/// once a minute instead.
#[derive(Clone, Debug, Default)]
pub(crate) struct CachingResolver(Arc<AddressCache>);

#[derive(Debug, Default)]
struct AddressCache {
    inner: ureq::unversioned::resolver::DefaultResolver,
    resolved: Mutex<HashMap<String, (Instant, Vec<SocketAddr>)>>,
    preferred: Mutex<HashMap<String, SocketAddr>>,
}

pub(crate) fn resolver_key(uri: &ureq::http::Uri) -> String {
    format!(
        "{}://{}",
        uri.scheme_str().unwrap_or_default(),
        uri.authority()
            .map_or("", |a| a.as_str())
            .to_ascii_lowercase()
    )
}

impl CachingResolver {
    pub(crate) fn address_history(
        &self,
        key: &str,
        addresses: &[SocketAddr],
    ) -> (Option<Instant>, Option<SocketAddr>) {
        let cached_at = self
            .0
            .resolved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .filter(|(_, cached)| cached == addresses)
            .map(|(at, _)| *at);
        let preferred = self
            .0
            .preferred
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .copied();
        (cached_at, preferred)
    }

    pub(crate) fn forget_resolution(&self, key: &str, cached_at: Option<Instant>) {
        let mut cache = self
            .0
            .resolved
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // A concurrent request might already have refreshed this entry.
        if cache.get(key).is_some_and(|(at, _)| Some(*at) == cached_at) {
            cache.remove(key);
        }
    }

    pub(crate) fn remember_address(&self, key: String, address: SocketAddr) {
        self.0
            .preferred
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, address);
    }
}

impl ureq::unversioned::resolver::Resolver for CachingResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        const FRESH: Duration = Duration::from_secs(60);
        let key = resolver_key(uri);
        let cache = self
            .0
            .resolved
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((at, addresses)) = cache.get(&key)
            && at.elapsed() < FRESH
        {
            let mut resolved = self.empty();
            for address in addresses {
                resolved.push(*address);
            }
            return Ok(resolved);
        }
        drop(cache);
        let resolved = match self.0.inner.resolve(uri, config, timeout) {
            // ureq hands on the system's failed lookup as an I/O error, which looks like a lost connection.
            Err(ureq::Error::Io(_)) => return Err(ureq::Error::HostNotFound),
            outcome => outcome?,
        };
        let addresses = resolved.iter().copied().collect();
        self.0
            .resolved
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, (Instant::now(), addresses));
        Ok(resolved)
    }
}

/// Opens a connection for the film to `url`'s host in the background: a small GET whose response is read
/// to its end, so the connection returns to the pool. Without it the film's first requests, and the one
/// after every seek of a progressive remux (which drops its unfinished connection), pay TCP and TLS
/// handshakes (~0.4 s at 150 ms RTT). Failures are ignored; nothing is logged.
pub fn warm(url: String) {
    warm_after(url, Duration::ZERO);
}

/// As [`warm`], one more connection beside the one that waits in the pool: the request that the caller sends right after
/// this has taken that one by then.
pub fn warm_another(url: String) {
    warm_after(url, Duration::from_millis(30));
}

fn warm_after(url: String, wait: Duration) {
    warming_add(&url, 1);
    let key = url.clone();
    let spawned = std::thread::Builder::new()
        .name("bale-http-warm".into())
        .spawn(move || {
            std::thread::sleep(wait);
            warm_now(&url);
            warming_add(&url, -1);
        });
    if spawned.is_err() {
        warming_add(&key, -1);
    }
}

/// Warm-ups of `url` not finished yet: until 0, the connection may not be back in the pool.
#[cfg(test)]
pub fn warming(url: &str) -> usize {
    warming_counts()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(url)
        .copied()
        .unwrap_or(0)
}

fn warming_counts() -> &'static std::sync::Mutex<std::collections::HashMap<String, usize>> {
    static COUNTS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, usize>>> =
        std::sync::OnceLock::new();
    COUNTS.get_or_init(Default::default)
}

fn warming_add(url: &str, delta: isize) {
    let mut counts = warming_counts()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let count = counts.entry(url.to_owned()).or_default();
    *count = count.saturating_add_signed(delta);
    if *count == 0 {
        counts.remove(url);
    }
}

/// The warm-up request; the connection is back in the pool when this returns.
fn warm_now(url: &str) {
    let started = Instant::now();
    let budget = Duration::from_secs(10);
    if let Ok(response) = crate::http_redirect::get(Pool::Film, url, &[], |request| {
        request
            .config()
            .timeout_global(Some(budget.saturating_sub(started.elapsed())))
            .build()
    }) {
        let mut body = response
            .into_body()
            .into_with_config()
            .limit(64 * 1024)
            .reader();
        let _ = std::io::copy(&mut body, &mut std::io::sink());
    }
}

/// How often a busy server is asked again: 429, 503 and 504 are retried up to three times, after
/// the response's Retry-After (seconds or an HTTP date) or else 3 s doubling per attempt (3, 6, 12
/// s), never more than 180 s. (docs/rust-port.md, "Connections".)
pub const MAX_RETRIES: u32 = 3;
const RETRY_BASE: Duration = Duration::from_secs(3);
const RETRY_CAP: Duration = Duration::from_secs(180);

/// A server that asks to be left alone for a while.
pub fn is_busy(status: u16) -> bool {
    matches!(status, 429 | 503 | 504)
}

/// The wait before retry `attempt` (1-based) of a response with `status`, or None when it is not
/// retried. `now` is the Unix time in seconds, for a Retry-After date.
pub fn retry_delay(
    status: u16,
    retry_after: Option<&str>,
    attempt: u32,
    now: u64,
) -> Option<Duration> {
    if !is_busy(status) || attempt == 0 || attempt > MAX_RETRIES {
        return None;
    }
    let after = retry_after.map(str::trim).and_then(|value| {
        value
            .parse::<u64>()
            .ok()
            .map(Duration::from_secs)
            .or_else(|| http_date(value).map(|at| Duration::from_secs(at.saturating_sub(now))))
    });
    let delay = after.unwrap_or_else(|| RETRY_BASE * 2u32.pow(attempt - 1));
    Some(delay.min(RETRY_CAP))
}

/// A Retry-After, which is in seconds or a date, in milliseconds from `now` (since 1970); none when it is neither. For
/// callers that wait by themselves instead of by [`retry_delay`].
pub(crate) fn retry_after_ms(value: &str, now: Duration) -> Option<i64> {
    let value = value.trim();
    if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
        let seconds: i64 = value.parse().ok()?;
        return Some(seconds.min(i64::MAX / 1000) * 1000);
    }
    let wait = Duration::from_secs(http_date(value)?).saturating_sub(now);
    i64::try_from(wait.as_millis()).ok()
}

pub(crate) fn since_1970() -> Duration {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
}

/// An IMF-fixdate (`Sun, 06 Nov 1994 08:49:37 GMT`) as Unix seconds.
pub fn http_date(value: &str) -> Option<u64> {
    let mut parts = value.split_whitespace();
    let (_weekday, day, month, year, time, zone) = (
        parts.next()?,
        parts.next()?.parse::<u64>().ok()?,
        parts.next()?,
        parts.next()?.parse::<i64>().ok()?,
        parts.next()?,
        parts.next()?,
    );
    if zone != "GMT" || parts.next().is_some() {
        return None;
    }
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS.iter().position(|m| *m == month)? as i64 + 1;
    let mut clock = time.split(':').map(|part| part.parse::<u64>().ok());
    let (hour, minute, second) = (clock.next()??, clock.next()??, clock.next()??);
    if !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 || year < 1970 {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days as u64 * 86_400 + hour * 3600 + minute * 60 + second)
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// How a retried request ended.
pub enum Retried {
    Response(ureq::http::Response<ureq::Body>),
    /// 429/503/504 after every retry: the request has failed, and the stream's own demand retry does
    /// not run.
    Exhausted,
    /// `wait` reported the stream closed.
    Stopped,
}

/// Sends a GET through `call` (which adds `Retry-Attempt: n` when given an attempt number) and
/// retries 429/503/504 per `retry_delay`. `wait` sleeps for a delay and returns false once closed.
/// Transport errors pass through unretried.
pub fn call_with_retry<E>(
    mut call: impl FnMut(Option<u32>) -> Result<ureq::http::Response<ureq::Body>, E>,
    mut wait: impl FnMut(Duration) -> bool,
) -> Result<Retried, E> {
    let mut attempt = 0;
    loop {
        let response = call((attempt > 0).then_some(attempt))?;
        let status = response.status().as_u16();
        if !matches!(status, 429 | 503 | 504) {
            return Ok(Retried::Response(response));
        }
        attempt += 1;
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        drop(response);
        let Some(delay) = retry_delay(status, retry_after.as_deref(), attempt, unix_now()) else {
            return Ok(Retried::Exhausted);
        };
        if !wait(delay) {
            return Ok(Retried::Stopped);
        }
    }
}

#[cfg(test)]
mod retry_tests {
    use super::*;

    #[test]
    fn delays_follow_kiota() {
        let s = |n| Some(Duration::from_secs(n));
        assert_eq!(retry_delay(503, None, 1, 0), s(3));
        assert_eq!(retry_delay(504, None, 2, 0), s(6));
        assert_eq!(retry_delay(429, None, 3, 0), s(12));
        assert_eq!(retry_delay(429, None, 4, 0), None);
        assert_eq!(retry_delay(500, None, 1, 0), None);
        assert_eq!(retry_delay(429, Some("1"), 1, 0), s(1));
        assert_eq!(retry_delay(429, Some(" 900 "), 1, 0), s(180));
        assert_eq!(retry_delay(503, Some("soon"), 2, 0), s(6));
        let at = http_date("Sun, 06 Nov 1994 08:49:37 GMT").unwrap();
        assert_eq!(at, 784_111_777);
        assert_eq!(
            retry_delay(503, Some("Sun, 06 Nov 1994 08:49:42 GMT"), 1, at),
            s(5)
        );
        assert_eq!(
            retry_delay(503, Some("Sun, 06 Nov 1994 08:49:30 GMT"), 1, at),
            s(0)
        );
        assert_eq!(http_date("Sun, 06 Nov 1994 08:49:37 PST"), None);
        assert_eq!(
            http_date("Tue, 29 Feb 2028 00:00:00 GMT"),
            Some(1_835_395_200)
        );
    }

    #[test]
    fn a_wait_is_in_seconds_or_a_date() {
        let now = Duration::from_millis(1_764_072_000_250);
        for (value, wait) in [
            ("5", Some(5000)),
            (" 30 ", Some(30_000)),
            ("9223372036854775807", Some(9_223_372_036_854_775_000)),
            ("Tue, 25 Nov 2025 12:01:30 GMT", Some(89_750)),
            ("Tue, 25 Nov 2025 11:00:00 GMT", Some(0)),
            ("9223372036854775808", None),
            ("-5", None),
            ("+5", None),
            ("1.5", None),
            ("soon", None),
            ("", None),
        ] {
            assert_eq!(retry_after_ms(value, now), wait, "{value}");
        }
    }
}

#[cfg(test)]
mod tls_tests {
    use super::*;
    use std::io::Read;

    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread::{self, JoinHandle};

    use rcgen::{BasicConstraints, CertificateParams, IsCa, KeyPair, date_time_ymd};
    use rustls::CertificateError;
    use rustls::pki_types::PrivatePkcs8KeyDer;

    struct TlsServer {
        url: String,
        ca: RootCerts,
        counts: Arc<ServerCounts>,
        thread: Option<JoinHandle<()>>,
    }

    #[derive(Default)]
    struct ServerCounts {
        stop: AtomicBool,
        handshakes: AtomicUsize,
        requests: AtomicUsize,
    }

    impl TlsServer {
        fn start(name: &str, expired: bool) -> Self {
            let mut ca = CertificateParams::default();
            ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
            let ca_key = KeyPair::generate().unwrap();
            let ca = ca.self_signed(&ca_key).unwrap();
            let roots =
                RootCerts::new_with_certs(&[ureq::tls::Certificate::from_der(ca.der()).to_owned()]);
            let mut leaf = CertificateParams::new(vec![name.to_owned()]).unwrap();
            if expired {
                leaf.not_after = date_time_ymd(2000, 1, 1);
            }
            let key = KeyPair::generate().unwrap();
            let cert = leaf.signed_by(&key, &ca, &ca_key).unwrap();
            let config = rustls::ServerConfig::builder_with_provider(Arc::new(tls_provider()))
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(
                    vec![cert.der().clone()],
                    PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
                )
                .unwrap();
            let config = Arc::new(config);
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            listener.set_nonblocking(true).unwrap();
            let counts = Arc::new(ServerCounts::default());
            let seen = counts.clone();
            let thread = thread::spawn(move || {
                while !seen.stop.load(Ordering::Relaxed) {
                    let (socket, _) = match listener.accept() {
                        Ok(accepted) => accepted,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(2));
                            continue;
                        }
                        Err(error) => panic!("{error}"),
                    };
                    socket
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    socket
                        .set_write_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    let tls = rustls::ServerConnection::new(config.clone()).unwrap();
                    seen.handshakes.fetch_add(1, Ordering::Relaxed);
                    let stream = rustls::StreamOwned::new(tls, socket);
                    let mut request = BufReader::new(stream);
                    let mut line = String::new();
                    let mut body = 0;
                    loop {
                        line.clear();
                        match request.read_line(&mut line) {
                            Ok(n) if n > 0 && line != "\r\n" => {
                                let line = line.to_ascii_lowercase();
                                if let Some(length) = line.strip_prefix("content-length:") {
                                    body = length.trim().parse().unwrap();
                                }
                            }
                            _ => break,
                        }
                    }
                    if line == "\r\n" {
                        // Closed with something unread, a connection is reset, and the answer may be lost with it.
                        std::io::copy(&mut request.by_ref().take(body), &mut std::io::sink())
                            .unwrap();
                        seen.requests.fetch_add(1, Ordering::Relaxed);
                        request.get_mut()
                            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .unwrap();
                    }
                }
            });
            Self {
                url: format!("https://{address}/"),
                ca: roots,
                counts,
                thread: Some(thread),
            }
        }

        fn counts(&self) -> (usize, usize) {
            (
                self.counts.handshakes.load(Ordering::Relaxed),
                self.counts.requests.load(Ordering::Relaxed),
            )
        }
    }

    impl Drop for TlsServer {
        fn drop(&mut self) {
            self.counts.stop.store(true, Ordering::Relaxed);
            self.thread.take().unwrap().join().unwrap();
        }
    }

    fn agents(bundled_roots: RootCerts, platform_roots: RootCerts) -> AgentPair {
        let idle = Pool::Menus.idle();
        AgentPair::new(Hosts::default(), idle, bundled_roots, platform_roots)
    }

    #[test]
    fn events_upgrade_is_sent_once_after_unknown_issuer() {
        let server = TlsServer::start("127.0.0.1", false);
        let agents = agents(RootCerts::WebPki, server.ca.clone());
        let result = agents
            .with_agent(&server.url, |agent| {
                crate::events_socket::test_upgrade(agent, &server.url)
            })
            .unwrap();
        assert_eq!(result, Err(200));
        assert_eq!(server.counts(), (2, 1));
    }

    #[test]
    fn unknown_issuer_falls_back_once_and_remembers_the_host() {
        let server = TlsServer::start("127.0.0.1", false);
        let agents = agents(RootCerts::WebPki, server.ca.clone());
        assert!(agents.platform.get().is_none());
        let response = agents
            .with_agent(&server.url, |agent| agent.post(&server.url).send("test"))
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(server.counts(), (2, 1));

        let response = agents
            .with_agent(&server.url, |agent| agent.get(&server.url).call())
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(server.counts(), (3, 2));
    }

    #[test]
    fn refusal_by_both_agents_returns_the_certificate_error() {
        let server = TlsServer::start("127.0.0.1", false);
        let agents = agents(RootCerts::WebPki, RootCerts::WebPki);
        let error = agents
            .with_agent(&server.url, |agent| agent.get(&server.url).call())
            .unwrap_err();
        assert!(unknown_issuer(&error));
        assert_eq!(server.counts(), (2, 0));
    }

    #[test]
    fn expired_or_wrong_name_certificates_do_not_fall_back() {
        for (name, expired) in [("127.0.0.1", true), ("other.test", false)] {
            let server = TlsServer::start(name, expired);
            let agents = agents(server.ca.clone(), server.ca.clone());
            let error = agents
                .with_agent(&server.url, |agent| agent.get(&server.url).call())
                .unwrap_err();
            let certificate = certificate_error(&error).unwrap();
            if expired {
                assert!(matches!(
                    certificate,
                    CertificateError::Expired | CertificateError::ExpiredContext { .. }
                ));
            } else {
                assert!(matches!(
                    certificate,
                    CertificateError::NotValidForName
                        | CertificateError::NotValidForNameContext { .. }
                ));
            }
            assert_eq!(server.counts(), (1, 0));
            assert!(agents.platform.get().is_none());
        }
    }

    #[test]
    fn unknown_issuer_is_recognized_directly_or_inside_io() {
        let unknown = rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer);
        assert!(unknown_issuer(&ureq::Error::Rustls(unknown.clone())));
        assert!(unknown_issuer(&ureq::Error::Io(std::io::Error::other(
            unknown
        ))));
        let expired = rustls::Error::InvalidCertificate(CertificateError::Expired);
        assert!(!unknown_issuer(&ureq::Error::Io(std::io::Error::other(
            expired
        ))));
    }

    /// Guards the order in `tls_provider`.
    #[test]
    fn a_new_connection_offers_an_x25519_key_first() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hello = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut header = [0; 5];
            socket.read_exact(&mut header).unwrap();
            let mut hello = vec![0; usize::from(u16::from_be_bytes([header[3], header[4]]))];
            socket.read_exact(&mut hello).unwrap();
            hello
        });
        // The server hangs up after the first message, so the request itself fails.
        let url = format!("https://{address}/");
        let menus = Pool::Menus;
        assert!(with_agent(menus, &url, |agent| agent.get(&url).call()).is_err());
        const X25519: u16 = 0x001d;
        assert_eq!(first_key_group(&hello.join().unwrap()), Some(X25519));
    }

    /// The group of the first key in a TLS ClientHello (RFC 8446, sections 4.1.2 and 4.2.8).
    fn first_key_group(hello: &[u8]) -> Option<u16> {
        const KEY_SHARE: u16 = 51;
        // The message header, version and random; then the session id, the ciphers and the compression
        // methods, each behind its length; then the length of the extensions.
        let mut rest = hello.get(4 + 2 + 32..)?;
        for width in [1, 2, 1] {
            let (length, after) = rest.split_at_checked(width)?;
            let length = length.iter().fold(0, |n, byte| n << 8 | usize::from(*byte));
            rest = after.get(length..)?;
        }
        rest = rest.get(2..)?;
        while let [kind0, kind1, length0, length1, after @ ..] = rest {
            if u16::from_be_bytes([*kind0, *kind1]) == KEY_SHARE {
                return Some(u16::from_be_bytes([*after.get(2)?, *after.get(3)?]));
            }
            rest = after.get(usize::from(u16::from_be_bytes([*length0, *length1]))..)?;
        }
        None
    }
}
