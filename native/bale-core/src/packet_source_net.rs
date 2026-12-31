//! HTTP transport for the packet source. Callers wait on a condition variable, while request
//! workers own their sockets and can finish independently after a stream closes.

use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_void};
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use huitzil_packet_source::types::{Net, Request as NetRequest};
use ureq::ResponseExt;

use crate::auth_client::AuthClient;
use crate::media_fault;
use crate::outage_budget::{OutageBudget, Policy};
use crate::packet_source::lock;
use crate::progressive_stream::{CHUNK_SIZE, ProgressiveStats, READ_STALL, Transfer};
use crate::range_stream::StreamError;

const LIST: u32 = 1;
const INIT: u32 = 2;
const MEDIA: u32 = 3;
const CAPACITY: usize = 1024 * 1024;
const INTERRUPTED: i32 = -1;
const NETWORK: Failure = Failure::stream(StreamError::Network);
const STOPPED: Failure = Failure {
    code: INTERRUPTED,
    transient: false,
};

#[derive(Clone, Copy)]
struct Failure {
    code: i32,
    transient: bool,
}

impl Failure {
    const fn stream(error: StreamError) -> Self {
        Self {
            code: -(100 + error as i32),
            transient: matches!(
                error,
                StreamError::Network | StreamError::Busy | StreamError::ShortBody
            ),
        }
    }

    fn status(status: u16) -> Self {
        Self {
            code: -(1000 + i32::from(status)),
            transient: matches!(status, 408 | 429 | 500..=599),
        }
    }
}

#[derive(Default)]
struct Signal {
    /// How many interrupts there were: a call that began before the latest one is over, even if the
    /// interrupt ended before the call woke.
    generation: u64,
    interrupted: bool,
    started: bool,
}

impl Signal {
    /// Whether a call that began at `generation` must return. Its stream stays usable.
    fn interrupts(&self, generation: u64) -> bool {
        self.interrupted || self.generation != generation
    }
}

#[derive(Default)]
struct Transfers {
    bytes: u64,
    us: u64,
    active: Vec<Arc<Mutex<Transfer>>>,
}

pub(crate) struct Host {
    pub client: Arc<AuthClient>,
    server: String,
    playlist: String,
    started_at: Instant,
    opened: AtomicBool,
    signal: Mutex<Signal>,
    changed: Condvar,
    #[cfg(test)]
    waiting: AtomicU64,
    outage: Mutex<OutageBudget>,
    downloaded_bytes: AtomicU64,
    download_us: AtomicU64,
    transfers: Mutex<Transfers>,
}

impl Host {
    pub fn new(client: Arc<AuthClient>, server: String, playlist: String, policy: Policy) -> Self {
        Self {
            client,
            server,
            playlist,
            started_at: Instant::now(),
            opened: AtomicBool::new(false),
            signal: Mutex::default(),
            changed: Condvar::new(),
            #[cfg(test)]
            waiting: AtomicU64::new(0),
            outage: Mutex::new(OutageBudget::new(policy)),
            downloaded_bytes: AtomicU64::new(0),
            download_us: AtomicU64::new(0),
            transfers: Mutex::default(),
        }
    }

    pub fn net(ctx: *const Self) -> Net {
        Net {
            ctx: ctx.cast_mut().cast(),
            open: Some(open),
            read: Some(read),
            final_uri: Some(final_uri),
            close: Some(close),
            interrupt: Some(interrupt),
            released: Some(released),
            ..Net::new()
        }
    }

    pub fn start(&self) {
        lock(&self.signal).started = true;
        self.changed.notify_all();
    }

    pub fn opened(&self) {
        self.opened.store(true, Ordering::Release);
    }

    pub fn close(&self) {
        self.interrupt(true);
        self.client.close();
    }

