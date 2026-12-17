//! The handle ABI for the shell top bar's model (`shell_model.rs`): numbers in, a caller's buffer of
//! [`ShellAction`]s out. A null handle or a caught panic returns 0 actions (or −1).

use std::sync::Mutex;

use crate::abi_meters::{create, destroy, with};
use crate::shell_model::{Action, Anchor, Focus, Key, Menu, ShellModel, TabKind};

/// One action. `kind`: 1 open (`menu`, `x` anchor: a tab or −1 the avatar, `y` 1 entered), 2 close, 3 focused (`x`:
/// 0 the page, 1 a tab, 2 the avatar, 3 a row; `y` the tab or column, `z` the row), 4 navigate (`x` the tab),
/// 5 activate (`menu`, `x` column, `y` row). `menu`: 0 library, 1 For You, 2 profile.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShellAction {
    pub kind: i32,
    pub menu: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

fn menu_code(menu: Menu) -> i32 {
    match menu {
        Menu::Library => 0,
        Menu::ForYou => 1,
        Menu::Profile => 2,
    }
}

fn anchor_code(anchor: Anchor) -> i32 {
    match anchor {
        Anchor::Tab(i) => i32::try_from(i).unwrap_or(i32::MAX),
        Anchor::Avatar => -1,
    }
}

fn index(i: usize) -> i32 {
    i32::try_from(i).unwrap_or(i32::MAX)
}

fn focus_code(focus: Focus) -> (i32, i32, i32) {
    match focus {
        Focus::Content => (0, 0, 0),
        Focus::Tab(i) => (1, index(i), 0),
        Focus::Avatar => (2, 0, 0),
        Focus::Row { column, row } => (3, index(column), index(row)),
    }
}

fn encode(action: Action) -> ShellAction {
    match action {
        Action::Open {
            menu,
            anchor,
            entered,
        } => ShellAction {
            kind: 1,
            menu: menu_code(menu),
            x: anchor_code(anchor),
            y: i32::from(entered),
            z: 0,
        },
        Action::Close => ShellAction {
            kind: 2,
            ..ShellAction::default()
        },
        Action::Focused(focus) => {
            let (x, y, z) = focus_code(focus);
            ShellAction {
                kind: 3,
                menu: 0,
                x,
                y,
                z,
            }
        }
        Action::Navigate(tab) => ShellAction {
            kind: 4,
            x: index(tab),
            ..ShellAction::default()
        },
        Action::Activate { menu, column, row } => ShellAction {
            kind: 5,
            menu: menu_code(menu),
            x: index(column),
            y: index(row),
            z: 0,
        },
    }
}

/// Copies up to `capacity` actions to `out`; returns how many were copied.
///
/// # Safety
/// `out` is null or has room for `capacity` actions.
unsafe fn write(actions: &[Action], out: *mut ShellAction, capacity: i32) -> i32 {
    if out.is_null() {
        return 0;
    }
    let count = actions.len().min(usize::try_from(capacity).unwrap_or(0));
    for (i, action) in actions.iter().take(count).enumerate() {
        // SAFETY: i < capacity, as the caller promises room.
        unsafe { out.add(i).write(encode(*action)) };
    }
    index(count)
}

/// # Safety
/// `kinds` points to `count` bytes (0 plain, 1 library, 2 For You), or `count` is 0.
unsafe fn tabs(kinds: *const u8, count: i32) -> Vec<TabKind> {
    let count = usize::try_from(count).unwrap_or(0);
    if kinds.is_null() || count == 0 {
        return Vec::new();
    }
    // SAFETY: the caller's promise.
    unsafe { std::slice::from_raw_parts(kinds, count) }
        .iter()
        .map(|kind| match kind {
            1 => TabKind::Library,
            2 => TabKind::ForYou,
            _ => TabKind::Plain,
        })
        .collect()
}

fn anchor_of(code: i32) -> Anchor {
    usize::try_from(code).map_or(Anchor::Avatar, Anchor::Tab)
}

