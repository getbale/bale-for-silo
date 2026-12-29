//! Debug media faults for console checks (`bale-debug.sh media-fault`) and the recovery counters that
//! command reports. Nothing here changes playback until the debug server arms a fault: faults are memory
//! only and off at start, and the counters only count.
//!
//! - **outage**: for the next N seconds every Rust media request (range opens and blocks, HLS playlists and
//!   segments, the progressive open) fails as a network error, and reads of bodies already open fail too,
//!   as a server that went away mid-response would.
//! - **hang**: for the next N seconds the same requests and reads get no answer at all: each waits, as on a
//!   connection that went silent, until the hang ends or [`HANG_READ_LIMIT`] passes, when it fails as a timeout
//!   would. Closing the stream does not end that wait, as it can't end a blocked socket read.
//! - **empty tail**: the next HLS mount answers a complete playlist's last N segments itself with segments
//!   that hold no media, as Silo answers segments past a finished transcode's real end (hls.rs).
//! - **server**: for the next N seconds no request of any kind gets a connection (http.rs), and films have the outage.
//!   What was already on its way still arrives, and an open socket for events stays open.
//!
//! Films that the engine reads have the outage and the hang from `film_reader/debug_line.rs`.
//!
//! Arming exists only with the `debug-probes` feature (debug-server builds, and the Linux test library): without it
//! there is no `set`, [`outage`] (the hook of both) and [`server_is_gone`] are a constant `false` and [`take_empty_tail`] a
//! constant 0, so the hooks compile to nothing. The counters count in every build.

#[cfg(feature = "debug-probes")]
use std::sync::OnceLock;
#[cfg(feature = "debug-probes")]
use std::sync::atomic::AtomicU32;
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(feature = "debug-probes")]
use std::time::{Duration, Instant};

#[cfg(feature = "debug-probes")]
fn now_ms() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let epoch = *EPOCH.get_or_init(Instant::now);
    epoch.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
}

/// The end of the armed outage on [`now_ms`]'s clock, or 0 for none.
#[cfg(feature = "debug-probes")]
static OUTAGE_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

/// The end of the armed hang on [`now_ms`]'s clock, or 0 for none.
#[cfg(feature = "debug-probes")]
static HANG_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

/// When the server is there again on [`now_ms`]'s clock, or 0 when it never went.
#[cfg(feature = "debug-probes")]
static SERVER_GONE_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

/// How long one request or read waits in a hang before it fails: the streams' own stall limit.
#[cfg(feature = "debug-probes")]
pub const HANG_READ_LIMIT: Duration = crate::progressive_stream::READ_STALL;

