//! The window, for the commands that read it or do something with it in one turn of its thread.

use serde_json::Value;

use super::answer::Answer;
use super::badges::Look;
use super::screen::Place;
use crate::host::Told;
use crate::navigation::Event;
use crate::overlays::host::Ask;

/// What can be made to fail as if it couldn't be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Every page, but not the shell's bar.
    Pages,
    Shell,
    Player,
}

/// A notice of the player's with made-up content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Version,
    Quality,
}

/// What is drawn, and what the program takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    /// The measurements, as JSON.
    pub stats: Value,
    /// The player's error, while it is drawn.
    pub error: Option<String>,
    /// The player's pane of figures, while it is drawn.
    pub pane: Option<String>,
    pub app_memory: Option<u64>,
    pub handles: Option<u32>,
}

pub trait Stage {
    fn is_signed_in(&self) -> bool;
    fn place(&self) -> Place;
    /// Which page is on screen; None in the player's place.
    fn page_kind(&self) -> Option<String>;
    /// What that page says of itself.
    fn page(&self) -> String;
    /// The shell's bar is on screen.
    fn has_shell(&self) -> bool;
    fn shell_stats(&self) -> String;
    /// What the layer over the pages shows. None: it isn't there.
    fn layer(&self) -> Option<Value>;
    fn drawn(&self) -> Drawn;
    /// How the pages draw the badges on their cards.
    fn badges(&self) -> Look;
    /// Why what is on screen couldn't be opened.
    fn open_failure(&self) -> Option<String>;
    fn is_failing(&self, part: Part) -> bool;
    /// What is on screen as Trueline's JSON, or why there is none.
    fn trueline(&self) -> Result<String, String>;

    fn happens(&mut self, event: Event);
    fn asks_layer(&mut self, ask: Ask);
    fn tells_shell(&mut self, told: Told);
    fn shows_notice(&mut self, notice: Notice);
    fn fails(&mut self, part: Part, is_on: bool);
}

/// Where the window is.
pub trait Staged {
    /// Does this on the window's thread, or says why it wasn't done.
    fn on_stage(&self, work: impl FnOnce(&mut dyn Stage) -> Answer + Send + 'static) -> Answer;
}

/// Which page the viewer sees is one of these, by the beginning of its name.
pub fn shows(stage: &dyn Stage, kind: &str) -> bool {
    stage
        .page_kind()
        .is_some_and(|shown| shown.starts_with(kind))
}
