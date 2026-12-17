//! The handle ABI for focus-routing decisions (`focus_router.rs`).
//!
//! A `FocusMap` is built once into an immutable handle (`*mut FocusMap`, freed by a C#
//! `SafeHandle`). Each key press calls `bale_core_focus_map_route` with small fixed-size arguments
//! and receives a fixed-layout `FocusRouteResult`, with no JSON and no per-move string allocations.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::focus_router::{
    FocusAddress, FocusBackDestination, FocusEdge, FocusEdgeKind, FocusEntryRule, FocusInput,
    FocusMap, FocusOverlay, FocusZone, FocusZoneLayout, Id,
};

/// Offset + length into a flat UTF-16 `chars` or `i32` `row_starts` buffer.
/// `len < 0` represents C# `null`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SpanArg {
    pub offset: i32,
    pub len: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FocusEdgeArg {
    pub kind: u8,
    pub has_item: u8,
    pub _pad: [u8; 2],
    pub item: i32,
    pub zone_id: SpanArg,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FocusZoneArg {
    pub id: SpanArg,
    pub count: i32,
    pub columns: i32,
    pub entry_rule: u8,
    pub layout: u8,
    pub use_grid_page_edges: u8,
    pub has_remembered: u8,
    pub has_selected: u8,
    pub has_named_item: u8,
    pub _pad: [u8; 2],
    pub remembered: i32,
    pub selected: i32,
    pub named_item: i32,
    pub grid_row_starts: SpanArg,
    pub left: FocusEdgeArg,
    pub right: FocusEdgeArg,
    pub up: FocusEdgeArg,
    pub down: FocusEdgeArg,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FocusMapArg {
    pub back: u8,
    pub has_overlay: u8,
    pub overlay_captures_directions: u8,
    pub has_overlay_return_to: u8,
    pub has_remembered_content: u8,
    pub has_menu_anchor_item: u8,
    pub _pad: [u8; 2],
    pub overlay_return_to_item: i32,
    pub remembered_content_item: i32,
    pub menu_anchor_item: i32,
    pub overlay_return_to_zone: SpanArg,
    pub default_content_zone: SpanArg,
    pub remembered_content_zone: SpanArg,
    pub back_zone: SpanArg,
    pub overlay_zone: FocusZoneArg,
}

/// Fixed-layout routing result for `bale_core_focus_map_route`.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct FocusRouteResult {
    pub kind: u8,
    pub has_target: u8,
    pub has_edge_name: u8,
    pub edge_direction: u8,
    /// `>= 0`: index into `map.Zones`; `-1`: `map.Overlay.Zone`.
    pub target_zone_index: i32,
    pub target_item: i32,
}

fn read_id(chars: &[u16], span: SpanArg) -> Option<Id> {
    if span.len < 0 {
        return None;
    }
    let start = usize::try_from(span.offset).ok()?;
    let len = usize::try_from(span.len).ok()?;
    let end = start.checked_add(len)?;
    if end > chars.len() {
        return Some(Vec::new());
    }
    Some(chars[start..end].to_vec())
}

fn read_row_starts(buf: &[i32], span: SpanArg) -> Vec<i32> {
    if span.len <= 0 {
        return Vec::new();
    }
    let (Ok(start), Ok(len)) = (usize::try_from(span.offset), usize::try_from(span.len)) else {
        return Vec::new();
    };
    let Some(end) = start.checked_add(len) else {
        return Vec::new();
    };
    if end > buf.len() {
        return Vec::new();
    }
    buf[start..end].to_vec()
}

fn read_edge(chars: &[u16], arg: &FocusEdgeArg) -> FocusEdge {
    FocusEdge {
        kind: FocusEdgeKind::from_u8(arg.kind),
        zone_id: read_id(chars, arg.zone_id),
        item: (arg.has_item != 0).then_some(arg.item),
    }
}

fn read_zone(chars: &[u16], row_starts: &[i32], arg: &FocusZoneArg) -> FocusZone {
    FocusZone {
        id: read_id(chars, arg.id).unwrap_or_default(),
        count: arg.count,
        entry_rule: FocusEntryRule::from_u8(arg.entry_rule),
        layout: FocusZoneLayout::from_u8(arg.layout),
        columns: arg.columns,
        grid_row_starts: read_row_starts(row_starts, arg.grid_row_starts),
        use_grid_page_edges: arg.use_grid_page_edges != 0,
        remembered: (arg.has_remembered != 0).then_some(arg.remembered),
        selected: (arg.has_selected != 0).then_some(arg.selected),
        named_item: (arg.has_named_item != 0).then_some(arg.named_item),
        left: read_edge(chars, &arg.left),
        right: read_edge(chars, &arg.right),
        up: read_edge(chars, &arg.up),
        down: read_edge(chars, &arg.down),
    }
}

/// Builds an immutable `FocusMap` handle from flat C arrays.
///
/// # Safety
/// `map` must be non-null and valid; `zones`, `chars`, and `row_starts` must be valid for their
/// respective lengths when those lengths are greater than 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_focus_map_create(
    map: *const FocusMapArg,
    zones: *const FocusZoneArg,
    zones_len: usize,
    chars: *const u16,
    chars_len: usize,
    row_starts: *const i32,
    row_starts_len: usize,
) -> *mut FocusMap {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `map` null or pointing to a readable value for the length of this call (# Safety);
        // as_ref() turns null into None.
        let Some(arg) = (unsafe { map.as_ref() }) else {
            return std::ptr::null_mut();
        };
        let char_slice = if chars_len > 0 && !chars.is_null() {
            // SAFETY: `chars` is non-null and `chars_len` is non-zero (checked above); the caller guarantees
            // `chars_len` elements at `chars` for this call (# Safety).
            unsafe { std::slice::from_raw_parts(chars, chars_len) }
        } else {
            &[]
        };
        let row_slice = if row_starts_len > 0 && !row_starts.is_null() {
            // SAFETY: `row_starts` is non-null and `row_starts_len` is non-zero (checked above); the caller guarantees
            // `row_starts_len` elements at `row_starts` for this call (# Safety).
            unsafe { std::slice::from_raw_parts(row_starts, row_starts_len) }
        } else {
            &[]
        };
        let zone_slice = if zones_len > 0 && !zones.is_null() {
            // SAFETY: `zones` is non-null and `zones_len` is non-zero (checked above); the caller guarantees
            // `zones_len` elements at `zones` for this call (# Safety).
            unsafe { std::slice::from_raw_parts(zones, zones_len) }
        } else {
            &[]
        };

        let parsed_zones: Vec<FocusZone> = zone_slice
            .iter()
            .map(|z| read_zone(char_slice, row_slice, z))
            .collect();

        let overlay = (arg.has_overlay != 0).then(|| FocusOverlay {
            zone: read_zone(char_slice, row_slice, &arg.overlay_zone),
            captures_directions: arg.overlay_captures_directions != 0,
            return_to: (arg.has_overlay_return_to != 0).then(|| FocusAddress {
                zone_id: read_id(char_slice, arg.overlay_return_to_zone).unwrap_or_default(),
                item: arg.overlay_return_to_item,
            }),
        });

        let remembered_content = (arg.has_remembered_content != 0).then(|| FocusAddress {
            zone_id: read_id(char_slice, arg.remembered_content_zone).unwrap_or_default(),
            item: arg.remembered_content_item,
        });

        let focus_map = FocusMap {
            zones: parsed_zones,
            back: FocusBackDestination::from_u8(arg.back),
            default_content_zone: read_id(char_slice, arg.default_content_zone),
            remembered_content,
            overlay,
            menu_anchor_item: (arg.has_menu_anchor_item != 0).then_some(arg.menu_anchor_item),
            back_zone: read_id(char_slice, arg.back_zone),
        };

        Box::into_raw(Box::new(focus_map))
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// A handle from `bale_core_focus_map_create`, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_focus_map_destroy(handle: *mut FocusMap) {
    if !handle.is_null() {
        // SAFETY: non-null (checked above) and the caller passes a handle from the matching create call, released
        // exactly once, so the Box is still owned here.
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
            drop(Box::from_raw(handle));
        }));
    }
}

