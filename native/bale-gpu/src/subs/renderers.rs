//! What draws the loaded track, behind one face for the render thread (`overlay`): libass.

use super::Layout;
use super::cc::LiveCommand;
use super::fallback::{DEFAULT_FAMILY, family_for};
use super::mask::Mask;
use super::schedule::Schedule;
use crate::ass::{Image, Images, Session, Track};

/// The renderers. As libass's session, all on the thread that made them.
pub(super) struct Renderers {
    libass: Session,
}

/// The loaded track, with what draws it.
pub(super) enum Loaded<'a> {
    Libass(Track<'a>),
}

/// A drawn frame's masks, valid until the next one is drawn.
#[derive(Clone)]
pub(super) enum Masks<'a> {
    Libass(Images<'a>),
}

impl<'a> Iterator for Masks<'a> {
    type Item = Mask<'a>;

    fn next(&mut self) -> Option<Mask<'a>> {
        match self {
            Masks::Libass(images) => images.next().map(Image::mask),
        }
    }
}

impl Renderers {
    pub(super) fn new(layout: &Layout) -> Option<Self> {
        let libass = Session::new(layout.width as i32, layout.height as i32)?;
        let renderers = Renderers { libass };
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
    }

    /// Adds a font of the film's or the server's, for this and every later track.
    pub(super) fn add_font(&self, name: &str, bytes: Vec<u8>) {
        self.libass.add_font(name, &bytes);
    }

    /// A whole script; `None` when it isn't one.
    pub(super) fn load(&self, script: &[u8]) -> Option<Loaded<'_>> {
        self.libass.set_default_family(family_for(script));
        self.libass.track(script).map(Loaded::Libass)
    }

    /// An empty track of live captions (`cc`).
    pub(super) fn load_live(&self, header: &[u8]) -> Option<Loaded<'_>> {
        self.libass.set_default_family(DEFAULT_FAMILY);
        self.libass.live_track(header).map(Loaded::Libass)
    }

    /// Looks for the fonts before `track`'s next frame, if they changed since its last. It can take a while.
    pub(super) fn ensure_fonts(&self, track: &Loaded<'_>) {
        match track {
            Loaded::Libass(_) => self.libass.ensure_fonts(),
        }
    }

    /// Draws `track` at `now_ms` and passes the masks to `draw`; with `always` false only when they changed since the last time.
    /// Returns how many there were. [`Renderers::ensure_fonts`] comes first.
    pub(super) fn render(
        &self,
        track: &Loaded<'_>,
        now_ms: i64,
        always: bool,
        draw: impl FnOnce(Masks<'_>),
    ) -> u32 {
        match track {
            Loaded::Libass(track) => {
                let draw = |images: Images<'_>| draw(Masks::Libass(images));
                self.libass.render(track, now_ms, always, draw)
            }
        }
    }
}

impl Loaded<'_> {
    /// Number of events (dialogue lines).
    pub(super) fn events(&self) -> u32 {
        match self {
            Loaded::Libass(track) => track.events(),
        }
    }

    /// When the picture changes.
    pub(super) fn schedule(&self) -> Schedule {
        match self {
            Loaded::Libass(track) => track.schedule(),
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
        }
    }
}