    fn interrupt(&self, on: bool) {
        let mut signal = lock(&self.signal);
        if on {
            signal.generation = signal.generation.wrapping_add(1);
        }
        signal.interrupted = on;
        self.changed.notify_all();
        drop(signal);
        if on {
            self.client.wake_waiters();
        }
    }

    fn wait<'a>(&self, signal: MutexGuard<'a, Signal>) -> MutexGuard<'a, Signal> {
        #[cfg(test)]
        self.waiting.fetch_add(1, Ordering::Release);
        let signal = self
            .changed
            .wait(signal)
            .unwrap_or_else(PoisonError::into_inner);
        #[cfg(test)]
        self.waiting.fetch_sub(1, Ordering::Release);
        signal
    }

    fn wake(&self) {
        let _signal = lock(&self.signal);
        self.changed.notify_all();
    }

    fn now_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    pub fn stats(&self) -> ProgressiveStats {
        let transfers = lock(&self.transfers);
        let (transfer_bytes, transfer_us) =
            transfers
                .active
                .iter()
                .fold((transfers.bytes, transfers.us), |(bytes, us), body| {
                    let (body_bytes, body_us) = lock(body).totals();
                    (bytes + body_bytes, us + body_us)
                });
        ProgressiveStats {
            downloaded_bytes: self.downloaded_bytes.load(Ordering::Relaxed),
            download_us: self.download_us.load(Ordering::Relaxed),
            transfer_bytes,
            transfer_us,
            ..ProgressiveStats::default()
        }
    }
}

/// Each live response has its own first-read and minimum-duration accounting.
struct BodyTransfer<'a> {
    host: &'a Host,
    transfer: Arc<Mutex<Transfer>>,
}

impl<'a> BodyTransfer<'a> {
    fn new(host: &'a Host) -> Self {
        let transfer = Arc::new(Mutex::default());
        lock(&host.transfers).active.push(transfer.clone());
        Self { host, transfer }
    }
}

impl Drop for BodyTransfer<'_> {
    fn drop(&mut self) {
        let mut transfers = lock(&self.host.transfers);
        let (bytes, us) = lock(&self.transfer).totals();
        transfers.bytes += bytes;
        transfers.us += us;
        transfers
            .active
            .retain(|body| !Arc::ptr_eq(body, &self.transfer));
    }
}

#[derive(Default)]
struct Buffer {
    final_uri: Option<CString>,
    bytes: VecDeque<u8>,
    end: Option<i32>,
    /// The library took some of the bytes: a cut body can only go on after them.
    taken: bool,
}

struct Request {
    host: Arc<Host>,
    kind: u32,
    uri: String,
    offset: u64,
    len: Option<u64>,
    closed: AtomicBool,
    buffer: Mutex<Buffer>,
}

impl Request {
    /// The worker's work is over. An interrupt ends the library's calls, not the request.
    fn stopped(&self) -> bool {
        self.closed.load(Ordering::Acquire) || self.host.client.is_closed()
    }

    /// A cut list can have grown by the time it is asked for again, so one nobody has read from starts over.
    fn restart_list(&self) -> bool {
        let mut buffer = lock(&self.buffer);
        let restart = self.kind == LIST && !buffer.taken;
        if restart {
            buffer.bytes.clear();
        }
        restart
    }

