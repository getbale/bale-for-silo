//! Who reads a film's bytes, and what it says about them.

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use super::header_keeper::AsksAgain;
use super::{HeaderKeeper, Login, Media, remux_packets};
use huitzil_packet_source::types::{Info, NETWORK};

use crate::api::Stop;
use crate::auth_client::Refresher;
use crate::film_opening::StreamKind;
use crate::film_order::{Cancel, Failure};
use crate::film_reader::{self, Film, FilmReader, PacketRepairs, Packets};
use crate::hls::split_url;
use crate::packet_source::{self, PacketSource};
use crate::progressive_stream::{ProgressiveStats, ProgressiveStream};
use crate::range_stream::{RangeStats, StreamError};
use crate::sign_in::{Headers, token};

/// How many blocks Bale's older reader fetches ahead, when the debug server gives it a film.
pub type OlderReader = Option<u32>;

/// What is read, for whom, and from where.
#[derive(Clone)]
pub struct Begin {
    pub media: Media,
    pub login: Arc<dyn Login>,
    /// In player seconds.
    pub place: f64,
    /// As far as the film may open past its place: a file's reader looks that far ahead while it opens.
    pub look_ahead: f64,
    pub older: OlderReader,
}

/// One open film. Dropped, it is closed.
pub struct MediaReader {
    reads: Reads,
    /// None for one response that lasts to the film's end: a login that ends later can't touch it.
    keeper: Mutex<Option<HeaderKeeper>>,
}

#[derive(Clone)]
enum Reads {
    File(Arc<FilmReader>),
    Forward {
        stream: Arc<ProgressiveStream>,
        starts_at: f64,
    },
    Packets {
        source: Arc<PacketSource>,
        landed: Landed,
    },
    /// One response that lasts to the film's end, whose packets HuitzilAV hands on.
    RemuxPackets {
        stream: Arc<ProgressiveStream>,
        packets: Arc<Packets>,
    },
}

/// What a reader counted.
#[derive(Clone, Copy)]
pub enum ReaderFigures {
    File(RangeStats),
    Forward(ProgressiveStats),
}

/// Where a library with packets begins to read, in player seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Landed {
    pub starts_at: f64,
    pub landed: f64,
    /// It found nothing after the place, and has no packets to give.
    pub is_empty: bool,
    /// The milliseconds until the playlists, the setup segment, the first byte of a media segment and the first packet were
    /// there. `u32::MAX`: there is no such step.
    pub steps_ms: [u32; 4],
}

impl MediaReader {
    /// Asks the server on this thread, once more with a renewed login if it refused the first.
    pub fn open(begin: &Begin, stop: &Stop) -> Result<Self, Failure> {
        match begin.media.kind {
            StreamKind::File => begin.file(stop),
            StreamKind::Progressive => begin.progressive(stop),
            StreamKind::Hls => begin.hls(stop),
        }
    }

    /// What the server repackages, read by HuitzilAV, which hands on finished packets. A cancel ends its waits. A playlist
    /// starts at the first keyframe of the segment that has its place, as with the other reader.
    pub fn open_packets(begin: &Begin, stop: &Stop, cancel: &Cancel) -> Result<Self, Failure> {
        match begin.media.kind {
            StreamKind::File => Err(Failure::refused(PACKETS_FAILED)),
            StreamKind::Progressive => begin.remux_packets(stop, cancel),
            StreamKind::Hls => begin.playlist_packets(stop, cancel),
        }
    }

    /// Where the film's clock begins, in player seconds: an HLS film starts at a whole segment.
    pub fn starts_at(&self) -> f64 {
        match &self.reads {
            Reads::File(_) => 0.0,
            Reads::Forward { starts_at, .. } => *starts_at,
            Reads::Packets { landed, .. } => landed.starts_at,
            Reads::RemuxPackets { .. } => 0.0,
        }
    }

    pub fn file(&self) -> Option<&Arc<FilmReader>> {
        match &self.reads {
            Reads::File(file) => Some(file),
            _ => None,
        }
    }

    pub fn forward(&self) -> Option<&Arc<ProgressiveStream>> {
        match &self.reads {
            Reads::Forward { stream, .. } => Some(stream),
            _ => None,
        }
    }

