//! What the player's page in C# still does with a film itself, by its number: it tells the size of the element that shows it.
//! The debug server also looks into its file. Everything else is the player's (`player/films.rs`).

use super::{E_HANDLE, OK};
use crate::film;

/// The film's place has another size, in pixels.
#[unsafe(no_mangle)]
pub extern "C" fn bale_film_resize(film: u64, width: u32, height: u32) -> i32 {
    let Some(film) = film::film(film) else {
        return E_HANDLE;
    };
    film.resize(width, height);
    OK
}

#[cfg(feature = "debug-probes")]
mod debug {
    use super::super::{E_HANDLE, E_POINTER};
    use crate::film;

    /// Reads the file at `position`, for the debug server's own look into it. Waits for the bytes, so not from the UI
    /// thread. Answers how many there were; 0 at the file's end or when the read failed.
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
}