    fn wait_delay(&self, delay: Duration) -> bool {
        let start = Instant::now();
        let mut signal = lock(&self.host.signal);
        while !self.stopped() {
            let Some(left) = delay.checked_sub(start.elapsed()) else {
                return true;
            };
            signal = self
                .host
                .changed
                .wait_timeout(signal, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        false
    }

    fn wait_for_room(&self) -> Result<usize, Failure> {
        let mut signal = lock(&self.host.signal);
        loop {
            if self.stopped() {
                return Err(STOPPED);
            }
            let room = CAPACITY - lock(&self.buffer).bytes.len();
            if room > 0 {
                return Ok(room.min(CHUNK_SIZE));
            }
            signal = self.host.wait(signal);
        }
    }

    fn run(&self) -> Result<(), Failure> {
        let mut signal = lock(&self.host.signal);
        while !signal.started && !self.stopped() {
            signal = self.host.wait(signal);
        }
        if self.stopped() {
            return Err(STOPPED);
        }
        drop(signal);
        let mut received = 0;
        let mut expected = None;
        loop {
            let failure = match self.receive(&mut received, &mut expected) {
                Ok(()) => return Ok(()),
                Err(failure) => failure,
            };
            if !failure.transient || !self.host.opened.load(Ordering::Acquire) {
                return Err(failure);
            }
            if self.stopped() {
                return Err(STOPPED);
            }
            let Some(delay) = lock(&self.host.outage).failed(self.host.now_ms()) else {
                media_fault::count(&media_fault::HLS_GIVEN_UP);
                return Err(failure);
            };
            media_fault::count(&media_fault::HLS_RETRIES);
            if !self.wait_delay(Duration::from_millis(delay)) {
                return Err(STOPPED);
            }
            if self.restart_list() {
                received = 0;
                expected = None;
            }
        }
    }

    fn response(&self) -> Result<ureq::http::Response<ureq::Body>, Failure> {
        let range = match self.len {
            None => None,
            Some(0) => Some(format!("bytes={}-{}", self.offset, self.offset)),
            Some(len) => {
                let end = self
                    .offset
                    .checked_add(len - 1)
                    .ok_or_else(|| Failure::stream(StreamError::InvalidRange))?;
                Some(format!("bytes={}-{}", self.offset, end))
            }
        };
        self.host
            .client
            .get_until(
                &self.uri,
                range.as_deref(),
                |request| {
                    if self.kind == LIST {
                        request
                    } else {
                        request
                            .config()
                            .timeout_global(None)
                            .timeout_per_read(Some(READ_STALL))
                            .build()
                    }
                },
                || self.stopped(),
                |delay| self.wait_delay(delay),
            )
            .map_err(Failure::stream)
    }

    fn receive(&self, received: &mut u64, expected: &mut Option<u64>) -> Result<(), Failure> {
        if self.len == Some(0) && self.kind != LIST {
            return Ok(());
        }
        let response = self.response()?;
        let status = response.status();
        if !status.is_success() {
            return Err(Failure::status(status.as_u16()));
        }
        let headers = response.headers();
        let length = headers
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok());
        let (start, end) = if status.as_u16() == 206 {
            let Some((start, end)) = headers
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .and_then(content_range)
            else {
                return Err(Failure::stream(StreamError::InvalidRange));
            };
            if self.len.is_none() || start != self.offset {
                return Err(Failure::stream(StreamError::InvalidRange));
            }
            (start, Some(end))
        } else if status.as_u16() == 200 {
            (0, length)
        } else {
            return Err(Failure::stream(StreamError::InvalidRange));
        };
        if *received > 0 && expected.is_some() && length.is_some() && *expected != length {
            return Err(Failure::stream(StreamError::InvalidRange));
        }
        if *received == 0 {
            *expected = length;
        }
        let skip = self
            .offset
            .checked_sub(start)
            .and_then(|skip| skip.checked_add(*received))
            .ok_or_else(|| Failure::stream(StreamError::InvalidRange))?;
        let mut remaining = self.len.map(|len| len - *received);
        if let (Some(end), Some(remaining)) = (end, remaining)
            && end.saturating_sub(skip) < remaining
        {
            return Err(Failure::stream(StreamError::ShortBody));
        }
        if self.kind == LIST {
            let mut buffer = lock(&self.buffer);
            if buffer.final_uri.is_none() {
                buffer.final_uri =
                    Some(CString::new(response.get_uri().to_string()).map_err(|_| NETWORK)?);
            }
            drop(buffer);
            self.host.wake();
        }
        let mut reader = response
            .into_body()
            .into_with_config()
            .limit(u64::MAX)
            .reader();
        let transfer = (self.kind == MEDIA).then(|| BodyTransfer::new(&self.host));
        let mut skip = skip;
        let mut data = vec![0; CHUNK_SIZE];
        if skip == 0 {
            lock(&self.host.outage).succeeded(self.host.now_ms());
        }
        while remaining != Some(0) {
            let room = self.wait_for_room()? as u64;
            let count = if skip > 0 {
                skip.min(CHUNK_SIZE as u64)
            } else {
                room.min(remaining.unwrap_or(u64::MAX))
            };
            let started = Instant::now();
            let result = if media_fault::outage() {
                Err(std::io::ErrorKind::ConnectionReset.into())
            } else {
                reader.read(&mut data[..count as usize])
            };
            let us = started.elapsed().as_micros() as u64;
            self.host.download_us.fetch_add(us, Ordering::Relaxed);
            let count = match result {
                Ok(0) if skip == 0 && remaining.is_none() => return Ok(()),
                Ok(0) => return Err(Failure::stream(StreamError::ShortBody)),
                Ok(count) => count as u64,
                Err(_) => {
                    if *received > 0 {
                        media_fault::count(&media_fault::HLS_RESUMES);
                    }
                    return Err(NETWORK);
                }
            };
            self.host
                .downloaded_bytes
                .fetch_add(count, Ordering::Relaxed);
            if let Some(body) = &transfer {
                lock(&body.transfer).read(count, us);
            }
            if self.stopped() {
                return Err(STOPPED);
            }
            if skip > 0 {
                skip -= count;
                if skip == 0 {
                    lock(&self.host.outage).succeeded(self.host.now_ms());
                }
                continue;
            }
            *received += count;
            if let Some(left) = &mut remaining {
                *left -= count;
            }
            lock(&self.buffer).bytes.extend(&data[..count as usize]);
            self.host.wake();
        }
        Ok(())
    }
}

/// Return the start and exclusive end relative to the start of this response.
fn content_range(value: &str) -> Option<(u64, u64)> {
    let (range, _) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let start = start.parse::<u64>().ok()?;
    let end = end.parse::<u64>().ok()?;
    Some((start, end.checked_sub(start)?.checked_add(1)?))
}

unsafe extern "C" fn open(
    ctx: *mut c_void,
    input: *const NetRequest,
    out: *mut *mut c_void,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the packet source keeps ctx and the request descriptor live during the call.
        let host = unsafe { &*ctx.cast::<Host>() };
        let signal = lock(&host.signal);
        if signal.interrupted || host.client.is_closed() {
            return INTERRUPTED;
        }
        let generation = signal.generation;
        drop(signal);
        // SAFETY: input and uri are borrowed for this callback.
        let input = unsafe { &*input };
        // SAFETY: the caller supplies a NUL-terminated URI.
        let Ok(uri) = (unsafe { CStr::from_ptr(input.uri) }).to_str() else {
            return Failure::stream(StreamError::HlsUnsupported).code;
        };
        let uri = if uri == host.playlist {
            uri.to_owned()
        } else {
            let Some(uri) = crate::hls::resolve_child(&host.playlist, uri, &host.server) else {
                return Failure::stream(StreamError::HlsUnsupported).code;
            };
            uri
        };
        if !matches!(input.kind, LIST | INIT | MEDIA) {
            return Failure::stream(StreamError::HlsUnsupported).code;
        }
        // SAFETY: released cannot occur while this callback uses ctx. Take a worker-owned reference.
        let host = unsafe {
            Arc::increment_strong_count(ctx.cast::<Host>());
            Arc::from_raw(ctx.cast::<Host>())
        };
        let request = Arc::new(Request {
            host,
            kind: input.kind,
            uri,
            offset: input.offset,
            len: (input.offset != 0 || input.len != u64::MAX).then_some(input.len),
            closed: AtomicBool::new(false),
            buffer: Mutex::default(),
        });
        let worker = request.clone();
        if std::thread::Builder::new()
            .spawn(move || {
                let result =
                    catch_unwind(AssertUnwindSafe(|| worker.run())).unwrap_or(Err(NETWORK));
                lock(&worker.buffer).end = Some(result.err().map_or(0, |failure| failure.code));
                worker.host.wake();
            })
            .is_err()
        {
            return NETWORK.code;
        }
        let mut signal = lock(&request.host.signal);
        loop {
            if signal.interrupts(generation) || request.stopped() {
                request.closed.store(true, Ordering::Release);
                request.host.changed.notify_all();
                drop(signal);
                request.host.client.wake_waiters();
                return INTERRUPTED;
            }
            let buffer = lock(&request.buffer);
            if input.kind != LIST || buffer.final_uri.is_some() {
                break;
            }
            if let Some(end) = buffer.end {
                return end;
            }
            drop(buffer);
            signal = request.host.wait(signal);
        }
        // SAFETY: out is writable. The library returns this reference in close.
        unsafe { *out = Arc::into_raw(request.clone()).cast_mut().cast() };
        0
    }))
    .unwrap_or(NETWORK.code)
}