    /// Where HuitzilAV's functions and its source of what the server repackages are, for FFmpegInteropX. None: nobody hands
    /// over packets.
    pub fn packets(&self) -> Option<(*const c_void, *mut c_void)> {
        let source = match &self.reads {
            Reads::Packets { source, landed } if !landed.is_empty => source.pointer(),
            Reads::RemuxPackets { packets, .. } => packets.pointer(),
            _ => return None,
        };
        Some((ptr::from_ref(packet_source::api()).cast(), source))
    }

    pub fn landed(&self) -> Option<Landed> {
        match &self.reads {
            Reads::Packets { landed, .. } => Some(*landed),
            Reads::RemuxPackets { .. } => Some(Landed {
                steps_ms: [u32::MAX; 4],
                ..Landed::default()
            }),
            _ => None,
        }
    }

    /// `cancel` fails every read while the film opens, those that wait too, so that whoever reads gives up. Later nothing waits for its bytes but the engine, which
    /// closes first. `opens` says whether it still does.
    pub fn stop_with(&self, cancel: &Cancel, opens: Arc<AtomicBool>) {
        let reads = self.reads.clone();
        cancel.when_cancelled(move || {
            if opens.load(Ordering::Acquire) {
                reads.stop();
            }
        });
    }

    /// The film ended without picture or sound after its place.
    pub fn has_no_media(&self) -> bool {
        match self.figures() {
            ReaderFigures::File(_) => false,
            ReaderFigures::Forward(stats) => stats.no_media != 0,
        }
    }

    /// Of a file: its latest read failed, so an end that follows isn't the film's.
    pub fn last_read_failed(&self) -> bool {
        self.file().is_some_and(|file| file.last_read_failed())
    }

    pub fn figures(&self) -> ReaderFigures {
        match &self.reads {
            Reads::File(file) => ReaderFigures::File(file.stats()),
            Reads::Forward { stream, .. } | Reads::RemuxPackets { stream, .. } => {
                ReaderFigures::Forward(stream.stats())
            }
            Reads::Packets { source, landed } => {
                ReaderFigures::Forward(packets_figures(source, *landed))
            }
        }
    }

    /// The library's state in a line for the statistics.
    pub fn packets_state(&self) -> Option<String> {
        if let Some(status) = self.file_status() {
            return Some(format!("status {status}"));
        }
        let Reads::Packets { source, .. } = &self.reads else {
            return None;
        };
        let stats = source.stats();
        Some(format!(
            "phase {} status {} net {} queued {} ms",
            stats.phase,
            stats.status,
            stats.net_error,
            stats.queued_us / 1000
        ))
    }

    /// What ended the packets of a file or a remux; 0 while there is nothing.
    fn file_status(&self) -> Option<i32> {
        match &self.reads {
            Reads::File(file) => file.packet_status(),
            Reads::RemuxPackets { packets, .. } => Some(packets.status()),
            _ => None,
        }
    }

    /// What the library put right in this film, in words for the log. None: nothing.
    pub fn packets_repaired(&self) -> Option<String> {
        let repairs = match &self.reads {
            Reads::File(file) => file.packet_repairs()?,
            Reads::RemuxPackets { packets, .. } => packets.repairs(),
            _ => return None,
        };
        (repairs != PacketRepairs::default()).then(|| {
            let PacketRepairs { packets, times } = repairs;
            format!("{packets} packets, {times} display times")
        })
    }

    /// The library couldn't read what the server gave it: another mount goes without it.
    pub fn packets_failed(&self) -> bool {
        if let Some(status) = self.file_status() {
            return film_reader::is_fault_of_the_film(status);
        }
        let Reads::Packets { source, .. } = &self.reads else {
            return false;
        };
        packet_source::is_content_failure(source.stats().status)
    }

    /// This file comes as packets, and it wasn't the connection that ended them: FFmpeg's demuxer may do better.
    pub fn packets_may_be_the_reason(&self) -> bool {
        let status = self.file().and_then(|file| file.packet_status());
        status.is_some_and(|status| status == 0 || film_reader::is_fault_of_the_film(status))
    }

