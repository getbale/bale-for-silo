//! The debug server's way into the player that is open. Only in test builds (`debug-probes`).

use bale_app::player_face::PlayerFace;
use bale_app::player_flow::debug::Command;
use bale_app::player_flow::order::Event;
use bale_app::player_flow::playback_control::Control;
use bale_app::player_host::debug::Settings;
use bale_app::player_host::debug_file::FileFacts;
use serde::de::DeserializeOwned;

use super::super::app_abi::give;
use super::super::{E_HANDLE, E_INVALIDARG, E_POINTER, OK, S_FALSE, text};
use super::controls::FaceWork;
use super::debug::Text;
use super::{happen, visit, with};

/// What `bale_player_debug_command` can say, with C#'s numbers (`PlayerDebugCommand`).
fn command(kind: u32, value: f64, flag: bool) -> Option<Command> {
    Some(match kind {
        0 => Command::Control(Control::Play),
        1 => Command::Control(Control::Pause),
        2 => Command::Seek {
            seconds: value,
            pauses: flag,
        },
        3 => Command::PickAudio(value as i32),
        4 => Command::PickCaptions(flag.then_some(value as u32)),
        5 => Command::Fail,
        6 => Command::Stall(value as i64),
        7 => Command::Stop,
        8 => Command::Control(Control::Toggle),
        _ => return None,
    })
}

/// A command, whose answer comes as `Ask::Reply` with this `number`. `flag`: a seek pauses, or closed captions are picked
/// rather than switched off.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_debug_command(
    player: u64,
    number: u64,
    kind: u32,
    value: f64,
    flag: i32,
) -> i32 {
    let Some(command) = command(kind, value, flag != 0) else {
        return E_INVALIDARG;
    };
    if visit(player).is_none() {
        return E_HANDLE;
    }
    happen(player, Event::Debug(number, command));
    OK
}

/// A [`Text`], for `bale_ui_free`. S_FALSE: there is none, or the player is at work.
///
/// # Safety
/// `description` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_debug_read(
    player: u64,
    what: u32,
    description: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    let Some(what) = Text::of(what) else {
        return E_INVALIDARG;
    };
    let read = || {
        let answer = with(player, |visit| visit.at_once(|visit| visit.read_text(what)));
        answer.flatten().flatten()
    };
    // SAFETY: the caller's promise.
    unsafe { give(description, length, read) }
}

/// 0 puts the pane of figures up or away (S_FALSE: it is up), 1 scrolls it by `value`, 2 and 3 show a version notice and a
/// notice of the quality, 4 takes the drawn layer down, 5 has the figures read and told (`Ask::Figures`).
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_debug_do(player: u64, action: u32, value: f64) -> i32 {
    let work: FaceWork = match action {
        0 => {
            let toggled = with(player, |visit| {
                visit.at_once(|visit| visit.toggle_pane()).flatten()
            });
            return match toggled.flatten() {
                Some(true) => S_FALSE,
                Some(false) => OK,
                None => E_HANDLE,
            };
        }
        1 => Box::new(move |face, now| {
            face.tell(now, |face, now| face.scroll_stats_pane(value, now))
        }),
        2 => Box::new(|face, now| {
            face.tell(now, |face, now| {
                face.show_sample_version_notice(now.0.now_ms);
                Vec::new()
            })
        }),
        3 => Box::new(|face, now| {
            face.tell(now, |face, _| {
                face.show_sample_quality_notice();
                Vec::new()
            })
        }),
        4 => Box::new(|face, now| face.tell(now, PlayerFace::reset_layer)),
        5 => {
            let read = with(player, |visit| {
                visit.at_once(|visit| visit.read_figures(true, false))
            });
            return read.map_or(E_HANDLE, |_| OK);
        }
        _ => return E_INVALIDARG,
    };
    with(player, |visit| visit.tell_controls(work)).map_or(E_HANDLE, |()| OK)
}