unsafe extern "C" fn read(_: *mut c_void, stream: *mut c_void, out: *mut u8, len: u64) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the library keeps the stream reference live for this call.
        let request = unsafe { &*stream.cast::<Request>() };
        let mut signal = lock(&request.host.signal);
        let generation = signal.generation;
        loop {
            if signal.interrupts(generation) || request.stopped() {
                return i64::from(INTERRUPTED);
            }
            let mut buffer = lock(&request.buffer);
            // A list is handed out once it is whole (or the buffer full), so a cut one can start over.
            let ready = request.kind != LIST
                || buffer.taken
                || buffer.end.is_some()
                || buffer.bytes.len() >= CAPACITY;
            let count = if ready {
                len.min(buffer.bytes.len() as u64) as usize
            } else {
                0
            };
            if count > 0 {
                // SAFETY: the caller supplies len writable bytes, and count is bounded by CAPACITY.
                let out = unsafe { std::slice::from_raw_parts_mut(out, count) };
                buffer.bytes.read_exact(out).expect("in-memory queue read");
                buffer.taken = true;
                request.host.changed.notify_all();
                return count as i64;
            }
            if len == 0 {
                return 0;
            }
            if let Some(end) = buffer.end {
                return i64::from(end);
            }
            drop(buffer);
            signal = request.host.wait(signal);
        }
    }))
    .unwrap_or(i64::from(NETWORK.code))
}

unsafe extern "C" fn final_uri(_: *mut c_void, stream: *mut c_void) -> *const c_char {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the library keeps the stream live, and the URI is immutable once set.
        let request = unsafe { &*stream.cast::<Request>() };
        lock(&request.buffer)
            .final_uri
            .as_ref()
            .map_or(std::ptr::null(), |uri| uri.as_ptr())
    }))
    .unwrap_or(std::ptr::null())
}

unsafe extern "C" fn close(_: *mut c_void, stream: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: exactly one close consumes the reference returned in open.
        let request = unsafe { Arc::from_raw(stream.cast::<Request>()) };
        request.closed.store(true, Ordering::Release);
        request.host.wake();
        request.host.client.wake_waiters();
    }));
}

unsafe extern "C" fn interrupt(ctx: *mut c_void, on: i32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: ctx is live through the last callback.
        unsafe { &*ctx.cast::<Host>() }.interrupt(on != 0);
    }));
}

unsafe extern "C" fn released(ctx: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the library gives back the one ctx reference exactly once.
        drop(unsafe { Arc::from_raw(ctx.cast::<Host>()) });
    }));
}

#[cfg(test)]
#[path = "packet_source_net_tests.rs"]
mod tests;
