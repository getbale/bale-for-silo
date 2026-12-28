//! The media engine in bale_gpu.dll, from its open to its close.

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::AtomicI32;

use bale_core::film_order::Failure;
use bale_core::film_order::watch::{EngineEvent, EngineState};
use bale_core::film_streams::EngineTrack;

use super::gpu::{ENGINE_ABI, EngineFunctions, EngineStream};
use super::picture::{self, Attaching};
use super::shared::Shared;
use crate::gpu_layer::Missing;
use crate::gpu_library::{export, library};

/// An open session. It has to be closed.
pub struct Session {
    functions: EngineFunctions,
    /// Live until the close.
    session: *mut c_void,
}

// SAFETY: bale_gpu.dll takes a session's calls from any thread. `Shared` lets one at a time through.
unsafe impl Send for Session {}

/// What the engine plays.
pub struct Plays<'a> {
    /// A live media source of Windows', or a stream if there is a `mime_type`.
    pub source: *mut c_void,
    pub mime_type: Option<&'a str>,
    /// Where it opens, in player seconds.
    pub start: f64,
    /// The swap chain's format, by bale_gpu's number.
    pub target: u32,
}

/// Every sound and picture track, each in the engine's order.
#[derive(Clone, Debug, Default)]
pub struct Tracks {
    pub audio: Vec<EngineTrack>,
    pub video: Vec<EngineTrack>,
}

/// What the engine told since it was last asked.
pub struct Events {
    events: [EngineEvent; EVENTS],
    count: usize,
    pub seconds: f64,
    pub lost: u32,
}

const EVENTS: usize = 256;
const FAILED: i32 = 0x8000_4005_u32.cast_signed();

fn functions() -> Result<EngineFunctions, Missing> {
    let library = library(c"bale_gpu_abi_version", ENGINE_ABI)?;
    // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
    unsafe { EngineFunctions::find(|name| export(library, name)) }.ok_or(Missing::Function)
}

impl Session {
    /// Shows the film's first picture, paused. Waits for the source for as long as that takes; only `film`'s cancel ends it.
    pub fn open(film: &Arc<Shared>, plays: &Plays<'_>) -> Result<Self, Failure> {
        let (session, report) = match functions() {
            Ok(functions) => Self::try_open(film, plays, functions),
            Err(Missing::Abi(_)) => (
                Err(0x8000_4002_u32.cast_signed()),
                "Rust GPU layer ABI mismatch".to_owned(),
            ),
            Err(Missing::Library) => no_functions("DllNotFoundException", 0x8013_1524),
            Err(Missing::Function) => no_functions("EntryPointNotFoundException", 0x8013_1523),
        };
        if let Err(hresult) = session {
            film.log(&format!("engine: open failed 0x{hresult:08X}"));
        }
        for line in report.lines().filter(|line| !line.is_empty()) {
            film.log(&format!("engine: {line}"));
        }
        session.map_err(|hresult| Failure::Engine { hresult })
    }

    fn try_open(
        film: &Arc<Shared>,
        plays: &Plays<'_>,
        functions: EngineFunctions,
    ) -> (Result<Self, i32>, String) {
        let mime_type: Vec<u16> = plays.mime_type.unwrap_or_default().encode_utf16().collect();
        let (width, height) = film.size();
        let start = Some(plays.start).filter(|start| start.is_finite() && *start > 0.0);
        let attaching = Attaching::new(film, functions.bale_gpu_panel_set_swap_chain_handle);
        let cancel: *const AtomicI32 = film.cancel.flag();
        let mut report = vec![0_u8; 16 * 1024];
        let mut session = std::ptr::null_mut();
        // SAFETY: the source is live, the text and the callback's context outlive the call, the cancel is a 32-bit number
        // that is only written atomically, and the answers have their places.
        let written = unsafe {
            (functions.bale_gpu_engine_session_open_target)(
                std::ptr::null(),
                0,
                plays.source,
                mime_type.as_ptr(),
                mime_type.len() as u32,
                width,
                height,
                Some(picture::attach),
                (&raw const attaching).cast_mut().cast(),
                start.unwrap_or_default(),
                1,
                0,
                plays.target,
                cancel.cast(),
                &mut session,
                report.as_mut_ptr(),
                report.len() as u32,
            )
        };
        let report = text(report, written);
        let opened = if session.is_null() {
            Err(error_in(&report))
        } else {
            Ok(Self { functions, session })
        };
        (opened, report)
    }

    pub fn state(&self) -> Option<EngineState> {
        let mut state = EngineState::default();
        // SAFETY: the session is live and the output writable.
        let answer =
            unsafe { (self.functions.bale_gpu_engine_session_state)(self.session, &mut state) };
        (answer >= 0).then_some(state)
    }

