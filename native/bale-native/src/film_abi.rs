//! What the player's page in C# still does with a film itself, by its number: it tells the size of the element that shows it.
//! Everything else is the player's (`player/films.rs`).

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
