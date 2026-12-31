//! A film's packets from HuitzilAV instead of FFmpeg's demuxer, for FFmpegInteropX (its option `bale_packet_source`): MKV
//! and MP4 with H.264, HEVC or AV1. It refuses everything else, and FFmpeg then opens the same film.

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

use huitzil_core::{ByteSource, IoError, TransportHint};
use huitzil_packet_source::types::{
    Api, CANCELLED, Config, DATA, INTERNAL, Info, OK, State, Track, UNSUPPORTED,
};
use huitzil_packet_source::{FileConfig, FileFormat, ListMonitor, file_source, list_source};
use huitzil_transport_http::{Interrupter, ReaderView, SharedReader};

use super::engine::ReadCounts;

/// `Track::kind`.
const PICTURE: u32 = 1;
const SOUND: u32 = 2;
const SUBTITLE: u32 = 3;
/// In `Track::flags`: its packets don't come.
const NOT_READ: u32 = 1;
/// `Track::codec` of the pictures that FFmpegInteropX takes as packets: H.264, HEVC and AV1. The engine reads more.
const PICTURES: std::ops::RangeInclusive<u32> = 1..=3;

/// A time in `Info` that the engine doesn't know (huitzil_packet_source.h).
const UNKNOWN: i64 = i64::MIN;

/// Bale's reference to a film's packet source. FFmpegInteropX takes one of its own.
pub struct Packets {
    source: *mut c_void,
    /// The number in the file of the subtitle that was asked for.
    subtitle: Option<u32>,
    /// What ended the reading before somebody cancelled it.
    ended: AtomicI32,
}

// SAFETY: every function of the source's table may be called from any thread (huitzil_packet_source.h, "Threads").
unsafe impl Send for Packets {}
// SAFETY: as above.
unsafe impl Sync for Packets {}

/// What the engine put right in a film so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Repairs {
    /// Packets that it cut or wrote anew.
    pub packets: u64,
    /// Display times that the file doesn't have.
    pub times: u64,
}

/// What FFmpegInteropX needs to take the packets, and where the film was opened.
#[derive(Clone, Copy, Debug)]
pub struct Addresses {
    pub api: *const c_void,
    pub source: *mut c_void,
    /// The keyframe it starts at, in seconds from the film's start. NaN: not known yet, as the film's index hasn't arrived.
    pub landed_seconds: f64,
}

/// What a film's first bytes say it is.
fn format(reader: &Arc<SharedReader>) -> Option<FileFormat> {
    let mut head = [0; 12];
    let mut there = 0;
    let mut view = reader.view(0);
    while there < head.len() {
        match view.read(&mut head[there..]) {
            Ok(0) | Err(_) => return None,
            Ok(count) => there += count,
        }
    }
    match head {
        [0x1A, 0x45, 0xDF, 0xA3, ..] => Some(FileFormat::Mkv),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => Some(FileFormat::Mp4),
        _ => None,
    }
}

/// The engine's functions for every source of packets.
pub fn api() -> &'static Api {
    // SAFETY: the engine's table lives as long as the program.
    unsafe { &*huitzil_packet_source::api() }
}

impl Packets {
    /// A source for the film that opens near `start`, without a request. `subtitle_track` is the number in the file of the
    /// subtitle that the player shows from there: PGS, DVD or DVB. Text comes from the server.
    pub fn new(
        reader: &Arc<SharedReader>,
        counts: &Arc<ReadCounts>,
        start: Duration,
        subtitle_track: Option<u32>,
    ) -> Result<Arc<Self>, i32> {
        let format = format(reader).ok_or(UNSUPPORTED)?;
        let interrupter = Interrupter::new();
        let view = Counted {
            view: reader.view(0).with_interrupter(interrupter.clone()),
            counts: Arc::clone(counts),
        };
        let interrupt = move |on: bool| {
            if on {
                interrupter.interrupt();
            } else {
                interrupter.rearm();
            }
        };
        let config = FileConfig {
            format,
            start_us: start.as_micros().try_into().unwrap_or(i64::MAX),
            subtitle_track,
        };
        Self::of(view, interrupt, config)
    }

    /// Of any film. `interrupt(true)` has to end the reads of `source`, those that wait too, until `interrupt(false)`.
    pub fn of(
        source: impl ByteSource + Send + 'static,
        interrupt: impl Fn(bool) + Send + Sync + 'static,
        config: FileConfig,
    ) -> Result<Arc<Self>, i32> {
        let source = file_source(source, interrupt, config)?;
        Ok(Self::holding(source, config.subtitle_track))
    }

    /// Of a playlist, which the engine loads by itself from here on, with the address, headers and login of `requests`.
    /// `is_allowed` is asked for every address before a request.
    pub fn of_playlist(
        requests: Arc<SharedReader>,
        config: Config,
        is_allowed: impl Fn(&str) -> bool + Send + Sync + 'static,
    ) -> Result<(Arc<Self>, ListMonitor), i32> {
        let (source, monitor) = list_source(requests, config, is_allowed)?;
        Ok((Self::holding(source, None), monitor))
    }

