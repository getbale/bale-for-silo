//! What the debug server does to the player's face. Only in test builds (`debug-probes`).

use std::sync::Arc;

use bale_app::player_face::{PlayerFace, Playing};
use bale_core::catalog::Page;

use super::super::app_abi::give;
use super::super::{E_HANDLE, E_INVALIDARG, E_POINTER, OK, S_FALSE, text};
use super::{enter, guarded, note, tell, with};

/// The file of a debug play was read: this is its title.
///
/// # Safety
/// `title` is an open title of bale-core's.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_debug_title(player: u64, title: *const Page) -> i32 {
    // SAFETY: the caller's promise.
    match unsafe { title.as_ref() } {
        Some(Page::Title(title)) => note(player, |face| face.take_debug_title(Arc::clone(title))),
        Some(_) => E_INVALIDARG,
        None => E_POINTER,
    }
}

/// The plan of a play that no server knows, as a server would send it.
///
/// # Safety
/// `json` and `file` point to their lengths' bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_debug_plan(
    player: u64,
    json: *const u8,
    length: usize,
    file: *const u8,
    file_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (json, file) = unsafe { (text(json, length), text(file, file_length)) };
    let (Some(Ok(plan)), Some(file)) = (json.map(serde_json::from_str), file) else {
        return E_INVALIDARG;
    };
    note(player, |face| {
        face.take_plan(Some(file.to_owned()), Playing::new(plan, (None, None)));
    })
}

/// 0 puts the pane of figures up or away (S_FALSE: it is up), 1 scrolls it by `value`, 2 and 3 show a version notice and a
/// notice of the quality, 4 takes the drawn layer down.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_debug_do(player: u64, action: u32, value: f64) -> i32 {
    match action {
        0 => guarded(|| {
            let toggled = enter(player, |face, now| {
                face.wake();
                face.enter(now, false, PlayerFace::toggle_stats_pane)
            });
            match toggled {
                Some(true) => S_FALSE,
                Some(false) => OK,
                None => E_HANDLE,
            }
        }),
        1 => tell(player, |face, now| {
            face.tell(now, |face, now| face.scroll_stats_pane(value, now))
        }),
        2 => tell(player, |face, now| {
            face.tell(now, |face, now| {
                face.show_sample_version_notice(now.0.now_ms);
                Vec::new()
            })
        }),
        3 => tell(player, |face, now| {
            face.tell(now, |face, _| {
                face.show_sample_quality_notice();
                Vec::new()
            })
        }),
        4 => tell(player, |face, now| face.tell(now, PlayerFace::reset_layer)),
        _ => E_INVALIDARG,
    }
}

/// The pane's rows, as JSON: a label and a value each.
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
    let Some(Ok(rows)) = unsafe { text(json, length) }.map(serde_json::from_str) else {
        return E_INVALIDARG;
    };
    tell(player, |face, now| {
        face.tell(now, |face, now| face.fill_stats_pane(rows, now))
    })
}

/// 0: how the pane is drawn, "true" or "false" in front. 1: the skip pill's marks. Give the text back to `bale_ui_free`.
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
    let read = || {
        with(player, |open| {
            let face = open.face.as_deref()?.awake()?;
            Some(if what == 0 {
                let (is_drawn, pane) = face.describe_stats_pane();
                format!("{is_drawn} {pane}")
            } else {
                face.describe_skip_markers()
            })
        })
        .flatten()
    };
    // SAFETY: the caller's promise.
    unsafe { give(description, length, read) }
}
