//! A film through HuitzilAV's `SharedReader`: its settings, and its errors, sign-in and counters in Bale's terms.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use huitzil_core::ByteSource;
use huitzil_transport_http::{HttpConfig, HttpErrorKind, RetryPolicy, SharedReader};

use super::packets::Packets;
use super::{Film, client, known_servers, place};
use crate::auth_client::{REFRESH_WAIT, Refresher};
use crate::range_stream::{RangeStats, StreamError};

/// How much of the film is read ahead: enough for a line that is gone for a while, within what a console has to spare.
const READ_AHEAD: Duration = Duration::from_secs(25);
const LEAST_AHEAD: u64 = 32 << 20;
const MOST_AHEAD: u64 = 180 << 20;

pub struct EngineFile {
    reader: Arc<SharedReader>,
    length: u64,
    supports_ranges: bool,
    login: Arc<Login>,
    counts: Arc<ReadCounts>,
    packets: Mutex<Option<Arc<Packets>>>,
}

/// What the player, or whoever makes its packets, reads of the film.
pub struct ReadCounts {
    reads: AtomicU64,
    bytes: AtomicU64,
    smallest: AtomicU64,
}

impl Default for ReadCounts {
    fn default() -> Self {
        Self {
            reads: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            smallest: AtomicU64::new(u64::MAX),
        }
    }
}

impl ReadCounts {
    pub fn asked(&self, len: usize) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.smallest.fetch_min(len as u64, Ordering::Relaxed);
    }

    pub fn got(&self, count: usize) {
        self.bytes.fetch_add(count as u64, Ordering::Relaxed);
    }
}

fn settings(film: &Film) -> HttpConfig {
    let mut settings = HttpConfig::new(&*film.url);
    settings.headers = film.headers.clone();
    settings.own_connections = true;
    settings.cache_blocks = 16;
    settings.stream_buffer = MOST_AHEAD as u32;
    settings
}

/// What holds for every film: HTTP/3 or HTTP/2 where the server has them, and how often it is asked again.
pub fn requests(mut settings: HttpConfig) -> Result<Arc<SharedReader>, StreamError> {
    (settings.http2, settings.http3) = (true, true);
    settings.retry.total_window_ms = 90_000;
    // The player has another plan ready when a film doesn't open.
    settings.open_retry = Some(RetryPolicy {
        max_attempts: 3,
        total_window_ms: 10_000,
        ..RetryPolicy::default()
    });
    let reader = Arc::new(SharedReader::new(&client::shared()?, settings));
    #[cfg(feature = "debug-probes")]
    super::debug_line::add(&reader);
    Ok(reader)
}

/// The bytes to read ahead in a film of this length; the most of them when its duration isn't known.
fn read_ahead(length: u64, duration: Option<Duration>) -> u32 {
    let share = duration
        .filter(|duration| !duration.is_zero())
        .map_or(1.0, |duration| READ_AHEAD.div_duration_f64(duration));
    (length as f64 * share).clamp(LEAST_AHEAD as f64, MOST_AHEAD as f64) as u32
}

impl From<HttpErrorKind> for StreamError {
    fn from(kind: HttpErrorKind) -> Self {
        use HttpErrorKind::*;
        match kind {
            Aborted => StreamError::Disposed,
            Unauthorized => StreamError::Unauthorized,
            RetryExhausted {
                last_status: Some(status),
            } if crate::http::is_busy(status) => StreamError::Busy,
            Status(_)
            | Forbidden
            | NotFound
            | Gone
            | RetryExhausted {
                last_status: Some(_),
            } => StreamError::Status,
            UnexpectedRange | RangeNotSatisfiable | SourceChanged => StreamError::InvalidRange,
            NoLength => StreamError::NoLength,
            Truncated { .. } => StreamError::ShortBody,
            InvalidInput
            | StreamLost { .. }
            | RetryExhausted { last_status: None }
            | Tls
            | Interrupted => StreamError::Network,
        }
    }
}

impl EngineFile {
    pub fn open(film: Film) -> Result<Self, StreamError> {
        let reader = requests(settings(&film))?;
        let length = reader.open()?;
        reader.set_stream_buffer(read_ahead(length, film.duration));
        let login = Arc::<Login>::default();
        let asked = Arc::downgrade(&login);
        reader.on_login(REFRESH_WAIT, move |generation| {
            if let Some(login) = asked.upgrade() {
                login.rejected(generation);
            }
        });
        let supports_ranges = reader.view(0).seekable();
        let counts = Arc::<ReadCounts>::default();
        if supports_ranges {
            place::announce(&reader, length, film.place);
        }
        Ok(Self {
            reader,
            length,
            supports_ranges,
            login,
            counts,
            packets: Mutex::default(),
        })
    }

