//! The film itself (ABI 113): one for each mount, by its number, for the player's page in C#. Every call comes from the UI
//! thread and returns at once: the film has a thread of its own. What becomes of it comes as notices, on the UI thread and
//! in the order in which it happened, until `bale_film_close`; a film that is gone answers `E_HANDLE`.
//!
//! The host's order: `create`, `read` as soon as there is a plan, `ask` once it knows the rest, and `open` after the notice
//! that the reader is there, because where the film's clock begins depends on that. `close` whatever came of it.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use bale_core::abi_meters::smoothness_of;
use bale_core::catalog::Page;
use bale_core::film_media::{Begin, Login, Media, OlderReader, ReaderFigures};
use bale_core::film_opening::Question;
use bale_core::player_session::viewer::Viewer;
use bale_core::progressive_stream::ProgressiveStats;
use bale_core::range_stream::RangeStats;
use bale_core::smoothness::SmoothnessMeter;
use ui::log;
use windows_core::{IInspectable, Interface};

use super::app_abi::give;
use super::{E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, S_FALSE, text};
use crate::film::notice::{News, Notice};
use crate::film::{self, Closed, Film, Listener, Moment, OpenRequest, Pointer, Reads, Screen};

#[cfg(feature = "debug-probes")]
#[path = "film_debug_abi.rs"]
mod debug;

/// The host's functions. They take a film's number and stay callable until the process ends.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostCalls {
    log: Option<extern "C" fn(*const u8, usize)>,
    notice: Option<extern "C" fn(*const Notice)>,
    closed: Option<extern "C" fn(u64, i32, i32)>,
}

struct Host {
    log: extern "C" fn(*const u8, usize),
    notice: extern "C" fn(*const Notice),
    closed: extern "C" fn(u64, i32, i32),
}

impl Host {
    fn of(calls: HostCalls) -> Option<Self> {
        Some(Self {
            log: calls.log?,
            notice: calls.notice?,
            closed: calls.closed?,
        })
    }
}

impl Listener for Host {
    fn log(&self, lines: &str) {
        (self.log)(lines.as_ptr(), lines.len());
    }

    fn hear(&self, film: u64, news: News) {
        news.give(film, self.notice);
    }

    fn closed(&self, film: u64, closed: Closed, held_device: bool) {
        (self.closed)(film, closed as i32, held_device.into());
    }
}

/// Where a film's reader begins, and which one it is.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Reading {
    /// In player seconds, both.
    place: f64,
    look_ahead: f64,
    /// Null, or the functions of a library that hands over packets, and how far before the place it may begin.
    packets: *mut c_void,
    tolerance: f64,
    /// How many blocks Bale's older reader fetches ahead, or -1 for the one that ships.
    older: i32,
    reserved: i32,
}

// C# declares them again (Native/Film.cs in Bale.Core).
const _: () = assert!(
    size_of::<Reading>() == 40
        && size_of::<HostCalls>() == 24
        && size_of::<Moment>() == 72
        && size_of::<RangeStats>() == 136
        && size_of::<ProgressiveStats>() == 72
);

/// What `bale_film_reading` answers: whose numbers it wrote, that a file's latest read failed, and that its server gives any
/// part of it.
const READS_FILE: i32 = 1;
const READS_FORWARD: i32 = 2;
const HAS_FAILED: i32 = 4;
const GIVES_PARTS: i32 = 8;

fn guarded(work: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        log::write("a call to the film panicked");
        E_UNEXPECTED
    })
}

fn with(number: u64, work: impl FnOnce(&Film) -> i32) -> i32 {
    guarded(|| film::film(number).as_ref().map_or(E_HANDLE, work))
}

fn begins(film: &Film, media: Media, login: Arc<dyn Login>, reading: &Reading) -> i32 {
    let packets = Pointer(reading.packets);
    film.read(Reads {
        begin: Begin {
            media,
            login,
            place: reading.place,
            look_ahead: reading.look_ahead,
            older: OlderReader::from(u32::try_from(reading.older).ok()),
        },
        packets: (!packets.0.is_null()).then_some((packets, reading.tolerance)),
    });
    OK
}

/// A film that has nothing yet. `film` gets its number, which is never 0 and never comes twice.
///
/// # Safety
/// `calls` is readable, and what is in it stays callable until the process ends. `film` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_film_create(calls: *const HostCalls, film: *mut u64) -> i32 {
    // SAFETY: the caller's promise.
    let (calls, film) = unsafe { (calls.as_ref(), film.as_mut()) };
    let (Some(host), Some(film)) = (calls.copied().and_then(Host::of), film) else {
        return E_POINTER;
    };
    guarded(|| match film::create(Arc::new(host)) {
        Some(number) => {
            *film = number;
            OK
        }
        None => E_UNEXPECTED,
    })
}

/// Opens the reader of what the play with the number `attempt` plays. `E_INVALIDARG`: its plan has nothing to play.
///
/// # Safety
/// `viewer` is an open player's session, and `reading` is readable. The functions in it stay callable until the process ends.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_film_read(
    film: u64,
    viewer: *const Viewer,
    attempt: u64,
    reading: *const Reading,
) -> i32 {
    // SAFETY: the caller's promise.
    let (Some(viewer), Some(reading)) = (unsafe { (viewer.as_ref(), reading.as_ref()) }) else {
        return E_POINTER;
    };
    with(film, |film| {
        let connection = viewer.connection();
        let playing = viewer.playing(attempt);
        let media = playing.and_then(|(plan, _)| Media::of(&plan, connection.address()));
        media.map_or(E_INVALIDARG, |media| {
            begins(film, media, connection, reading)
        })
    })
}