    fn holding(source: *mut c_void, subtitle: Option<u32>) -> Arc<Self> {
        Arc::new(Self {
            source,
            subtitle,
            ended: AtomicI32::new(OK),
        })
    }

    /// Waits until the film's tracks and its first keyframe are there.
    pub fn wait(&self) -> Result<Info, i32> {
        let mut info = Info::new();
        // SAFETY: this reference is live, and `info` is writable and states its size.
        match unsafe { (api().wait_open)(self.source, &mut info) } {
            OK => Ok(info),
            failed => Err(failed),
        }
    }

    /// Reads the film's tracks and up to its first keyframe. Waits for the network. The engine opens a film without the
    /// sound and the subtitle that it can't read. It is refused here when the subtitle is missing, or when another number
    /// of sounds than `sound_tracks` can be read: the viewer's may be the missing one. None: every sound has to be one that
    /// it can read.
    pub fn open(&self, sound_tracks: Option<u32>) -> Result<Addresses, i32> {
        let info = self.wait()?;
        let tracks = self.tracks(info.track_count)?;
        let read = |kind| {
            let tracks = tracks.iter();
            tracks.filter(move |track| track.kind == kind && track.flags & NOT_READ == 0)
        };
        let has_picture = read(PICTURE).all(|track| PICTURES.contains(&track.codec));
        let sounds = match sound_tracks {
            Some(expected) => expected as usize,
            None => tracks.iter().filter(|track| track.kind == SOUND).count(),
        };
        let has_sound = read(SOUND).count() == sounds;
        let has_subtitle = self.subtitle.is_none_or(|number| {
            let track = tracks.get(number as usize);
            track.is_some_and(|t| t.kind == SUBTITLE && t.codec != 0 && t.flags & NOT_READ == 0)
        });
        if !has_picture || !has_sound || !has_subtitle {
            return Err(UNSUPPORTED);
        }
        Ok(Addresses {
            api: std::ptr::from_ref(api()).cast(),
            source: self.source,
            landed_seconds: match info.list_position_us {
                UNKNOWN => f64::NAN,
                known => known as f64 / 1e6,
            },
        })
    }

    /// The first `count` tracks, in the file's order.
    fn tracks(&self, count: u32) -> Result<Vec<Track>, i32> {
        let describe = |index| {
            let mut track = Track::new();
            // SAFETY: this reference is live, and `track` is writable and states its size.
            match unsafe { (api().track)(self.source, index, &mut track) } {
                OK => Ok(track),
                failed => Err(failed),
            }
        };
        (0..count).map(describe).collect()
    }

    /// The source in the engine's table of functions. It lives as long as this reference.
    pub fn pointer(&self) -> *mut c_void {
        self.source
    }

    /// Ends every wait on the source, for good.
    pub fn cancel(&self) {
        self.status();
        // SAFETY: this reference is live.
        unsafe { (api().cancel)(self.source) }
    }

    /// What ended the reading, as huitzil_packet_source.h numbers it; 0 while there is nothing.
    pub fn status(&self) -> i32 {
        match self.state().status {
            OK => OK,
            CANCELLED => match self.ended.load(Ordering::Relaxed) {
                OK => CANCELLED,
                ended => ended,
            },
            ended => {
                self.ended.store(ended, Ordering::Relaxed);
                ended
            }
        }
    }

    pub fn repairs(&self) -> Repairs {
        let state = self.state();
        Repairs {
            packets: state.packets_sanitized,
            times: state.pts_repaired,
        }
    }

    pub fn state(&self) -> State {
        let mut state = State::new();
        // SAFETY: this reference is live, and `state` is writable and states its size.
        unsafe { (api().state)(self.source, &mut state) };
        state
    }
}

impl Drop for Packets {
    fn drop(&mut self) {
        // SAFETY: the reference that `file_source` or `list_source` gave, given back once.
        unsafe { (api().release)(self.source) }
    }
}

/// True when what ended the reading lies in the film or its reader, and not in the connection or the viewer.
pub fn is_fault_of_the_film(status: i32) -> bool {
    matches!(status, DATA | UNSUPPORTED | INTERNAL)
}

/// The film for the packet source. Its reads count like those of FFmpeg's demuxer.
struct Counted {
    view: ReaderView,
    counts: Arc<ReadCounts>,
}

impl ByteSource for Counted {
    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, IoError> {
        self.counts.asked(buffer.len());
        let count = self.view.read_at(offset, buffer)?;
        self.counts.got(count);
        Ok(count)
    }

    fn size(&self) -> Option<u64> {
        self.view.size()
    }

    fn seekable(&self) -> bool {
        self.view.seekable()
    }

    fn aborted(&self) -> bool {
        self.view.aborted()
    }

    fn resident(&self, offset: u64, len: u64) -> bool {
        self.view.resident(offset, len)
    }

    fn hint(&mut self, hint: TransportHint) {
        self.view.hint(hint);
    }
}

#[cfg(test)]
mod tests;