    /// No request and no read of it follows.
    pub fn close(&self) {
        // First, so that no reader waits for headers that don't come any more.
        self.reads.stop();
        let keeper = self.keeper.lock().unwrap_or_else(PoisonError::into_inner);
        drop({ keeper }.take());
    }

    fn new(reads: Reads, keeper: Option<HeaderKeeper>) -> Self {
        Self {
            reads,
            keeper: Mutex::new(keeper),
        }
    }
}

impl Drop for MediaReader {
    fn drop(&mut self) {
        self.close();
    }
}

impl Reads {
    fn stop(&self) {
        match self {
            Reads::File(file) => file.close(),
            Reads::Forward { stream, .. } => stream.close(),
            Reads::Packets { source, .. } => source.close(),
            Reads::RemuxPackets { stream, packets } => {
                packets.cancel();
                stream.close();
            }
        }
    }
}

fn packets_figures(source: &PacketSource, landed: Landed) -> ProgressiveStats {
    let stats = source.stats().progressive;
    if !landed.is_empty {
        return stats;
    }
    ProgressiveStats {
        faulted: 0,
        completed: 1,
        no_media: 1,
        ..stats
    }
}

pub(super) const PACKETS_FAILED: i32 = 0x8013_1620_u32.cast_signed();

impl Begin {
    fn file(&self, stop: &Stop) -> Result<MediaReader, Failure> {
        let seconds = |seconds: f64| Duration::try_from_secs_f64(seconds).unwrap_or_default();
        let (file, headers) = self.with_login(stop, Failure::of_file, |headers| {
            let film = Film {
                url: self.media.address.clone(),
                headers,
                place: seconds(self.look_ahead),
                duration: self.media.duration.map(seconds).filter(|d| !d.is_zero()),
            };
            match self.older {
                None => FilmReader::open(film),
                Some(blocks) => FilmReader::open_older(film, blocks),
            }
        })?;
        let file = Arc::new(file);
        let keeper = self.keep(file.clone(), headers)?;
        Ok(MediaReader::new(Reads::File(file), Some(keeper)))
    }

    fn progressive(&self, stop: &Stop) -> Result<MediaReader, Failure> {
        let (stream, starts_at) = (self.remux(stop)?, 0.0);
        Ok(MediaReader::new(Reads::Forward { stream, starts_at }, None))
    }

    fn remux(&self, stop: &Stop) -> Result<Arc<ProgressiveStream>, Failure> {
        let (stream, _) = self.with_login(stop, Failure::of_forward, |headers| {
            ProgressiveStream::open(&self.media.address, &headers)
        })?;
        // The next seek closes this response's connection: a spare one waits for the open that follows.
        if let Some(address) = warm_address(&self.media.address) {
            crate::http::warm(address);
        }
        Ok(Arc::new(stream))
    }

    fn remux_packets(&self, stop: &Stop, cancel: &Cancel) -> Result<MediaReader, Failure> {
        let stream = self.remux(stop)?;
        let waits = Arc::downgrade(&stream);
        cancel.when_cancelled(move || {
            if let Some(stream) = waits.upgrade() {
                stream.close();
            }
        });
        let packets = remux_packets::of(&stream).map_err(|_| Failure::refused(PACKETS_FAILED))?;
        let opened = packets.open(None);
        // A reader that isn't handed on closes its response: FFmpeg gets one of its own.
        let reader = MediaReader::new(Reads::RemuxPackets { stream, packets }, None);
        match opened {
            Ok(_) => Ok(reader),
            Err(NETWORK) => Err(Failure::of_forward(StreamError::Network)),
            Err(_) => Err(Failure::refused(PACKETS_FAILED)),
        }
    }

    fn hls(&self, stop: &Stop) -> Result<MediaReader, Failure> {
        let Media {
            address, server, ..
        } = &self.media;
        let ((stream, starts_at), headers) =
            self.with_login(stop, Failure::of_forward, |headers| {
                ProgressiveStream::open_hls(address, server, headers, self.place)
            })?;
        let stream = Arc::new(stream);
        let keeper = self.keep(stream.clone(), headers)?;
        let reads = Reads::Forward { stream, starts_at };
        Ok(MediaReader::new(reads, Some(keeper)))
    }

