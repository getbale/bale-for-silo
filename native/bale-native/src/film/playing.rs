//! The engine opens the film's source at the film's place.

use std::sync::Arc;

use bale_core::film_opening::rest_of;
use bale_core::film_order::Failure;
use windows::Foundation::TimeSpan;

use super::engine::{Plays, Session};
use super::parts::{FilmParts, NOT_NOW, Wants, address, refused};
use super::running::Running;
use super::source::Bytes;

impl FilmParts {
    pub fn open_engine(&mut self, wants: &Wants) -> Result<(), Failure> {
        self.was_engine = true;
        let film = Arc::clone(&self.film);
        self.running = Some(Running::new(&film, Arc::clone(&wants.meter)));
        self.tell_length(wants)?;
        if self.samples.is_none() {
            self.bytes = Some(self.make_bytes()?);
        }
        film.log(&format!(
            "player: backend=engine route={}",
            wants.opening.route_words
        ));
        for line in &wants.opening.engine.lines {
            film.log(line);
        }
        #[cfg(feature = "debug-probes")]
        self.observe_frames(wants);
        let mime_type = wants.question.plan.stream.as_ref();
        let mime_type = mime_type.and_then(|stream| stream.mime_type.as_deref());
        let (source, mime_type) = match (&self.samples, &self.bytes) {
            (Some(samples), _) => (address(samples), None),
            (None, Some(Bytes::Anywhere(stream))) => {
                (address(stream), Some(mime_type.unwrap_or("video/mp4")))
            }
            (None, _) => return Err(NOT_NOW),
        };
        let session = Session::open(
            &film,
            &Plays {
                source,
                mime_type,
                start: if self.opens_at_place(wants) {
                    0.0
                } else {
                    wants.opening.window.place
                },
                target: wants.opening.engine.code,
            },
        )?;
        film.set_session(session);
        #[cfg(feature = "debug-probes")]
        self.log_frames(wants);
        // The film's place may have changed while the engine opened.
        self.resize();
        if let Some(running) = &mut self.running {
            running.look();
        }
        Ok(())
    }

    /// The engine stops at the length it reads now. A film that only goes forwards is as long as what is left of the title,
    /// not as long as FFmpeg guesses from what it has seen.
    fn tell_length(&self, wants: &Wants) -> Result<(), Failure> {
        const SECOND: f64 = 10_000_000.0;
        let source = wants.question.plan.source.as_ref();
        let title = source.and_then(|source| source.duration_seconds);
        let (Some(samples), true) = (&self.samples, self.is_forward_only()) else {
            return Ok(());
        };
        let Some(rest) = rest_of(title, wants.begins) else {
            return Ok(());
        };
        let rest = TimeSpan {
            Duration: (rest * SECOND) as i64,
        };
        samples.SetDuration(rest).map_err(refused)
    }

    /// The source gives its first picture from the film's place on, or from the nearest it has.
    fn opens_at_place(&self, wants: &Wants) -> bool {
        let source = wants.opening.source.as_ref();
        self.is_forward_only() || source.is_some_and(|source| source.opens_at_start)
    }

    pub fn go_to_place(&mut self, wants: &Wants) -> Result<(), Failure> {
        if self.opens_at_place(wants) {
            return Ok(());
        }
        let place = wants.opening.window.place;
        let running = self.running.as_mut().ok_or(NOT_NOW)?;
        running.seek(place).map_err(Failure::refused)
    }

    pub fn resize(&self) {
        let size = self.film.size();
        self.film.with_session(|session| session.resize(size));
    }
}
