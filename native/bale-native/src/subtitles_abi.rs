//! The player's subtitles (ABI 80): bale-core's player_subtitles over bale_gpu.dll, for the player's page in C#. The page
//! opens them once, tells them what happens to its film, and closes them when it goes. Everything here comes from the UI
//! thread. A film that is over, a mount that is gone or a closed handle changes nothing.
//!
//! - `log(text, length)` and `wake(context)` are called from any thread, `log` also within a call. After `wake` the page
//!   calls `bale_ui_subtitles_step` on the UI thread. A `wake` may still come after the close.
//! - Every mount of a film has a number of its own, never 0.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use bale_core::player_session::viewer::Viewer;
use bale_core::player_subtitles::captions::Pick;
use bale_core::player_subtitles::layer::{Look, Style};
use bale_core::player_subtitles::layout::Panel;
use bale_core::player_subtitles::play::Play;
use bale_core::player_subtitles::{Host, Job, Moment, PlayerSubtitles, Start};
use bale_core::windows_threads;
use windows_core::IInspectable;
use windows_core::Interface;

use super::{E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, S_FALSE, text};
use crate::gpu_layer::{GpuLayer, Log};
use crate::gpu_library::BALE_GPU;

/// UTF-8 text that is readable during the call.
type Hear = extern "C" fn(text: *const u8, length: usize);
type Wake = extern "C" fn(context: *mut c_void);

struct Open {
    // Dropped before the panel on which it draws.
    subtitles: PlayerSubtitles<GpuLayer>,
    _panel: Option<IInspectable>,
}

#[derive(Default)]
struct State {
    last: u64,
    open: HashMap<u64, Open>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// `Moment` (player_subtitles.rs) as the page writes it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Now {
    mount: u64,
    now_ms: i64,
    position: f64,
    rate: f64,
    timeline_offset: f64,
    is_playing: u32,
    is_seeking: u32,
}

impl From<Now> for Moment {
    fn from(now: Now) -> Self {
        Moment {
            mount: now.mount,
            now_ms: now.now_ms,
            position: now.position,
            is_playing: now.is_playing != 0,
            rate: now.rate,
            is_seeking: now.is_seeking != 0,
            timeline_offset: now.timeline_offset,
        }
    }
}

/// `Start` (mount.rs) as the page writes it, but for the play and the font.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MountStart {
    mount: u64,
    panel: Panel,
    look: Look,
    /// Of a film without a server, or -1.
    stream: i32,
    is_ffmpeg: u32,
    has_recovered: u32,
    is_style_read: u32,
    /// The mount plays already, and gets another subtitle.
    is_change: u32,
}

/// What the page does then.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MountStarted {
    /// The FFmpeg source hands over this stream's pictures under the token, unless that is 0.
    token: u64,
    stream: i32,
    needs_new_plan: u32,
}

/// What the menus show: the channel that captions are read from, the found ones as bits, and whether they are on.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CaptionsState {
    channel: u32,
    found: u32,
    is_on: u32,
}

// C# declares them again (Services/PlayerSubtitles.cs).
const _: () = assert!(
    size_of::<Now>() == 48
        && size_of::<Panel>() == 40
        && size_of::<Look>() == 36
        && size_of::<MountStart>() == 104
        && size_of::<MountStarted>() == 16
        && size_of::<CaptionsState>() == 12
);

fn guarded(work: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(E_UNEXPECTED)
}

fn with(handle: u64, work: impl FnOnce(&mut PlayerSubtitles<GpuLayer>) -> i32) -> i32 {
    guarded(|| {
        STATE.with_borrow_mut(|state| match state.open.get_mut(&handle) {
            Some(open) => work(&mut open.subtitles),
            None => E_HANDLE,
        })
    })
}

/// # Safety
/// `now` is null or readable.
unsafe fn with_now(
    handle: u64,
    now: *const Now,
    work: impl FnOnce(&mut PlayerSubtitles<GpuLayer>, &Moment) -> i32,
) -> i32 {
    // SAFETY: the caller's promise.
    match unsafe { now.as_ref() } {
        Some(now) => with(handle, |subtitles| work(subtitles, &Moment::from(*now))),
        None => E_POINTER,
    }
}

/// # Safety
/// `pointer` is null, for no text, or points to `length` readable bytes.
unsafe fn optional_text<'a>(pointer: *const u8, length: usize) -> Option<&'a str> {
    // SAFETY: the caller's promise.
    unsafe { text(pointer, length) }
}

