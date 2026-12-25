//! Debug builds: `bale-debug.sh media-fault` for films that the engine reads. An armed outage or hang takes the line away from
//! every open film until it ends. In a hang the engine asks again meanwhile and a read waits for the bytes that aren't there,
//! which for the player is a line gone silent.

use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use huitzil_transport_http::SharedReader;

use crate::media_fault;

static FILMS: Mutex<Vec<Weak<SharedReader>>> = Mutex::new(Vec::new());

/// Before the film opens: the line may be down already.
pub fn add(film: &Arc<SharedReader>) {
    let mut films = FILMS.lock().unwrap_or_else(PoisonError::into_inner);
    films.retain(|film| film.strong_count() > 0);
    films.push(Arc::downgrade(film));
    film.set_outage(media_fault::armed());
}

/// A fault was armed or ended.
pub fn follow() {
    tell_all();
    if media_fault::armed() {
        std::thread::spawn(|| {
            while media_fault::armed() {
                std::thread::sleep(Duration::from_millis(20));
            }
            tell_all();
        });
    }
}

fn tell_all() {
    let films = FILMS.lock().unwrap_or_else(PoisonError::into_inner);
    for film in films.iter().filter_map(Weak::upgrade) {
        film.set_outage(media_fault::armed());
    }
}