/// Waits out an armed hang, at most `limit`; true when the limit passed first.
#[cfg(feature = "debug-probes")]
fn hang(limit: Duration) -> bool {
    let started = Instant::now();
    loop {
        let until = HANG_UNTIL_MS.load(Ordering::Relaxed);
        if until == 0 || now_ms() >= until {
            return false;
        }
        if started.elapsed() >= limit {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Range stream (original_http): waits taken inside an outage window (retry_window.rs).
pub static RANGE_RETRIES: AtomicU64 = AtomicU64::new(0);
/// Range stream: fresh windows opened after sustained progress.
pub static RANGE_RENEWALS: AtomicU64 = AtomicU64::new(0);
/// Range stream: outage windows spent (the read then fails).
pub static RANGE_GIVEN_UP: AtomicU64 = AtomicU64::new(0);
/// HLS: media segments that held no media (segment_media.rs), the server's or the debug tail's.
pub static HLS_EMPTY_SEGMENTS: AtomicU64 = AtomicU64::new(0);
/// HLS: segments the debug empty tail answered.
pub static HLS_EMPTY_SERVED: AtomicU64 = AtomicU64::new(0);
/// HLS: mounts whose segments to the playlist's end held no media (started past the media's end).
pub static HLS_NO_MEDIA: AtomicU64 = AtomicU64::new(0);
/// HLS: waits taken through an outage (outage_budget.rs).
pub static HLS_RETRIES: AtomicU64 = AtomicU64::new(0);
/// HLS: bodies cut mid-way and requested again.
pub static HLS_RESUMES: AtomicU64 = AtomicU64::new(0);
/// HLS: outage budgets spent (the stream then ends as a fault once its buffer runs out).
pub static HLS_GIVEN_UP: AtomicU64 = AtomicU64::new(0);

/// The debug empty tail armed for the next HLS mount.
#[cfg(feature = "debug-probes")]
static EMPTY_TAIL: AtomicU32 = AtomicU32::new(0);

/// The armed debug empty tail, for the HLS mount opening now (then disarmed).
#[cfg(feature = "debug-probes")]
pub fn take_empty_tail() -> usize {
    EMPTY_TAIL.swap(0, Ordering::Relaxed) as usize
}

/// Production builds: no debug server, so nothing is ever armed.
#[cfg(not(feature = "debug-probes"))]
pub const fn take_empty_tail() -> usize {
    0
}

/// True when a debug fault fails this request or read: an armed outage at once, an armed hang after its wait.
/// Always false in normal playback.
#[cfg(feature = "debug-probes")]
pub fn outage() -> bool {
    if hang(HANG_READ_LIMIT) {
        return true;
    }
    let until = OUTAGE_UNTIL_MS.load(Ordering::Relaxed);
    until != 0 && now_ms() < until
}

/// True while a debug fault keeps every request from its server.
#[cfg(feature = "debug-probes")]
pub fn server_is_gone() -> bool {
    now_ms() < SERVER_GONE_UNTIL_MS.load(Ordering::Relaxed)
}

/// Production builds: no debug server, so nothing keeps a request from its server.
#[cfg(not(feature = "debug-probes"))]
pub const fn server_is_gone() -> bool {
    false
}

/// True while an outage or a hang is armed; nothing waits here. For the films that the engine reads.
#[cfg(feature = "debug-probes")]
pub fn armed() -> bool {
    let now = now_ms();
    [&OUTAGE_UNTIL_MS, &HANG_UNTIL_MS]
        .iter()
        .any(|until| now < until.load(Ordering::Relaxed))
}

/// Production builds: no debug server, so the outage hook is always off.
#[cfg(not(feature = "debug-probes"))]
pub const fn outage() -> bool {
    false
}

pub fn count(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

#[cfg(feature = "debug-probes")]
#[derive(Default)]
pub struct SetArgs {
    /// Seconds of outage from now; 0 ends an armed one.
    pub outage_seconds: Option<u64>,
    /// Seconds of hang from now; 0 ends an armed one.
    pub hang_seconds: Option<u64>,
    /// Seconds from now without the server, for films too; 0 brings it back.
    pub server_seconds: Option<u64>,
    /// Empty segments for the next HLS mount's playlist end; 0 disarms.
    pub empty_tail: Option<u32>,
}

#[cfg(feature = "debug-probes")]
#[derive(Debug, PartialEq, Eq)]
pub struct State {
    pub outage_remaining_ms: u64,
    pub hang_remaining_ms: u64,
    pub server_remaining_ms: u64,
    pub empty_tail_armed: u32,
    pub range_retries: u64,
    pub range_renewals: u64,
    pub range_given_up: u64,
    pub hls_empty_segments: u64,
    pub hls_empty_served: u64,
    pub hls_no_media: u64,
    pub hls_retries: u64,
    pub hls_resumes: u64,
    pub hls_given_up: u64,
}

#[cfg(feature = "debug-probes")]
impl State {
    /// A line for each: its name and its number.
    pub fn lines(&self) -> String {
        let numbers = [
            ("outage-remaining-ms", self.outage_remaining_ms),
            ("hang-remaining-ms", self.hang_remaining_ms),
            ("server-remaining-ms", self.server_remaining_ms),
            ("empty-tail-armed", self.empty_tail_armed.into()),
            ("range-retries", self.range_retries),
            ("range-renewals", self.range_renewals),
            ("range-given-up", self.range_given_up),
            ("hls-empty-segments", self.hls_empty_segments),
            ("hls-empty-served", self.hls_empty_served),
            ("hls-no-media", self.hls_no_media),
            ("hls-retries", self.hls_retries),
            ("hls-resumes", self.hls_resumes),
            ("hls-given-up", self.hls_given_up),
        ];
        numbers
            .map(|(name, number)| format!("{name}: {number}\n"))
            .concat()
    }
}

#[cfg(feature = "debug-probes")]
pub fn set(args: SetArgs) -> State {
    let until = |seconds: u64| match seconds {
        0 => 0,
        _ => now_ms()
            .saturating_add(seconds.saturating_mul(1_000))
            .max(1),
    };
    if let Some(seconds) = args.outage_seconds {
        OUTAGE_UNTIL_MS.store(until(seconds), Ordering::Relaxed);
    }
    if let Some(seconds) = args.hang_seconds {
        HANG_UNTIL_MS.store(until(seconds), Ordering::Relaxed);
    }
    if let Some(seconds) = args.server_seconds {
        SERVER_GONE_UNTIL_MS.store(until(seconds), Ordering::Relaxed);
        OUTAGE_UNTIL_MS.store(until(seconds), Ordering::Relaxed);
    }
    crate::film_reader::follow_debug_line();
    if let Some(segments) = args.empty_tail {
        EMPTY_TAIL.store(segments, Ordering::Relaxed);
    }
    state()
}

#[cfg(feature = "debug-probes")]
pub fn state() -> State {
    let remaining = |until: &AtomicU64| until.load(Ordering::Relaxed).saturating_sub(now_ms());
    let get = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
    State {
        outage_remaining_ms: remaining(&OUTAGE_UNTIL_MS),
        hang_remaining_ms: remaining(&HANG_UNTIL_MS),
        server_remaining_ms: remaining(&SERVER_GONE_UNTIL_MS),
        empty_tail_armed: EMPTY_TAIL.load(Ordering::Relaxed),
        range_retries: get(&RANGE_RETRIES),
        range_renewals: get(&RANGE_RENEWALS),
        range_given_up: get(&RANGE_GIVEN_UP),
        hls_empty_segments: get(&HLS_EMPTY_SEGMENTS),
        hls_empty_served: get(&HLS_EMPTY_SERVED),
        hls_no_media: get(&HLS_NO_MEDIA),
        hls_retries: get(&HLS_RETRIES),
        hls_resumes: get(&HLS_RESUMES),
        hls_given_up: get(&HLS_GIVEN_UP),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #[cfg(feature = "debug-probes")]
    use super::*;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    /// Tests that arm a fault, or that make media requests while one could be armed, take this lock: the
    /// fault is process-wide.
    pub(crate) fn exclusive() -> MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(feature = "debug-probes")]
    #[test]
    fn an_outage_is_armed_for_its_seconds_and_can_be_ended() {
        let _faults = exclusive();
        assert!(!outage());
        let state = set(SetArgs {
            outage_seconds: Some(30),
            ..Default::default()
        });
        assert!(outage());
        assert!((29_000..=30_000).contains(&state.outage_remaining_ms));
        // No key leaves the armed outage alone.
        assert_ne!(set(SetArgs::default()).outage_remaining_ms, 0);
        assert_eq!(
            set(SetArgs {
                outage_seconds: Some(0),
                ..Default::default()
            })
            .outage_remaining_ms,
            0
        );
        assert!(!outage());
    }

    #[cfg(feature = "debug-probes")]
    #[test]
    fn a_hang_holds_a_read_until_it_ends_or_the_limit_fails_it() {
        let _faults = exclusive();
        let arm = |seconds| {
            set(SetArgs {
                hang_seconds: Some(seconds),
                ..Default::default()
            })
        };
        assert!((29_000..=30_000).contains(&arm(30).hang_remaining_ms));
        let started = Instant::now();
        assert!(hang(Duration::from_millis(100)));
        assert!(started.elapsed() >= Duration::from_millis(100));
        // Ending the hang lets a waiting read go on instead of failing it.
        let waiting = std::thread::spawn(outage);
        std::thread::sleep(Duration::from_millis(60));
        assert!(!waiting.is_finished());
        assert_eq!(arm(0).hang_remaining_ms, 0);
        assert!(!waiting.join().unwrap());
    }

    #[cfg(feature = "debug-probes")]
    #[test]
    fn the_armed_faults_and_the_counters_have_a_line_each() {
        let state = State {
            outage_remaining_ms: 1,
            hang_remaining_ms: 2,
            server_remaining_ms: 3,
            empty_tail_armed: 4,
            range_retries: 5,
            range_renewals: 6,
            range_given_up: 7,
            hls_empty_segments: 8,
            hls_empty_served: 9,
            hls_no_media: 10,
            hls_retries: 11,
            hls_resumes: 12,
            hls_given_up: 13,
        };
        assert_eq!(
            state.lines(),
            "outage-remaining-ms: 1\nhang-remaining-ms: 2\nserver-remaining-ms: 3\nempty-tail-armed: 4\nrange-retries: 5\n\
             range-renewals: 6\nrange-given-up: 7\nhls-empty-segments: 8\nhls-empty-served: 9\nhls-no-media: 10\n\
             hls-retries: 11\nhls-resumes: 12\nhls-given-up: 13\n"
        );
    }
}