/// A job that finds no thread is dropped, which counts as failed.
fn work(job: Job) {
    let run = move || {
        // Without it the job can still do all but call Windows' own objects.
        let _ = windows_threads::join();
        // One that panics has told so by itself, as a job without a result.
        let _ = catch_unwind(AssertUnwindSafe(job));
    };
    let thread = std::thread::Builder::new().name("bale-subtitles".to_owned());
    drop(thread.spawn(run));
}

/// Opens the subtitles of a player's page. They draw on `panel` once a film has any.
///
/// # Safety
/// `panel` is null or the page's SwapChainPanel as a live `IInspectable`, and `handle` is writable. `log`, `wake` and
/// `context` stay valid as long as the program runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_open(
    panel: *mut c_void,
    log: Option<Hear>,
    wake: Option<Wake>,
    context: *mut c_void,
    handle: *mut u64,
) -> i32 {
    let (Some(log), Some(wake), false) = (log, wake, handle.is_null()) else {
        return E_POINTER;
    };
    guarded(|| {
        // SAFETY: null, or live through this call; the clone keeps it from then on.
        let panel = unsafe { IInspectable::from_raw_borrowed(&panel) }.cloned();
        let log: Log = Arc::new(move |line: &str| log(line.as_ptr(), line.len()));
        let context = context as usize;
        let host = Host {
            log: log.clone(),
            work: Box::new(work),
            wake: Box::new(move || wake(context as *mut c_void)),
        };
        let pointer = panel
            .as_ref()
            .map_or(std::ptr::null_mut(), |panel| panel.as_raw());
        // SAFETY: `Open` keeps the panel longer than what draws on it.
        let layer = unsafe { GpuLayer::new(pointer, BALE_GPU, log) };
        let subtitles = PlayerSubtitles::new(layer, host);
        STATE.with_borrow_mut(|state| {
            state.last += 1;
            let open = Open {
                subtitles,
                _panel: panel,
            };
            state.open.insert(state.last, open);
            // SAFETY: checked non-null; writable as the caller promises.
            unsafe { handle.write(state.last) };
        });
        OK
    })
}

/// Ends what is shown and what is under way.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_subtitles_close(handle: u64) -> i32 {
    guarded(|| {
        drop(STATE.with_borrow_mut(|state| state.open.remove(&handle)));
        OK
    })
}

/// Another play begins, with closed captions off.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_subtitles_begin_play(handle: u64) -> i32 {
    with(handle, |subtitles| {
        subtitles.begin_play();
        OK
    })
}

/// A mount before its source is made, or with `is_change` the one that plays, gets the subtitle of its play's plan.
///
/// # Safety
/// `viewer` is null, for a film without a server, or open (`bale_core_player_open`), and `attempt` is the number of its
/// play. `start` and `now` are readable, `font` points to `font_length` bytes of UTF-8, and `started` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_start(
    handle: u64,
    viewer: *const Viewer,
    attempt: u64,
    start: *const MountStart,
    font: *const u8,
    font_length: usize,
    now: *const Now,
    started: *mut MountStarted,
) -> i32 {
    // SAFETY: the caller's promise.
    let (Some(start), false) = (unsafe { start.as_ref() }, started.is_null()) else {
        return E_POINTER;
    };
    // SAFETY: as above.
    let play = unsafe { viewer.as_ref() }
        .map(|viewer| Arc::new(viewer.served_play(attempt)) as Arc<dyn Play>);
    // SAFETY: as above.
    let font = unsafe { optional_text(font, font_length) }.unwrap_or_default();
    let begun = Start {
        mount: start.mount,
        play,
        stream: (start.stream >= 0).then_some(start.stream),
        is_ffmpeg: start.is_ffmpeg != 0,
        has_recovered: start.has_recovered != 0,
        panel: start.panel,
        style: Style {
            look: start.look,
            font: font.to_owned(),
        },
        is_style_read: start.is_style_read != 0,
    };
    // SAFETY: as above.
    unsafe {
        with_now(handle, now, |subtitles, now| {
            let answer = if start.is_change != 0 {
                subtitles.change_track(begun, now)
            } else {
                subtitles.start(begun, now)
            };
            started.write(MountStarted {
                token: answer.pictures.map_or(0, |pictures| pictures.token),
                stream: answer.pictures.map_or(-1, |pictures| pictures.stream),
                needs_new_plan: answer.needs_new_plan.into(),
            });
            OK
        })
    }
}