    pub fn length(&self) -> u64 {
        self.length
    }

    pub fn supports_ranges(&self) -> bool {
        self.supports_ranges
    }

    pub fn set_headers(&self, headers: Vec<(String, String)>) {
        self.reader.set_headers(headers);
    }

    pub fn set_refresher(&self, refresher: Refresher) -> bool {
        self.login.set(refresher)
    }

    pub fn last_read_failed(&self) -> bool {
        self.reader.last_read_failed()
    }

    pub fn read(&self, position: u64, buffer: &mut [u8]) -> Result<usize, StreamError> {
        // The engine calls an empty buffer a mistake.
        if buffer.is_empty() {
            return Ok(0);
        }
        self.counts.asked(buffer.len());
        let count = self.reader.read_at(position, buffer)?;
        self.counts.got(count);
        Ok(count)
    }

    pub fn stats(&self) -> RangeStats {
        let stats = self.reader.stats();
        let micros = |time: Duration| time.as_micros().min(u128::from(u64::MAX)) as u64;
        RangeStats {
            reads: self.counts.reads.load(Ordering::Relaxed),
            bytes_read: self.counts.bytes.load(Ordering::Relaxed),
            smallest_read: self.counts.smallest.load(Ordering::Relaxed),
            block_fetches: stats.requests,
            cache_hits: stats.cache_hits,
            demand_waits: stats.waited_reads,
            demand_wait_us: micros(stats.read_wait_time),
            max_demand_wait_us: micros(stats.longest_read_wait),
            downloaded_bytes: stats.bytes_received,
            download_us: micros(stats.download_time),
            buffered_bytes: stats.buffered_bytes,
            http3_bytes: stats.http3_bytes,
            retries: stats.retries,
            reconnects: stats.reconnects,
            ..RangeStats::default()
        }
    }

    /// See [`super::FilmReader::open_packets`]. A film that ends meanwhile ends the wait.
    pub fn open_packets(
        &self,
        start: Duration,
        subtitle_track: Option<u32>,
        sound_tracks: Option<u32>,
    ) -> Result<super::PacketAddresses, i32> {
        let opened = if self.supports_ranges {
            let packets = Packets::new(&self.reader, &self.counts, start, subtitle_track);
            packets.and_then(|packets| {
                *self.packets() = Some(Arc::clone(&packets));
                packets.open(sound_tracks)
            })
        } else {
            Err(huitzil_packet_source::types::UNSUPPORTED)
        };
        if opened.is_err() {
            *self.packets() = None;
            // FFmpeg's demuxer opens the film next.
            if self.supports_ranges {
                place::announce(&self.reader, self.length, start);
            }
        }
        opened
    }

    pub fn packet_status(&self) -> Option<i32> {
        self.packets().as_ref().map(|packets| packets.status())
    }

    pub fn packet_repairs(&self) -> Option<super::PacketRepairs> {
        self.packets().as_ref().map(|packets| packets.repairs())
    }

    fn packets(&self) -> MutexGuard<'_, Option<Arc<Packets>>> {
        self.packets.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn close(&self) {
        if let Some(packets) = &*self.packets() {
            packets.cancel();
        }
        self.reader.close();
        self.login.close();
        // This film may have found out that its server has HTTP/3.
        known_servers::save_soon();
    }
}

impl Drop for EngineFile {
    fn drop(&mut self) {
        self.reader.close();
        self.login.close();
    }
}

/// Hands the rejected sign-ins to the film's owner, who has its callback installed a little after the film is open.
#[derive(Default)]
struct Login(Mutex<Owner>);

#[derive(Default)]
enum Owner {
    /// Not there yet; the headers that were rejected meanwhile.
    #[default]
    Expected,
    Awaited(u64),
    Here(Refresher),
    Gone,
}

impl Login {
    /// The callback runs under this lock, so [`Login::close`] waits for a call in progress and none begins after it.
    fn owner(&self) -> MutexGuard<'_, Owner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn rejected(&self, generation: u64) {
        let mut owner = self.owner();
        match &*owner {
            Owner::Here(refresher) => refresher(generation),
            Owner::Expected | Owner::Awaited(_) => *owner = Owner::Awaited(generation),
            Owner::Gone => {}
        }
    }

    fn set(&self, refresher: Refresher) -> bool {
        let mut owner = self.owner();
        match *owner {
            Owner::Gone => return false,
            Owner::Awaited(generation) => refresher(generation),
            Owner::Expected | Owner::Here(_) => {}
        }
        *owner = Owner::Here(refresher);
        true
    }

    fn close(&self) {
        *self.owner() = Owner::Gone;
    }
}

#[cfg(test)]
mod tests;
