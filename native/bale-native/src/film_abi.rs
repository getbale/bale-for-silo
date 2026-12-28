//! What the player's page in C# still does with a film itself, by its number: it tells the size of the element that shows it.
//! The debug server also looks into its file, reads what decodes it and holds its frames to its clock. Everything else is the player's (`player/films.rs`).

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
    use bale_core::film_media::ReaderFigures;

    use super::super::app_abi::give;
    use super::super::{E_HANDLE, E_POINTER, OK};
    use crate::film;

    /// What the debug server's thread reads beside each picture's delivery.
    #[repr(C)]
    #[derive(Default)]
    pub struct Clock {
        /// In player seconds.
        position: f64,
        /// How often the file's reader had to wait for the network, and for how long. 0 of a reader that only goes forward.
        waits: u64,
        wait_us: u64,
        /// The two are there.
        reads_file: u32,
        reserved: u32,
    }

    // C# declares it again (Native/DebugFilm.cs in Bale.Core).
    const _: () = assert!(size_of::<Clock>() == 32);

    /// From any thread. E_HANDLE: the film is closed.
    ///
    /// # Safety
    /// `clock` is writable.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn bale_film_clock(film: u64, clock: *mut Clock) -> i32 {
        // SAFETY: the caller's promise.
        let Some(clock) = (unsafe { clock.as_mut() }) else {
            return E_POINTER;
        };
        let Some(film) = film::film(film) else {
            return E_HANDLE;
        };
        *clock = Clock {
            position: film.moment().position,
            ..Clock::default()
        };
        if let Some(ReaderFigures::File(reads)) = film.reader().map(|reader| reader.figures()) {
            clock.waits = reads.demand_waits;
            clock.wait_us = reads.demand_wait_us;
            clock.reads_file = 1;
        }
        OK
    }

    /// The streams that play and who decodes them, as JSON (`Figures`), to be freed with `bale_ui_free`. They may be as old
    /// as the last call: this one has them read again.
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