/// What the film will be opened with, as JSON (`film_opening::Opening`), to be freed with `bale_ui_free`. `json` is a
/// `film_opening::Question`.
///
/// # Safety
/// `title` is an open title of bale-core's, `json` points to `length` bytes, and the outputs are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_film_ask(
    film: u64,
    title: *const Page,
    json: *const u8,
    length: usize,
    answer: *mut *mut u8,
    answer_length: *mut usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (title, json) = unsafe { (title.as_ref(), text(json, length)) };
    let Some(film) = film::film(film) else {
        return E_HANDLE;
    };
    let (Some(Page::Title(title)), Some(json)) = (title, json) else {
        return E_INVALIDARG;
    };
    let ask = || {
        let question = serde_json::from_str::<Question>(json);
        film.ask(question.ok()?, title, |opening| {
            serde_json::to_string(opening).ok()
        })
    };
    // SAFETY: the caller's promise.
    unsafe { give(answer, answer_length, ask) }
}

/// Opens everything but the reader, up to the first picture. It shows in `place`. `json` is an `OpenRequest`.
///
/// # Safety
/// `place` is a live ContainerVisual, `meter` a live handle from `bale_core_smoothness_create`, and `json` points to
/// `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_film_open(
    film: u64,
    place: *mut c_void,
    width: u32,
    height: u32,
    meter: *const Mutex<SmoothnessMeter>,
    json: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (place, meter, json) = unsafe {
        (
            IInspectable::from_raw_borrowed(&place).and_then(|place| place.cast().ok()),
            smoothness_of(meter),
            text(json, length),
        )
    };
    let (Some(place), Some(meter)) = (place, meter) else {
        return E_POINTER;
    };
    let Some(Ok(request)) = json.map(serde_json::from_str::<OpenRequest>) else {
        return E_INVALIDARG;
    };
    let size = (width, height);
    with(film, |film| {
        if film.open(request, meter, Screen { place, size }) {
            OK
        } else {
            E_INVALIDARG
        }
    })
}

/// The film's place has another size, in pixels.
#[unsafe(no_mangle)]
pub extern "C" fn bale_film_resize(film: u64, width: u32, height: u32) -> i32 {
    with(film, |film| {
        film.resize(width, height);
        OK
    })
}

/// Plays, or pauses for 0. The film counts as doing so at once; `S_FALSE` if it did before.
#[unsafe(no_mangle)]
pub extern "C" fn bale_film_play(film: u64, plays: i32) -> i32 {
    with(
        film,
        |film| if film.play(plays != 0) { OK } else { S_FALSE },
    )
}

/// To a place in player seconds. Notice 10 or 11 follows.
#[unsafe(no_mangle)]
pub extern "C" fn bale_film_seek(film: u64, seconds: f64) -> i32 {
    with(film, |film| {
        film.seek(seconds);
        OK
    })
}

/// Plays the file's audio track with this place in the catalog. Notice 14, 15 or 16 follows.
#[unsafe(no_mangle)]
pub extern "C" fn bale_film_choose_audio(film: u64, track: i64) -> i32 {
    with(film, |film| {
        film.choose_audio(track);
        OK
    })
}

/// Ends an opening that takes too long. The film still has to be closed.
#[unsafe(no_mangle)]
pub extern "C" fn bale_film_interrupt(film: u64) -> i32 {
    with(film, |film| {
        film.interrupt();
        OK
    })
}

/// Ends the film, whatever it is doing. No notice follows; `HostCalls::closed` says how far the close is. `S_FALSE`: the
/// next mount of the same play has to go without the library that hands over packets.
#[unsafe(no_mangle)]
pub extern "C" fn bale_film_close(film: u64) -> i32 {
    guarded(|| match film::close(film) {
        Some(true) => S_FALSE,
        Some(false) => OK,
        None => E_HANDLE,
    })
}

/// Where the film is.
///
/// # Safety
/// `moment` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_film_now(film: u64, moment: *mut Moment) -> i32 {
    // SAFETY: the caller's promise.
    let Some(moment) = (unsafe { moment.as_mut() }) else {
        return E_POINTER;
    };
    with(film, |film| {
        *moment = film.moment();
        OK
    })
}

/// What the film's reader has counted. Answers which of the two it wrote, or 0 while there is no reader.
///
/// # Safety
/// `file` and `forward` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_film_reading(
    film: u64,
    file: *mut RangeStats,
    forward: *mut ProgressiveStats,
) -> i32 {
    // SAFETY: the caller's promise.
    let (Some(file), Some(forward)) = (unsafe { (file.as_mut(), forward.as_mut()) }) else {
        return E_POINTER;
    };
    with(film, |film| {
        let Some(reader) = film.reader() else {
            return 0;
        };
        match reader.figures() {
            ReaderFigures::File(stats) => {
                *file = stats;
                let flag = |is_set, flag| if is_set { flag } else { 0 };
                let gives_parts = reader.file().is_some_and(|file| file.supports_ranges());
                READS_FILE
                    | flag(reader.last_read_failed(), HAS_FAILED)
                    | flag(gives_parts, GIVES_PARTS)
            }
            ReaderFigures::Forward(stats) => {
                *forward = stats;
                READS_FORWARD
            }
        }
    })
}

/// The streams that play and who decodes them, as JSON (`Figures`), to be freed with `bale_ui_free`. They may be as old as
/// the last call: this one has them read again.
///
/// # Safety
/// The outputs are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_film_figures(
    film: u64,
    json: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    let figures = || serde_json::to_string(&film::film(film)?.figures()).ok();
    // SAFETY: the caller's promise.
    unsafe { give(json, length, figures) }
}