    fn playlist_packets(&self, stop: &Stop, cancel: &Cancel) -> Result<MediaReader, Failure> {
        let failed = || Failure::refused(PACKETS_FAILED);
        let headers = self.media.headers(&*self.login, stop, None)?;
        let source = PacketSource::create(
            packet_source::api(),
            &self.media.address,
            &self.media.server,
            headers.clone(),
            microseconds(self.place),
            // To find a later keyframe, the engine would read on to the film's place and past it, as fast as the server
            // makes the segment.
            u64::MAX,
        );
        let source = Arc::new(source.map_err(|_| failed())?);
        let waits = Arc::downgrade(&source);
        cancel.when_cancelled(move || {
            if let Some(source) = waits.upgrade() {
                source.close();
            }
        });
        // Its first requests may be refused already.
        let keeper = self.keep(source.clone(), headers)?;
        // The setup segment and the first media segment are asked for at the same time. While the playlist comes on the
        // connection that waits for it, the second one opens.
        if let Some(address) = warm_address(&self.media.address) {
            crate::http::warm_another(address);
        }
        let mut info = Info::new();
        let seconds = |microseconds: i64| microseconds as f64 / 1e6;
        let landed = match source.wait_open(&mut info) {
            packet_source::OK => Landed {
                starts_at: seconds(info.list_position_us),
                landed: seconds(info.landed_us),
                is_empty: false,
                steps_ms: [
                    info.open_playlist_ms,
                    info.open_init_ms,
                    info.open_first_byte_ms,
                    info.open_first_packet_ms,
                ],
            },
            packet_source::EMPTY => Landed {
                is_empty: true,
                ..Landed::default()
            },
            _ => {
                source.close();
                return Err(failed());
            }
        };
        let reads = Reads::Packets { source, landed };
        Ok(MediaReader::new(reads, Some(keeper)))
    }

    fn keep(&self, reader: Arc<dyn AsksAgain>, headers: Headers) -> Result<HeaderKeeper, Failure> {
        HeaderKeeper::start(reader, self.media.clone(), self.login.clone(), headers)
    }

    /// What `open` gives with the viewer's headers, and those headers. A refused login is renewed once here: until the
    /// reader is open, it has nobody to ask.
    fn with_login<T>(
        &self,
        stop: &Stop,
        failed: impl Fn(StreamError) -> Failure,
        open: impl Fn(Headers) -> Result<T, StreamError>,
    ) -> Result<(T, Headers), Failure> {
        let headers = self.media.headers(&*self.login, stop, None)?;
        let refused = match open(headers.clone()) {
            Ok(opened) => return Ok((opened, headers)),
            Err(error) => error,
        };
        let rejected = token(&headers).filter(|_| refused == StreamError::Unauthorized);
        let Some(rejected) = rejected else {
            return Err(failed(refused));
        };
        let headers = self.media.headers(&*self.login, stop, Some(rejected))?;
        let opened = open(headers.clone()).map_err(failed)?;
        Ok((opened, headers))
    }
}

fn microseconds(seconds: f64) -> i64 {
    (seconds * 1e6) as i64
}

/// The server's health route: a small answer that leaves its connection ready for the next request.
fn warm_address(address: &str) -> Option<String> {
    let (scheme, authority, ..) = split_url(address)?;
    Some(format!("{scheme}://{authority}/api/v1/health"))
}

impl AsksAgain for FilmReader {
    fn set_headers(&self, headers: Headers) {
        FilmReader::set_headers(self, headers);
    }

    fn set_refresher(&self, refresher: Refresher) {
        FilmReader::set_refresher(self, refresher);
    }
}

impl AsksAgain for ProgressiveStream {
    fn set_headers(&self, headers: Headers) {
        if let Some(client) = self.client() {
            client.set_headers(headers);
        }
    }

    fn set_refresher(&self, refresher: Refresher) {
        if let Some(client) = self.client() {
            client.set_refresher(refresher);
        }
    }
}

impl AsksAgain for PacketSource {
    fn set_headers(&self, headers: Headers) {
        self.client().set_headers(headers);
    }

    fn set_refresher(&self, refresher: Refresher) {
        self.client().set_refresher(refresher);
    }
}
