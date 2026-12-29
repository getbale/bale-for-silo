//! What has the player's place on screen (`bale_app::player_host`): the program. It is asked for one thing at a time. What it does
//! then may call the player back: whatever that is waits until the step at hand is done.

use std::rc::Rc;
use std::sync::Arc;

use bale_app::player_host::{Ask, Layer, Question};

use crate::abi::app_abi::window::reads;
use crate::app_log;

/// What the place says before every step.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlaceFacts {
    /// The seconds since the viewer's midnight.
    pub day_seconds: f64,
    /// The system's animations are on.
    pub animates: bool,
    /// The controls have the keyboard's focus.
    pub is_host_focused: bool,
}

/// The program's side.
pub trait PlayerHost {
    fn facts(&self) -> PlaceFacts;

    /// Makes the place for the controls, and opens their layer in it before this returns.
    fn open_layer(&self) -> Layer;

    /// Does it at once.
    fn does(&self, ask: &Ask<'_>);

    /// The [`Answer`](bale_app::player_host::Answer) comes with this number, later or before this returns.
    fn answers(&self, number: u64, question: Question);
}

#[derive(Clone)]
pub struct Host(Rc<dyn PlayerHost>);

impl Host {
    pub fn new(program: Rc<dyn PlayerHost>) -> Self {
        Self(program)
    }

    pub fn facts(&self) -> PlaceFacts {
        self.0.facts()
    }

    pub fn open_layer(&self) -> Layer {
        self.0.open_layer()
    }

    /// One thing to be done.
    pub fn ask(&self, ask: &Ask<'_>) {
        reads::player_asks(ask);
        self.0.does(ask);
    }

    pub fn answers(&self, number: u64, question: Question) {
        self.0.answers(number, question);
    }

    /// A line for the app's log, or several that belong together.
    pub fn write(&self, line: &str) {
        app_log::lines(line);
    }

    /// The same for the subtitles, whose lines come from any thread.
    pub fn writer(&self) -> Arc<dyn Fn(&str) + Send + Sync> {
        Arc::new(app_log::lines)
    }
}
