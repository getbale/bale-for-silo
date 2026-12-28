//! A window that notes what is done with it.

use std::mem::take;

use bale_core::card_overlay::CardOverlayPreferencesData;
use serde_json::{Value, json};

use crate::debug_server::badges::Look;
use crate::debug_server::screen::Place;
use crate::debug_server::stage::{Drawn, Notice, Part, Stage};
use crate::host::Told;
use crate::navigation::Event;
use crate::overlays::host::Ask;

#[derive(Default)]
pub struct FakeStage {
    pub is_signed_in: bool,
    pub place: Place,
    pub kind: Option<&'static str>,
    pub page: &'static str,
    pub has_shell: bool,
    pub layer: Option<Value>,
    pub drawn: Drawn,
    pub badges: Option<CardOverlayPreferencesData>,
    pub open_failure: Option<&'static str>,
    pub failing: Vec<Part>,
    pub trueline: Option<&'static str>,
    /// What is on screen once the previews are closed.
    pub under_previews: Option<Box<FakeStage>>,
    /// What was done, in turn.
    pub done: Vec<String>,
}

impl FakeStage {
    pub fn on_page(kind: &'static str) -> Self {
        Self {
            is_signed_in: true,
            place: Place::Page,
            kind: Some(kind),
            has_shell: true,
            ..Self::default()
        }
    }

    pub fn with_player() -> Self {
        Self {
            is_signed_in: true,
            place: Place::Player,
            ..Self::default()
        }
    }
}

impl Stage for FakeStage {
    fn is_signed_in(&self) -> bool {
        self.is_signed_in
    }

    fn place(&self) -> Place {
        self.place
    }

    fn page_kind(&self) -> Option<String> {
        self.kind.map(str::to_owned)
    }

    fn page(&self) -> String {
        self.page.to_owned()
    }

    fn has_shell(&self) -> bool {
        self.has_shell
    }

    fn shell_stats(&self) -> String {
        format!("shell after {} acts\n", self.done.len())
    }

    fn layer(&self) -> Option<Value> {
        self.layer.clone()
    }

    fn drawn(&self) -> Drawn {
        self.drawn.clone()
    }

    fn badges(&self) -> Look {
        Look {
            preferences: self.badges.clone(),
            scale: 2.0,
        }
    }

    fn open_failure(&self) -> Option<String> {
        self.open_failure.map(str::to_owned)
    }

    fn is_failing(&self, part: Part) -> bool {
        self.failing.contains(&part)
    }

    fn trueline(&self) -> Result<String, String> {
        self.trueline
            .map(str::to_owned)
            .ok_or_else(|| "no Rust page is open".to_owned())
    }

    fn happens(&mut self, event: Event) {
        let mut done = take(&mut self.done);
        if let (Event::DebugClosePreviews, Some(under)) = (&event, self.under_previews.take()) {
            *self = *under;
        }
        done.push(format!("{event:?}"));
        self.done = done;
    }

    fn asks_layer(&mut self, ask: Ask) {
        if let (Ask::FailDialogs { is_on }, Some(layer)) = (&ask, &mut self.layer) {
            layer["dialogs_fail"] = json!(is_on);
        }
        self.done.push(format!("{ask:?}"));
    }

    fn tells_shell(&mut self, told: Told) {
        self.done.push(format!("{told:?}"));
    }

    fn shows_notice(&mut self, notice: Notice) {
        self.done.push(format!("{notice:?}"));
    }

    fn fails(&mut self, part: Part, is_on: bool) {
        self.failing.retain(|known| *known != part);
        if is_on {
            self.failing.push(part);
        }
        self.done.push(format!("{part:?} fail={is_on}"));
    }
}
