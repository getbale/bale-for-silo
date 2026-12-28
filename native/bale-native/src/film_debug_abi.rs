//! The films of the debug server's `play-url`, which come from anywhere and belong to nobody.

use std::sync::Arc;

use bale_core::film_media::{Media, NoOwner};
use bale_core::models::PlaybackPlan;

use super::{E_HANDLE, E_INVALIDARG, E_POINTER, Reading, begins, text, with};
use crate::film;

/// Opens the reader of a file at `address`. `plan` is the JSON of a plan that the debug server made up for it.
///
/// # Safety
/// The texts point to as many bytes as their lengths say, and `reading` is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_film_read_file(
    film: u64,
    address: *const u8,
    address_length: usize,
    plan: *const u8,
    plan_length: usize,
    reading: *const Reading,
) -> i32 {
    // SAFETY: the caller's promise.
    let (address, plan, reading) = unsafe {
        let address = text(address, address_length);
        (address, text(plan, plan_length), reading.as_ref())
    };
    let (Some(address), Some(plan), Some(reading)) = (address, plan, reading) else {
        return E_POINTER;
    };
    let Ok(plan) = serde_json::from_str::<PlaybackPlan>(plan) else {
        return E_INVALIDARG;
    };
    let media = Media::debug_file(address.to_owned(), &plan);
    with(film, |film| begins(film, media, Arc::new(NoOwner), reading))
}

/// Reads the file at `position`, for the debug server's own look into it. Waits for the bytes, so not from the UI thread.
/// Answers how many there were; 0 at the file's end or when the read failed.
///
/// # Safety
/// `buffer` is writable for `capacity` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_film_read_bytes(
    film: u64,
    position: u64,
    buffer: *mut u8,
    capacity: u32,
) -> i32 {
    if buffer.is_null() {
        return E_POINTER;
    }
    // SAFETY: the caller's promise.
    let buffer = unsafe { std::slice::from_raw_parts_mut(buffer, capacity as usize) };
    let Some(reader) = film::film(film).and_then(|film| film.reader()) else {
        return E_HANDLE;
    };
    let read = reader
        .file()
        .and_then(|file| file.read(position, buffer).ok());
    read.unwrap_or_default() as i32
}

/// How many bytes the file has. 0: there is no file's reader.
#[unsafe(no_mangle)]
pub extern "C" fn bale_film_file_length(film: u64) -> u64 {
    let reader = film::film(film).and_then(|film| film.reader());
    reader.map_or(0, |reader| reader.file().map_or(0, |file| file.length()))
}