/// The mount's source is about to be made. `codec`: the video's, or null when FFmpeg doesn't read the film. `token` gets the
/// one under which the source hands over the video's packets, or 0.
///
/// # Safety
/// `codec` is null or points to `codec_length` bytes of UTF-8, `now` is readable and `token` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_open_captions(
    handle: u64,
    mount: u64,
    codec: *const u8,
    codec_length: usize,
    now: *const Now,
    token: *mut u64,
) -> i32 {
    if token.is_null() {
        return E_POINTER;
    }
    // SAFETY: the caller's promise.
    unsafe {
        let codec = optional_text(codec, codec_length);
        with_now(handle, now, |subtitles, now| {
            token.write(subtitles.open_captions(mount, codec, now).unwrap_or(0));
            OK
        })
    }
}

/// FFmpeg opened the mount's film and can decode these subtitle streams.
///
/// # Safety
/// `streams` points to `count` readable numbers, or is null when there are none.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_found_streams(
    handle: u64,
    mount: u64,
    streams: *const i32,
    count: usize,
) -> i32 {
    let streams = match (streams.is_null(), count) {
        (_, 0) => &[],
        (true, _) => return E_POINTER,
        // SAFETY: the caller's promise.
        (false, _) => unsafe { std::slice::from_raw_parts(streams, count) },
    };
    with(handle, |subtitles| {
        subtitles.found_streams(mount, streams);
        OK
    })
}

/// The mount is open and about to play. S_FALSE: the page asks for another plan instead.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_subtitles_opened(handle: u64, mount: u64, has_recovered: i32) -> i32 {
    with(handle, |subtitles| {
        if subtitles.opened(mount, has_recovered != 0) {
            S_FALSE
        } else {
            OK
        }
    })
}

/// The mount's source is about to go.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_subtitles_close_mount(handle: u64) -> i32 {
    with(handle, |subtitles| {
        subtitles.close_mount();
        OK
    })
}

/// The player's tick, and `force` after a jump. S_FALSE: the menus have another row for closed captions.
///
/// # Safety
/// `now` is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_clock(handle: u64, now: *const Now, force: i32) -> i32 {
    // SAFETY: the caller's promise.
    unsafe {
        with_now(handle, now, |subtitles, now| {
            if subtitles.clock(now, force != 0) {
                S_FALSE
            } else {
                OK
            }
        })
    }
}

/// # Safety
/// `panel` is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_layout(handle: u64, panel: *const Panel) -> i32 {
    // SAFETY: the caller's promise.
    let Some(panel) = (unsafe { panel.as_ref() }) else {
        return E_POINTER;
    };
    with(handle, |subtitles| {
        subtitles.set_layout(*panel);
        OK
    })
}

/// The player's controls came up or went.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_subtitles_cover(handle: u64, is_covered: i32, milliseconds: u32) -> i32 {
    with(handle, |subtitles| {
        subtitles.set_covered(is_covered != 0, milliseconds);
        OK
    })
}

/// How texts and captions look, now that the server was asked.
///
/// # Safety
/// `look` and `now` are readable, and `font` points to `font_length` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_style(
    handle: u64,
    look: *const Look,
    font: *const u8,
    font_length: usize,
    now: *const Now,
) -> i32 {
    // SAFETY: the caller's promise.
    unsafe {
        let Some(look) = look.as_ref() else {
            return E_POINTER;
        };
        let style = Style {
            look: *look,
            font: optional_text(font, font_length)
                .unwrap_or_default()
                .to_owned(),
        };
        with_now(handle, now, |subtitles, now| {
            subtitles.set_style(style, now);
            OK
        })
    }
}

/// Takes the subtitle off the screen.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_subtitles_clear(handle: u64) -> i32 {
    with(handle, |subtitles| {
        subtitles.clear();
        OK
    })
}

/// Gives back what draws. `keeps_file`: the film comes back, and its text isn't fetched again.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_subtitles_drop_layer(handle: u64, keeps_file: i32) -> i32 {
    with(handle, |subtitles| {
        subtitles.drop_layer(keeps_file != 0);
        OK
    })
}