/// Routes one focus input against an immutable `FocusMap` handle.
///
/// # Safety
/// `handle` must be null or a live `FocusMap` handle; `current_zone_chars` must be valid for
/// `current_zone_len` code units when `has_current != 0 && current_zone_len > 0`; `out` must be
/// valid if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_focus_map_route(
    handle: *const FocusMap,
    has_current: u8,
    current_zone_chars: *const u16,
    current_zone_len: i32,
    current_item: i32,
    input: u8,
    out: *mut FocusRouteResult,
) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `handle` null or pointing to a readable value for the length of this call (#
        // Safety); as_ref() turns null into None.
        let Some(map) = (unsafe { handle.as_ref() }) else {
            return FocusRouteResult::default();
        };
        let current = if has_current != 0 {
            let slice = match usize::try_from(current_zone_len) {
                // SAFETY: `current_zone_chars` is non-null and `len` is non-zero (match guard); the caller guarantees
                // `len` readable elements at `current_zone_chars`.
                Ok(len) if len > 0 && !current_zone_chars.is_null() => unsafe {
                    std::slice::from_raw_parts(current_zone_chars, len)
                },
                _ => &[],
            };
            Some((slice, current_item))
        } else {
            None
        };
        let outcome = map.route(current, FocusInput::from_u8(input));
        FocusRouteResult {
            kind: outcome.kind as u8,
            has_target: u8::from(outcome.target.is_some()),
            has_edge_name: u8::from(outcome.overlay_edge.is_some()),
            edge_direction: outcome.overlay_edge.map(|d| d as u8).unwrap_or(0),
            target_zone_index: outcome.target.map(|(z, _)| z).unwrap_or(0),
            target_item: outcome.target.map(|(_, i)| i).unwrap_or(0),
        }
    }))
    .unwrap_or_default();

    if !out.is_null() {
        // SAFETY: `out` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out = result };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::focus_router::FocusRouteKind;

    #[test]
    fn abi_create_route_destroy_and_null_safety() {
        let mut chars: Vec<u16> = Vec::new();
        let mut push_str = |s: &str| -> SpanArg {
            let offset = chars.len() as i32;
            chars.extend(s.encode_utf16());
            SpanArg {
                offset,
                len: (chars.len() as i32) - offset,
            }
        };

        let z0_id = push_str("top-bar");
        let z1_id = push_str("row-1");
        let null_span = SpanArg { offset: 0, len: -1 };

        let zones = [
            FocusZoneArg {
                id: z0_id,
                count: 3,
                columns: 1,
                entry_rule: FocusEntryRule::Selected as u8,
                layout: FocusZoneLayout::Horizontal as u8,
                has_selected: 1,
                selected: 1,
                grid_row_starts: null_span,
                down: FocusEdgeArg {
                    kind: FocusEdgeKind::NextZone as u8,
                    zone_id: null_span,
                    ..Default::default()
                },
                left: FocusEdgeArg {
                    zone_id: null_span,
                    ..Default::default()
                },
                right: FocusEdgeArg {
                    zone_id: null_span,
                    ..Default::default()
                },
                up: FocusEdgeArg {
                    zone_id: null_span,
                    ..Default::default()
                },
                ..Default::default()
            },
            FocusZoneArg {
                id: z1_id,
                count: 5,
                columns: 1,
                entry_rule: FocusEntryRule::First as u8,
                layout: FocusZoneLayout::Horizontal as u8,
                grid_row_starts: null_span,
                up: FocusEdgeArg {
                    kind: FocusEdgeKind::NextZone as u8,
                    zone_id: null_span,
                    ..Default::default()
                },
                left: FocusEdgeArg {
                    zone_id: null_span,
                    ..Default::default()
                },
                right: FocusEdgeArg {
                    zone_id: null_span,
                    ..Default::default()
                },
                down: FocusEdgeArg {
                    zone_id: null_span,
                    ..Default::default()
                },
                ..Default::default()
            },
        ];

        let map_arg = FocusMapArg {
            back: FocusBackDestination::Exit as u8,
            overlay_return_to_zone: null_span,
            default_content_zone: null_span,
            remembered_content_zone: null_span,
            back_zone: null_span,
            ..Default::default()
        };

        // SAFETY: test: every handle comes from the matching create call above and is destroyed once at the end;
        // pointer arguments point to locals that outlive each call.
        unsafe {
            let handle = bale_core_focus_map_create(
                &map_arg,
                zones.as_ptr(),
                zones.len(),
                chars.as_ptr(),
                chars.len(),
                std::ptr::null(),
                0,
            );
            assert!(!handle.is_null());

            let mut out = FocusRouteResult::default();
            bale_core_focus_map_route(
                handle,
                0,
                std::ptr::null(),
                0,
                0,
                FocusInput::Open as u8,
                &mut out,
            );
            assert_eq!(out.kind, FocusRouteKind::Move as u8);
            assert_eq!(out.has_target, 1);
            assert_eq!(out.target_zone_index, 1);
            assert_eq!(out.target_item, 0);

            let row1: Vec<u16> = "row-1".encode_utf16().collect();
            bale_core_focus_map_route(
                handle,
                1,
                row1.as_ptr(),
                row1.len() as i32,
                0,
                FocusInput::Up as u8,
                &mut out,
            );
            assert_eq!(out.kind, FocusRouteKind::Move as u8);
            assert_eq!(out.target_zone_index, 0);
            assert_eq!(out.target_item, 1);

            bale_core_focus_map_destroy(handle);

            // Null safety
            bale_core_focus_map_route(
                std::ptr::null(),
                0,
                std::ptr::null(),
                0,
                0,
                FocusInput::Open as u8,
                &mut out,
            );
            assert_eq!(out.kind, FocusRouteKind::Stop as u8);
            bale_core_focus_map_destroy(std::ptr::null_mut());
        }
    }
}
