//! Whether a film runs, for what the console would rather do while none does (`crate::console`). From any thread.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The visits that have the playback resources: from a start until its films are closed. Two while the next film starts before
/// the last one has gone.
static HOLDERS: AtomicUsize = AtomicUsize::new(0);

/// A visit takes them once, and gives them back once (`bale_app::player_flow` sees to that).
pub fn took_resources() {
    HOLDERS.fetch_add(1, Ordering::SeqCst);
}

pub fn gave_resources_back() {
    HOLDERS.fetch_sub(1, Ordering::SeqCst);
}

/// A film is there, or one is on its way in or out.
pub fn film_runs() -> bool {
    HOLDERS.load(Ordering::SeqCst) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_runs_until_every_visit_has_given_the_resources_back() {
        assert!(!film_runs());
        took_resources();
        took_resources();
        gave_resources_back();
        assert!(film_runs());
        gave_resources_back();
        assert!(!film_runs());
    }
}