/// The viewer picked a row of the subtitle menu. Answers what the page does: 0 nothing, 1 show that captions went on, 2 turn
/// the server's subtitle off and then `bale_ui_subtitles_settle_pick`, 3 show that captions went off and ask the server for
/// the track, 4 ask the server for the track.
///
/// # Safety
/// `now` is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_pick(handle: u64, index: i32, now: *const Now) -> i32 {
    // SAFETY: the caller's promise.
    unsafe {
        with_now(handle, now, |subtitles, now| {
            match subtitles.pick(index, now) {
                Pick::Nothing => 0,
                Pick::CaptionsOn => 1,
                Pick::TurnOffServers => 2,
                Pick::AskServerCaptionsOff => 3,
                Pick::AskServer => 4,
            }
        })
    }
}

/// The server was asked to turn its subtitle off for captions.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_subtitles_settle_pick(handle: u64) -> i32 {
    with(handle, |subtitles| {
        subtitles.settle_pick();
        OK
    })
}

/// # Safety
/// `state` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_captions(handle: u64, state: *mut CaptionsState) -> i32 {
    if state.is_null() {
        return E_POINTER;
    }
    with(handle, |subtitles| {
        let captions = subtitles.captions();
        let captions = CaptionsState {
            channel: captions.channel,
            found: captions.found,
            is_on: captions.selected.into(),
        };
        // SAFETY: checked non-null; writable as the caller promises.
        unsafe { state.write(captions) };
        OK
    })
}

/// Takes what is done since the last time. After every `wake`.
///
/// # Safety
/// `now` is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_step(handle: u64, now: *const Now) -> i32 {
    // SAFETY: the caller's promise.
    unsafe {
        with_now(handle, now, |subtitles, now| {
            subtitles.step(now);
            OK
        })
    }
}

/// A font for `bale_ui_subtitles_load`.
#[cfg(feature = "debug-probes")]
#[repr(C)]
pub struct Font {
    name: *const u8,
    name_length: usize,
    data: *const u8,
    length: usize,
}

/// Draws a text given by hand over the film that plays. Answers the layer's result.
///
/// # Safety
/// `script` points to `length` readable bytes and `fonts` to `count` fonts, whose names are UTF-8 and readable like their
/// data. `now` is readable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_load(
    handle: u64,
    format: u32,
    script: *const u8,
    length: usize,
    fonts: *const Font,
    count: usize,
    now: *const Now,
) -> i32 {
    if script.is_null() || (fonts.is_null() && count != 0) {
        return E_POINTER;
    }
    let mut named = Vec::new();
    for index in 0..count {
        // SAFETY: the caller's promise.
        let font = unsafe { &*fonts.add(index) };
        // SAFETY: as above.
        let Some(name) = (unsafe { text(font.name, font.name_length) }) else {
            return E_INVALIDARG;
        };
        if font.data.is_null() {
            return E_POINTER;
        }
        // SAFETY: as above.
        named.push((name, unsafe {
            std::slice::from_raw_parts(font.data, font.length)
        }));
    }
    // SAFETY: as above.
    unsafe {
        let script = std::slice::from_raw_parts(script, length);
        with_now(handle, now, |subtitles, now| {
            subtitles.load_by_hand(format, script, &named, now)
        })
    }
}

/// What draws and how it does. Give the text back to `bale_ui_free`.
///
/// # Safety
/// `report` and `length` are writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_report(
    handle: u64,
    report: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    // SAFETY: the caller's promise.
    with(handle, |subtitles| unsafe {
        give(subtitles.overlay_report(), report, length)
    })
}

/// How the closed captions do. `route`: how the film plays, in the page's words, or null without a mount. Give the text back
/// to `bale_ui_free`.
///
/// # Safety
/// `route` is null or points to `route_length` bytes of UTF-8; `report` and `length` are writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_captions_report(
    handle: u64,
    route: *const u8,
    route_length: usize,
    report: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    // SAFETY: the caller's promise.
    with(handle, |subtitles| unsafe {
        let route = optional_text(route, route_length);
        give(subtitles.captions_report(route), report, length)
    })
}

/// # Safety
/// `given` and `length` are null or writable.
#[cfg(feature = "debug-probes")]
unsafe fn give(text: String, given: *mut *mut u8, length: *mut usize) -> i32 {
    if given.is_null() || length.is_null() {
        return E_POINTER;
    }
    let text = text.into_bytes().into_boxed_slice();
    // SAFETY: checked non-null; writable as the caller promises.
    unsafe {
        length.write(text.len());
        given.write(Box::into_raw(text).cast());
    }
    OK
}
