//! What draws the loaded track, behind one face for the render thread (`overlay`): libass, and in a debug build ass-rs for the whole
//! scripts that the debug server wants from it (`ass_rs`). Where ass-rs fails, libass takes the script over in the same frame.

#[cfg(feature = "debug-probes")]
use std::cell::{Cell, RefCell};
#[cfg(feature = "debug-probes")]
use std::sync::Arc;

use super::Layout;
#[cfg(feature = "debug-probes")]
use super::ass_rs::counts::{Renderer as Choice, counts};
#[cfg(feature = "debug-probes")]
use super::ass_rs::{self, directwrite::DirectWrite};
use super::cc::LiveCommand;
use super::fallback::{DEFAULT_FAMILY, family_for};
use super::mask::Mask;
use super::schedule::Schedule;
use crate::ass::{Image, Images, Session, Track};

/// The renderers. As libass's session, all on the thread that made them.
pub(super) struct Renderers {
    libass: Session,
    #[cfg(feature = "debug-probes")]
    ass_rs: RefCell<ass_rs::Session>,
    /// See [`Renderers::has_taken_over`].
    #[cfg(feature = "debug-probes")]
    has_taken_over: Cell<bool>,
}

/// The loaded track, with what draws it.
pub(super) enum Loaded<'a> {
    Libass(Track<'a>),
    #[cfg(feature = "debug-probes")]
    AssRs(Box<ass_rs::Track>),
}

/// A drawn frame's masks, valid until the next one is drawn.
#[derive(Clone)]
pub(super) enum Masks<'a> {
    Libass(Images<'a>),
    #[cfg(feature = "debug-probes")]
    AssRs(ass_rs::Masks<'a>),
}

impl<'a> Iterator for Masks<'a> {
    type Item = Mask<'a>;

    fn next(&mut self) -> Option<Mask<'a>> {
        match self {
            Masks::Libass(images) => images.next().map(Image::mask),
            #[cfg(feature = "debug-probes")]
            Masks::AssRs(masks) => masks.next(),
        }
    }
}

impl Renderers {
    pub(super) fn new(layout: &Layout) -> Option<Self> {
        let libass = Session::new(layout.width as i32, layout.height as i32)?;
        let renderers = Renderers {
            libass,
            #[cfg(feature = "debug-probes")]
            ass_rs: RefCell::new(ass_rs::Session::new(Arc::new(DirectWrite::new()), layout)),
            #[cfg(feature = "debug-probes")]
            has_taken_over: Cell::new(false),
        };
        renderers.set_layout(layout);
        Some(renderers)
    }

    pub(super) fn set_layout(&self, layout: &Layout) {
        self.libass.set_layout(
            layout.width as i32,
            layout.height as i32,
            layout.margins(),
            layout.storage_size(),
        );
        #[cfg(feature = "debug-probes")]
        self.ass_rs.borrow_mut().set_layout(layout);
    }

    /// Adds a font of the film's or the server's, for this and every later track.
    pub(super) fn add_font(&self, name: &str, bytes: Vec<u8>) {
        self.libass.add_font(name, &bytes);
        // Whichever draws now: the overlay gets each font once, and the next script may be the other one's.
        #[cfg(feature = "debug-probes")]
        self.ass_rs.borrow_mut().add_font(bytes);
    }