/// # Safety
/// As [`tabs`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_shell_create(
    kinds: *const u8,
    count: i32,
) -> *mut Mutex<ShellModel> {
    // SAFETY: the caller guarantees `count` readable bytes at `kinds` (# Safety above); tabs() returns empty for null
    // or a non-positive count.
    create(ShellModel::new(unsafe { tabs(kinds, count) }))
}

/// # Safety
/// A live handle, destroyed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_shell_destroy(handle: *mut Mutex<ShellModel>) {
    // SAFETY: the caller passes a handle from the matching create call and releases it exactly once (# Safety above);
    // destroy() ignores null.
    unsafe { destroy(handle) }
}

/// # Safety
/// A live handle; `kinds` as [`tabs`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_shell_set_tabs(
    handle: *mut Mutex<ShellModel>,
    kinds: *const u8,
    count: i32,
) {
    // SAFETY: the caller guarantees `count` readable bytes at `kinds` (# Safety above); tabs() returns empty for null
    // or a non-positive count.
    let tabs = unsafe { tabs(kinds, count) };
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, (), |model| model.set_tabs(tabs)) }
}

/// The open menu's row counts per column and the row focus enters it on.
///
/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_shell_set_rows(
    handle: *mut Mutex<ShellModel>,
    first: i32,
    second: i32,
    entry: i32,
) {
    let count = |n: i32| usize::try_from(n).unwrap_or(0);
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe {
        with(handle, (), |model| {
            model.set_rows([count(first), count(second)]);
            model.set_entry(count(entry));
        })
    }
}

/// Focus came to the bar: `anchor` a tab, or −1 the avatar; `quiet` 1 when it is a closed menu's anchor.
///
/// # Safety
/// A live handle; `out` as [`write`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_shell_enter(
    handle: *mut Mutex<ShellModel>,
    anchor: i32,
    quiet: u8,
    now: u64,
    out: *mut ShellAction,
    capacity: i32,
) -> i32 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let actions = unsafe {
        with(handle, Vec::new(), |model| {
            model.enter(anchor_of(anchor), now, quiet != 0)
        })
    };
    // SAFETY: the caller guarantees `capacity` writable ShellAction slots at `out` (# Safety above); write() checks
    // null and stops at `capacity`.
    unsafe { write(&actions, out, capacity) }
}

/// A key: 0 left, 1 right, 2 up, 3 down, 4 select, 5 back, 6 menu.
///
/// # Safety
/// A live handle; `out` as [`write`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_shell_key(
    handle: *mut Mutex<ShellModel>,
    key: i32,
    now: u64,
    out: *mut ShellAction,
    capacity: i32,
) -> i32 {
    let key = match key {
        0 => Key::Left,
        1 => Key::Right,
        2 => Key::Up,
        3 => Key::Down,
        4 => Key::Select,
        5 => Key::Back,
        6 => Key::Menu,
        _ => return 0,
    };
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let actions = unsafe { with(handle, Vec::new(), |model| model.key(key, now)) };
    // SAFETY: the caller guarantees `capacity` writable ShellAction slots at `out` (# Safety above); write() checks
    // null and stops at `capacity`.
    unsafe { write(&actions, out, capacity) }
}

/// # Safety
/// A live handle; `out` as [`write`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_shell_tick(
    handle: *mut Mutex<ShellModel>,
    now: u64,
    out: *mut ShellAction,
    capacity: i32,
) -> i32 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let actions = unsafe { with(handle, Vec::new(), |model| model.tick(now)) };
    // SAFETY: the caller guarantees `capacity` writable ShellAction slots at `out` (# Safety above); write() checks
    // null and stops at `capacity`.
    unsafe { write(&actions, out, capacity) }
}

/// The pending dwell's end, or −1.
///
/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_shell_deadline(handle: *mut Mutex<ShellModel>) -> i64 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe {
        with(handle, -1, |model| {
            model
                .deadline()
                .map_or(-1, |at| i64::try_from(at).unwrap_or(i64::MAX))
        })
    }
}

