//! The authenticated GET shared by the Rust media streams (range_stream.rs, the HLS mode of
//! progressive_stream.rs): the owner's headers with a generation number, the app's rule for 401 (ask
//! the owner for fresh headers once, retry once), and Kiota's retries for 429/503/504
//! (`http::call_with_retry`). Nothing logs; headers are credentials.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::http::Pool;
use crate::range_stream::StreamError;

/// How long a request rejected with 401 waits for the owner's refreshed headers.
pub const REFRESH_WAIT: Duration = Duration::from_secs(15);

/// Asks the stream's owner for fresh headers after a 401, passing the generation of the rejected
/// headers. It must return quickly and deliver them later through `set_headers`.
pub type Refresher = Box<dyn Fn(u64) + Send + Sync>;

/// The request headers and their generation (how many times `set_headers` replaced them).
struct Auth {
    headers: Vec<(String, String)>,
    generation: u64,
    /// The generation a refresh was already requested for, so concurrent 401s ask once.
    requested: Option<u64>,
}

pub struct AuthClient {
    auth: Mutex<Auth>,
    changed: Condvar,
    /// Cleared by `close`, under this lock, so no call into the owner runs after `close` returns.
    refresher: Mutex<Option<Refresher>>,
    /// From the stream's opening until its owner has installed the callback: a 401 waits for it.
    refresher_expected: AtomicBool,
    closed: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type Request = ureq::RequestBuilder<ureq::typestate::WithoutBody>;

impl AuthClient {
    pub fn new(headers: Vec<(String, String)>) -> Self {
        AuthClient {
            auth: Mutex::new(Auth {
                headers,
                generation: 0,
                requested: None,
            }),
            changed: Condvar::new(),
            refresher: Mutex::new(None),
            refresher_expected: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// GET `url` (with `range`, when given) with the current headers; `configure` adjusts the
    /// request (timeouts). 401 refreshes once; busy answers retry; a closed client returns
    /// `Disposed`.
    pub fn get(
        &self,
        url: &str,
        range: Option<&str>,
        configure: impl Fn(Request) -> Request,
    ) -> Result<ureq::http::Response<ureq::Body>, StreamError> {
        self.get_until(
            url,
            range,
            configure,
            || false,
            |delay| self.sleep_unless_closed(delay),
        )
    }

    /// Like get, with a caller-owned stop condition for individual requests.
    pub fn get_until(
        &self,
        url: &str,
        range: Option<&str>,
        configure: impl Fn(Request) -> Request,
        stopped: impl Fn() -> bool,
        wait: impl Fn(Duration) -> bool,
    ) -> Result<ureq::http::Response<ureq::Body>, StreamError> {
        let (response, generation) = self.send(url, range, &configure, &stopped, &wait)?;
        if response.status().as_u16() != 401 {
            return Ok(response);
        }
        drop(response);
        if stopped() || !self.await_refresh(generation, &stopped) {
            return Err(if self.is_closed() || stopped() {
                StreamError::Disposed
            } else {
                StreamError::Unauthorized
            });
        }
        let (response, _) = self.send(url, range, &configure, &stopped, &wait)?;
        if response.status().as_u16() == 401 {
            return Err(StreamError::Unauthorized);
        }
        Ok(response)
    }

    /// One request with the current headers, retried on 429/503/504.
    fn send(
        &self,
        url: &str,
        range: Option<&str>,
        configure: &impl Fn(Request) -> Request,
        stopped: &impl Fn() -> bool,
        wait: &impl Fn(Duration) -> bool,
    ) -> Result<(ureq::http::Response<ureq::Body>, u64), StreamError> {
        if self.is_closed() {
            return Err(StreamError::Disposed);
        }
        let (headers, generation) = {
            let auth = lock(&self.auth);
            (auth.headers.clone(), auth.generation)
        };
        let retried = crate::http::call_with_retry(
            |attempt| {
                if stopped() {
                    return Err(StreamError::Disposed);
                }
                // bale-debug.sh media-fault outage: the server is away.
                if crate::media_fault::outage() {
                    return Err(StreamError::Network);
                }
                crate::http_redirect::get(Pool::Film, url, &headers, |request| {
                    let mut request = configure(request);
                    if let Some(range) = range {
                        request = request.header("Range", range);
                    }
                    if let Some(attempt) = attempt {
                        request = request.header("Retry-Attempt", attempt.to_string());
                    }
                    request
                })
                .map_err(|_| StreamError::Network)
            },
            wait,
        )?;
        match retried {
            crate::http::Retried::Response(response) => Ok((response, generation)),
            crate::http::Retried::Exhausted => Err(StreamError::Busy),
            crate::http::Retried::Stopped => Err(StreamError::Disposed),
        }
    }

    /// A wait that `close` cuts short. False once closed.
    pub fn sleep_unless_closed(&self, delay: Duration) -> bool {
        let deadline = Instant::now() + delay;
        let mut auth = lock(&self.auth);
        while !self.is_closed() {
            let now = Instant::now();
            if now >= deadline {
                return true;
            }
            auth = self
                .changed
                .wait_timeout(auth, deadline - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        false
    }

    /// Waits while the owner still has to install its callback (`expect_refresher`).
    fn await_refresher(&self, generation: u64, deadline: Instant, stopped: &impl Fn() -> bool) {
        let mut auth = lock(&self.auth);
        while self.refresher_expected.load(Ordering::Acquire)
            && auth.generation == generation
            && !self.is_closed()
            && !stopped()
        {
            let now = Instant::now();
            if now >= deadline {
                return;
            }
            auth = self
                .changed
                .wait_timeout(auth, deadline - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Waits for headers newer than `generation`, asking the owner once per generation. False on
    /// timeout, close, or when nobody can refresh.
    fn await_refresh(&self, generation: u64, stopped: &impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + REFRESH_WAIT;
        self.await_refresher(generation, deadline, stopped);
        let ask = {
            let mut auth = lock(&self.auth);
            if auth.generation != generation {
                return true;
            }
            let ask = auth.requested != Some(generation);
            auth.requested = Some(generation);
            ask
        };
        {
            let refresher = lock(&self.refresher);
            match refresher.as_ref() {
                Some(refresh) if ask => refresh(generation),
                Some(_) => {}
                None => {
                    lock(&self.auth).requested = None;
                    return false;
                }
            }
        }
        let mut auth = lock(&self.auth);
        while auth.generation == generation && !self.is_closed() && !stopped() {
            let now = Instant::now();
            if now >= deadline {
                // Let a later 401 ask again rather than wait out a refresh that never came.
                if auth.requested == Some(generation) {
                    auth.requested = None;
                }
                return false;
            }
            auth = self
                .changed
                .wait_timeout(auth, deadline - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        auth.generation != generation
    }

    /// Wake refresh waits so they can observe an individual request's stop condition.
    pub fn wake_waiters(&self) {
        let _auth = lock(&self.auth);
        self.changed.notify_all();
    }

    /// Replaces the headers: later requests use them, and requests waiting after a 401 retry.
    pub fn set_headers(&self, headers: Vec<(String, String)>) {
        let mut auth = lock(&self.auth);
        auth.headers = headers;
        auth.generation += 1;
        auth.requested = None;
        self.changed.notify_all();
    }

    /// The stream is open: its owner gets the handle now and installs its callback next. The stream's threads already
    /// ask for data, and a 401 in between waits for the callback. The opening's own requests don't: the owner renews
    /// its headers and opens again.
    pub fn expect_refresher(&self) {
        self.refresher_expected.store(true, Ordering::Release);
    }

    /// Installs the owner's refresh callback. False once closed (nothing is kept).
    pub fn set_refresher(&self, refresher: Refresher) -> bool {
        let mut slot = lock(&self.refresher);
        if self.is_closed() {
            return false;
        }
        *slot = Some(refresher);
        drop(slot);
        let _auth = lock(&self.auth);
        self.refresher_expected.store(false, Ordering::Release);
        self.changed.notify_all();
        true
    }

    /// Ends waits and refreshes. Waits for a refresh callback in progress; none starts afterwards.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        *lock(&self.refresher) = None;
        let _auth = lock(&self.auth);
        self.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::{Reply, TestServer};
    use std::sync::{Arc, mpsc};

    /// Refuses the first request, telling the test; serves the rest.
    fn refusing_once() -> (TestServer, mpsc::Receiver<()>) {
        let (seen, refused) = mpsc::channel();
        let first = AtomicBool::new(true);
        let server = TestServer::start(move |_| {
            if first.swap(false, Ordering::Relaxed) {
                seen.send(()).unwrap();
                Reply::status(401)
            } else {
                Reply::ok(vec![7])
            }
        });
        (server, refused)
    }

    fn ask(
        client: &Arc<AuthClient>,
        server: &TestServer,
    ) -> std::thread::JoinHandle<Result<u16, StreamError>> {
        let (client, url) = (client.clone(), format!("{}/film", server.base));
        std::thread::spawn(move || {
            client
                .get(&url, None, |request| request)
                .map(|answer| answer.status().as_u16())
        })
    }

    #[test]
    fn a_401_before_the_owner_installed_its_callback_waits_for_it() {
        let _faults = crate::media_fault::tests::exclusive();
        let (server, refused) = refusing_once();
        let client = Arc::new(AuthClient::new(Vec::new()));
        client.expect_refresher();
        let asked = ask(&client, &server);
        refused.recv_timeout(Duration::from_secs(5)).unwrap();
        // Long enough for the refusal to arrive.
        std::thread::sleep(Duration::from_millis(100));
        let owner = Arc::downgrade(&client);
        assert!(client.set_refresher(Box::new(move |generation| {
            assert_eq!(generation, 0);
            owner.upgrade().unwrap().set_headers(Vec::new());
        })));
        assert_eq!(asked.join().unwrap(), Ok(200));
    }

    #[test]
    fn a_401_while_opening_ends_the_request_at_once() {
        let _faults = crate::media_fault::tests::exclusive();
        let (server, _refused) = refusing_once();
        let client = Arc::new(AuthClient::new(Vec::new()));
        let started = Instant::now();
        assert_eq!(
            ask(&client, &server).join().unwrap(),
            Err(StreamError::Unauthorized)
        );
        assert!(started.elapsed() < REFRESH_WAIT / 3);
    }

    #[test]
    fn closing_ends_the_wait_for_the_callback() {
        let _faults = crate::media_fault::tests::exclusive();
        let (server, refused) = refusing_once();
        let client = Arc::new(AuthClient::new(Vec::new()));
        client.expect_refresher();
        let asked = ask(&client, &server);
        refused.recv_timeout(Duration::from_secs(5)).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let closed = Instant::now();
        client.close();
        assert_eq!(asked.join().unwrap(), Err(StreamError::Disposed));
        assert!(closed.elapsed() < REFRESH_WAIT / 3);
    }
}