    /// A whole script; `None` when it isn't one.
    pub(super) fn load(&self, script: &[u8]) -> Option<Loaded<'_>> {
        let default_family = family_for(script);
        self.libass.set_default_family(default_family);
        #[cfg(feature = "debug-probes")]
        if counts().next() == Choice::AssRs {
            let default_family = default_family.to_str().unwrap_or("Arial");
            match self.ass_rs.borrow().load(script, default_family) {
                Ok(track) => {
                    let track = track?;
                    counts().loaded(Choice::AssRs);
                    return Some(Loaded::AssRs(Box::new(track)));
                }
                Err(why) => {
                    let track = self.libass.track(script)?;
                    counts().taken_over(why);
                    return Some(Loaded::Libass(track));
                }
            }
        }
        #[cfg(feature = "debug-probes")]
        self.libass_draws();
        self.libass.track(script).map(Loaded::Libass)
    }

    /// ass-rs gives back what it only needs to draw.
    #[cfg(feature = "debug-probes")]
    fn libass_draws(&self) {
        self.ass_rs.borrow_mut().rest();
        counts().loaded(Choice::Libass);
    }

    /// An empty track of live captions (`cc`).
    pub(super) fn load_live(&self, header: &[u8]) -> Option<Loaded<'_>> {
        #[cfg(feature = "debug-probes")]
        self.libass_draws();
        self.libass.set_default_family(DEFAULT_FAMILY);
        self.libass.live_track(header).map(Loaded::Libass)
    }

    /// Looks for the fonts before `track`'s next frame, if they changed since its last. It can take a while.
    pub(super) fn ensure_fonts(&self, track: &Loaded<'_>) {
        match track {
            Loaded::Libass(_) => self.libass.ensure_fonts(),
            // Where it fails, the next frame fails the same way, and says why.
            #[cfg(feature = "debug-probes")]
            Loaded::AssRs(track) => {
                let _ = self.ass_rs.borrow_mut().prepare(track);
            }
        }
    }

    /// Draws `track` at `now_ms` and passes the masks to `draw`; with `always` false only when they changed since the last time.
    /// Returns how many there were. [`Renderers::ensure_fonts`] comes first.
    pub(super) fn render<'a>(
        &'a self,
        track: &mut Loaded<'a>,
        now_ms: i64,
        always: bool,
        draw: impl FnOnce(Masks<'_>),
    ) -> u32 {
        #[cfg(feature = "debug-probes")]
        let always = self.render_with_ass_rs(track, now_ms) || always;
        match track {
            Loaded::Libass(track) => {
                let draw = |images: Images<'_>| draw(Masks::Libass(images));
                self.libass.render(track, now_ms, always, draw)
            }
            #[cfg(feature = "debug-probes")]
            Loaded::AssRs(track) => {
                if !always {
                    return 0;
                }
                let masks = track.masks();
                draw(Masks::AssRs(masks.clone()));
                masks.count() as u32
            }
        }
    }

    /// Has ass-rs draw its `track`; one of libass's is left alone. True when there is another picture, or when ass-rs failed and the
    /// track is libass's now, whose first picture always is one.
    #[cfg(feature = "debug-probes")]
    fn render_with_ass_rs<'a>(&'a self, track: &mut Loaded<'a>, now_ms: i64) -> bool {
        let Loaded::AssRs(script) = track else {
            return false;
        };
        let rendered = self.ass_rs.borrow_mut().render(script, now_ms);
        let why = match rendered {
            Ok(is_changed) => return is_changed,
            Err(why) => why,
        };
        counts().taken_over(why);
        self.ass_rs.borrow_mut().rest();
        if let Some(taken_over) = self.libass.track(script.text().as_bytes()) {
            self.libass.ensure_fonts();
            *track = Loaded::Libass(taken_over);
            self.has_taken_over.set(true);
        }
        true
    }

    /// Whether libass took a track over since this was asked last: its events and schedule have to be read again.
    #[cfg(feature = "debug-probes")]
    pub(super) fn has_taken_over(&self) -> bool {
        self.has_taken_over.take()
    }
}

impl Loaded<'_> {
    /// Number of events (dialogue lines).
    pub(super) fn events(&self) -> u32 {
        match self {
            Loaded::Libass(track) => track.events(),
            #[cfg(feature = "debug-probes")]
            Loaded::AssRs(track) => track.events(),
        }
    }

    /// When the picture changes.
    pub(super) fn schedule(&self) -> Schedule {
        match self {
            Loaded::Libass(track) => track.schedule(),
            #[cfg(feature = "debug-probes")]
            Loaded::AssRs(track) => track.schedule(),
        }
    }

    /// Changes the events of a live track, and drops those that ended before `deadline_ms`.
    pub(super) fn change(&mut self, commands: Vec<LiveCommand>, deadline_ms: i64) {
        match self {
            Loaded::Libass(track) => {
                for command in commands {
                    match command {
                        LiveCommand::Add {
                            id,
                            layer,
                            start_ms,
                            end_ms,
                            text,
                        } => track.add_event(id, layer, start_ms, end_ms, &text),
                        LiveCommand::SetEnd { id, end_ms } => track.set_event_end(id, end_ms),
                        LiveCommand::Clear => track.flush_events(),
                    }
                }
                track.prune_events(deadline_ms);
            }
            // Live captions are always libass's.
            #[cfg(feature = "debug-probes")]
            Loaded::AssRs(_) => {}
        }
    }
}

#[cfg(all(test, feature = "debug-probes"))]
#[path = "renderers_tests.rs"]
mod tests;
