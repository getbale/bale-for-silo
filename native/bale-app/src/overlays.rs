//! What lies over every page: one layer for the whole window, with the toast. A page asks for it ([`Request`]), and so does
//! the host for its own pages ([`host::Ask`]).
//!
//! It is a state like a page ([`crate::page`]): an event goes in, and what is to be done comes out, in its order. It draws
//! nothing and keeps no time itself. native/bale-native runs it (`app_abi/overlays.rs`), one for the window, and
//! `OverlayLayer.cs` is its place there.
//!
//! [`Request`]: crate::host::Request

mod asked;
pub mod host;
mod toasts;

use std::time::Duration;

pub use self::asked::Asked;
use self::host::Room;
pub use self::toasts::Toast;
use self::toasts::Toasts;

/// The window, in the units its places are in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub width: f32,
    pub height: f32,
    /// How many pixels one of them is.
    pub scale: f32,
}

#[derive(Default)]
pub struct Overlays {
    window: Option<Window>,
    /// Marks what is chosen, and the toast's edge.
    accent: u32,
    toasts: Toasts,
    issued: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// It has this size from now on.
    Window(Window),
    Accent(u32),
    /// Say something, under a [number](Overlays::number) of its own.
    Toast {
        number: u64,
        toast: Toast,
    },
    /// The answer to [`Step::FindRoom`]; None: there is no bar.
    Room {
        toast: u64,
        room: Option<Room>,
    },
    /// Take this toast away, if it is still there.
    HideToast {
        toast: u64,
    },
    /// What came of [`Step::DrawToast`].
    ToastDrawn {
        toast: u64,
        is_drawn: bool,
    },
    TimeUp {
        timer: Timer,
        ticket: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Timer {
    /// The toast's time is over.
    Toast,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    /// Ask the host where the bar of the page on screen has room for this toast ([`Event::Room`]).
    FindRoom {
        toast: u64,
    },
    /// Draw it, in the place of the one that shows ([`Event::ToastDrawn`]).
    DrawToast {
        toast: u64,
        content: Box<ui::toast::Content>,
        scale: f32,
    },
    ClearToast,
    /// A screen reader reads this once, when it has nothing else to say. Empty: there is nothing any more.
    Announce(String),
    /// [`Event::TimeUp`] after a while. A timer runs once at a time.
    Wait {
        timer: Timer,
        ticket: u64,
        after: Duration,
    },
}

impl Overlays {
    /// The next number for what is asked for.
    pub fn number(&mut self) -> u64 {
        self.issued += 1;
        self.issued
    }

    /// Whether this toast is still the one that shows.
    pub fn is_showing(&self, toast: u64) -> bool {
        self.toasts.is_showing(toast)
    }

    pub fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Window(window) => {
                self.window = Some(window);
                Vec::new()
            }
            Event::Accent(accent) => {
                self.accent = accent;
                Vec::new()
            }
            Event::Toast { number, toast } => self.toasts.ask(number, toast),
            Event::Room { toast, room } => match self.window {
                Some(window) => self.toasts.place(toast, room, window, self.accent),
                None => self.toasts.hide(toast),
            },
            Event::ToastDrawn { toast, is_drawn } => self.toasts.drawn(toast, is_drawn),
            Event::HideToast { toast } => self.toasts.hide(toast),
            Event::TimeUp {
                timer: Timer::Toast,
                ticket,
            } => self.toasts.hide(ticket),
        }
    }

    /// The toast that shows, for the debug server: what it says and the kind of its place.
    #[cfg(any(test, feature = "debug-probes"))]
    pub fn toast(&self) -> Option<(&Toast, &'static str)> {
        self.toasts.shown()
    }
}

#[cfg(test)]
mod tests;