    pub fn events(&self) -> Option<Events> {
        let mut told = Events {
            events: [EngineEvent::default(); EVENTS],
            count: 0,
            seconds: 0.0,
            lost: 0,
        };
        let mut count = 0;
        // SAFETY: the session is live and the outputs are writable, the first of them `EVENTS` times.
        let answer = unsafe {
            (self.functions.bale_gpu_engine_session_events)(
                self.session,
                told.events.as_mut_ptr(),
                EVENTS as u32,
                &mut count,
                &mut told.seconds,
                &mut told.lost,
            )
        };
        told.count = (count as usize).min(EVENTS);
        (answer >= 0).then_some(told)
    }

    pub fn play(&self) -> i32 {
        // SAFETY: the session is live.
        unsafe { (self.functions.bale_gpu_engine_session_play)(self.session) }
    }

    pub fn pause(&self) -> i32 {
        // SAFETY: the session is live.
        unsafe { (self.functions.bale_gpu_engine_session_pause)(self.session) }
    }

    /// FFmpegInteropX lands on a keyframe either way; Windows' own reader may, if it is allowed to.
    pub fn seek(&self, seconds: f64) -> i32 {
        // SAFETY: the session is live.
        unsafe { (self.functions.bale_gpu_engine_session_seek)(self.session, seconds, 1) }
    }

    pub fn resize(&self, (width, height): (u32, u32)) -> i32 {
        // SAFETY: the session is live.
        unsafe { (self.functions.bale_gpu_engine_session_resize)(self.session, width, height) }
    }

    pub fn tracks(&self) -> Tracks {
        let mut tracks = Tracks::default();
        let mut count = 0;
        // SAFETY: the session is live and the output writable.
        let answer = unsafe {
            (self.functions.bale_gpu_engine_session_stream_count)(self.session, &mut count)
        };
        for index in 0..if answer < 0 { 0 } else { count } {
            let mut stream = EngineStream::default();
            // SAFETY: as above.
            let answer = unsafe {
                (self.functions.bale_gpu_engine_session_stream_info)(
                    self.session,
                    index,
                    &mut stream,
                )
            };
            match stream.kind {
                _ if answer < 0 => {}
                1 => tracks.audio.push(track(index, &stream)),
                2 => tracks.video.push(track(index, &stream)),
                _ => {}
            }
        }
        tracks
    }

    /// Whether the engine plays it instead of the others of its kind now. `of` finds it among the tracks.
    pub fn select(&self, index: u32, of: impl Fn(&Tracks) -> bool) -> bool {
        // SAFETY: the session is live.
        let answer =
            unsafe { (self.functions.bale_gpu_engine_session_select_stream)(self.session, index) };
        answer >= 0 && of(&self.tracks())
    }

    /// The film's picture and sound end. Answers what the engine reported.
    pub fn close(self) -> String {
        let mut report = vec![0_u8; 8 * 1024];
        // SAFETY: the session is live, and this was its owner.
        let written = unsafe {
            (self.functions.bale_gpu_engine_session_close)(
                self.session,
                report.as_mut_ptr(),
                report.len() as u32,
            )
        };
        text(report, written)
    }

    /// For the debug server's own functions, which want the session itself.
    #[cfg(feature = "debug-probes")]
    pub fn raw(&self) -> *mut c_void {
        self.session
    }
}

impl Events {
    pub fn all(&self) -> &[EngineEvent] {
        &self.events[..self.count]
    }
}

fn track(index: u32, stream: &EngineStream) -> EngineTrack {
    let text = |text: &[u16]| {
        let end = text.iter().position(|unit| *unit == 0);
        let text = &text[..end.unwrap_or(text.len())];
        (!text.is_empty()).then(|| String::from_utf16_lossy(text))
    };
    EngineTrack {
        index,
        is_selected: stream.selected != 0,
        language: text(&stream.language),
        codec: EngineTrack::codec_of(stream.subtype),
        channels: (stream.channels > 0).then(|| stream.channels.into()),
        name: text(&stream.name),
    }
}

fn text(mut buffer: Vec<u8>, written: u32) -> String {
    buffer.truncate(written as usize);
    String::from_utf8_lossy(&buffer).into_owned()
}

/// As the log has always named it.
fn no_functions(kind: &str, hresult: u32) -> (Result<Session, i32>, String) {
    let line = format!("Engine session: {kind} 0x{hresult:08X}");
    (Err(hresult.cast_signed()), line)
}

/// The report's first error, or that there was one.
fn error_in(report: &str) -> i32 {
    let digits = report.split_once("Error: 0x").and_then(|(_, rest)| {
        let end = rest.find(|digit: char| !digit.is_ascii_hexdigit());
        rest.get(..end.unwrap_or(rest.len()).min(8))
    });
    let code = digits.and_then(|digits| u32::from_str_radix(digits, 16).ok());
    code.map_or(FAILED, u32::cast_signed)
}