/// Focus left the bar by the host's doing (`leave` 1), or the host closed the menu itself (`leave` 0).
///
/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_shell_release(handle: *mut Mutex<ShellModel>, leave: u8) {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe {
        with(handle, (), |model| {
            if leave != 0 {
                model.leave();
            } else {
                model.closed();
            }
        })
    }
}

/// The focus now as a focused action's `x`, `y`, `z` (−1 in `x` before any); the open menu as `menu` and `anchor`
/// (−2 in `menu` when none).
///
/// # Safety
/// A live handle; `focus` and `open` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_shell_state(
    handle: *mut Mutex<ShellModel>,
    focus: *mut ShellAction,
    open: *mut ShellAction,
) -> u8 {
    if focus.is_null() || open.is_null() {
        return 0;
    }
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let state = unsafe { with(handle, None, |model| Some((model.focus(), model.open()))) };
    let Some((now, menu)) = state else {
        return 0;
    };
    let (x, y, z) = now.map_or((-1, 0, 0), focus_code);
    let open_state = menu.map_or(
        ShellAction {
            kind: 0,
            menu: -2,
            x: 0,
            y: 0,
            z: 0,
        },
        |(menu, anchor)| ShellAction {
            kind: 1,
            menu: menu_code(menu),
            x: anchor_code(anchor),
            y: 0,
            z: 0,
        },
    );
    // SAFETY: checked non-null; writable as the caller promises.
    unsafe {
        focus.write(ShellAction {
            kind: 3,
            menu: 0,
            x,
            y,
            z,
        });
        open.write(open_state);
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_handle_runs_the_model_and_encodes_its_actions() {
        let kinds = [0u8, 1, 2];
        // SAFETY: test: every handle comes from the matching create call above and is destroyed once at the end;
        // pointer arguments point to locals that outlive each call.
        unsafe {
            let shell = bale_core_shell_create(kinds.as_ptr(), 3);
            let mut out = [ShellAction::default(); 8];
            let n = bale_core_shell_enter(shell, 1, 0, 0, out.as_mut_ptr(), 8);
            assert_eq!(
                &out[..n as usize],
                &[ShellAction {
                    kind: 3,
                    menu: 0,
                    x: 1,
                    y: 1,
                    z: 0
                }]
            );
            assert_eq!(bale_core_shell_deadline(shell), 120);
            let n = bale_core_shell_tick(shell, 120, out.as_mut_ptr(), 8);
            assert_eq!(
                &out[..n as usize],
                &[ShellAction {
                    kind: 1,
                    menu: 0,
                    x: 1,
                    y: 0,
                    z: 0
                }]
            );
            bale_core_shell_set_rows(shell, 3, 2, 1);
            let n = bale_core_shell_key(shell, 3, 200, out.as_mut_ptr(), 8);
            assert_eq!(
                &out[..n as usize],
                &[ShellAction {
                    kind: 3,
                    menu: 0,
                    x: 3,
                    y: 0,
                    z: 1
                }]
            );
            let n = bale_core_shell_key(shell, 4, 210, out.as_mut_ptr(), 8);
            assert_eq!(
                &out[..n as usize],
                &[ShellAction {
                    kind: 5,
                    menu: 0,
                    x: 0,
                    y: 1,
                    z: 0
                }]
            );
            let (mut focus, mut open) = (ShellAction::default(), ShellAction::default());
            assert_eq!(bale_core_shell_state(shell, &mut focus, &mut open), 1);
            assert_eq!(
                (focus.x, focus.y, focus.z, open.menu, open.x),
                (3, 0, 1, 0, 1)
            );
            bale_core_shell_release(shell, 1);
            bale_core_shell_state(shell, &mut focus, &mut open);
            assert_eq!((focus.x, open.menu), (0, -2));
            assert_eq!(bale_core_shell_key(shell, 9, 0, out.as_mut_ptr(), 8), 0);
            bale_core_shell_destroy(shell);
            assert_eq!(
                bale_core_shell_tick(std::ptr::null_mut(), 0, out.as_mut_ptr(), 8),
                0
            );
        }
    }
}