/// # Safety
/// `json` points to `length` bytes.
unsafe fn parsed<T: DeserializeOwned>(json: *const u8, length: usize) -> Option<T> {
    // SAFETY: the caller's promise.
    let json = unsafe { text(json, length) }?;
    serde_json::from_str(json).ok()
}

/// The pane's rows: a label and a value each.
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_debug_pane(
    player: u64,
    json: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(rows) = (unsafe { parsed(json, length) }) else {
        return E_INVALIDARG;
    };
    with(player, |visit| visit.fill_pane(rows)).map_or(E_HANDLE, |()| OK)
}

/// The rows of the figures with what only the host knows, from inside `Ask::Figures`: a label and a value each.
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_debug_rows(
    player: u64,
    json: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(rows) = (unsafe { parsed(json, length) }) else {
        return E_INVALIDARG;
    };
    with(player, |visit| visit.statistics.take_rows(rows)).map_or(E_HANDLE, |()| OK)
}

/// The debug server's switches ([`Settings`]), from inside `Ask::DebugSettings`.
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_debug_settings(
    player: u64,
    json: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(settings) = (unsafe { parsed::<Settings>(json, length) }) else {
        return E_INVALIDARG;
    };
    with(player, |visit| visit.attempts.hear_settings(settings)).map_or(E_HANDLE, |()| OK)
}

/// The answer to `Ask::ProbeFile`: what the file is ([`FileFacts`]).
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_debug_probed(
    player: u64,
    number: u64,
    json: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(facts) = (unsafe { parsed::<FileFacts>(json, length) }) else {
        return E_INVALIDARG;
    };
    with(player, |visit| visit.probed(number, Ok(facts))).map_or(E_HANDLE, |()| OK)
}

/// The same when the file can't be played, with the reason.
///
/// # Safety
/// `reason` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_debug_refused(
    player: u64,
    number: u64,
    reason: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(reason) = (unsafe { text(reason, length) }) else {
        return E_INVALIDARG;
    };
    let told = with(player, |visit| visit.probed(number, Err(reason.to_owned())));
    told.map_or(E_HANDLE, |()| OK)
}

/// A font for `bale_player_debug_subtitles`.
#[repr(C)]
pub struct Font {
    name: *const u8,
    name_length: usize,
    data: *const u8,
    data_length: usize,
}

// C# declares it again (Native/PlayerHost.Debug.cs in Bale.Core).
const _: () = assert!(size_of::<Font>() == 32);

/// Draws a subtitle file over the film that plays (0 ASS, 1 SubRip, 2 WebVTT), or takes all of them away if `script` is null.
/// The layer's result.
///
/// # Safety
/// `script` is null or points to `length` bytes, `fonts` to `count` fonts, and those to theirs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_debug_subtitles(
    player: u64,
    format: u32,
    script: *const u8,
    length: usize,
    fonts: *const Font,
    count: usize,
) -> i32 {
    if script.is_null() {
        let cleared = with(player, |visit| {
            visit.at_once(|visit| visit.subtitles.clear())
        });
        return cleared.flatten().map_or(E_HANDLE, |()| OK);
    }
    if fonts.is_null() && count > 0 {
        return E_POINTER;
    }
    let of_page = if count == 0 {
        &[]
    } else {
        // SAFETY: the caller's promise.
        unsafe { std::slice::from_raw_parts(fonts, count) }
    };
    // SAFETY: the caller's promise.
    let read = of_page.iter().map(|font| unsafe {
        let name = text(font.name, font.name_length)?;
        let has_data = !font.data.is_null();
        has_data.then(|| {
            (
                name,
                std::slice::from_raw_parts(font.data, font.data_length),
            )
        })
    });
    let Some(fonts) = read.collect::<Option<Vec<_>>>() else {
        return E_INVALIDARG;
    };
    // SAFETY: checked non-null; as long as the caller says.
    let script = unsafe { std::slice::from_raw_parts(script, length) };
    let loaded = with(player, |visit| {
        visit.at_once(|visit| visit.load_subtitles(format, script, &fonts))
    });
    loaded.flatten().unwrap_or(E_HANDLE)
}
