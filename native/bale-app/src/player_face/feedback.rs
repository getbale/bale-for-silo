//! What a skip shows for a moment while the controls are down: how far, where it lands, and the film's bar.

use std::sync::Arc;

use super::facts::Facts;
use super::texts::{self, Clocks};

/// Every press begins it anew.
const SHOWN_FOR_MS: i64 = 1200;

/// What it says instead of the seconds.
#[derive(Clone, Debug, PartialEq)]
pub enum Label {
    Fixed(&'static str),
    /// A chapter's name.
    Chapter(Arc<str>),
}

/// What is on screen of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    label: Option<Label>,
    seconds: i32,
    landing: i64,
    has_hours: bool,
    pub clocks: Clocks,
}

impl Shown {
    pub fn change(&self) -> String {
        match &self.label {
            None => texts::change(self.seconds),
            Some(Label::Fixed(label)) => (*label).to_owned(),
            Some(Label::Chapter(name)) => name.to_string(),
        }
    }

    pub fn landing(&self) -> String {
        texts::clock(self.landing, self.has_hours)
    }
}

#[derive(Debug, Default)]
pub struct Feedback {
    /// It counts for every showing until another one is said: the host's own skips too say how far they go.
    pub label: Option<Label>,
    seconds: i32,
    target: f64,
    since: Option<i64>,
    pub shown: Option<Shown>,
}

impl Feedback {
    pub fn show(&mut self, seconds: i32, target: f64, now_ms: i64) {
        self.seconds = seconds;
        self.target = target;
        self.since = Some(now_ms);
    }

    pub fn hide(&mut self) {
        self.since = None;
        self.shown = None;
    }

    /// `position`: where the film or a scan is. `is_covered`: the controls' own bar shows it.
    pub fn update(&mut self, facts: &Facts, position: f64, is_covered: bool) {
        let can_show =
            facts.is_open() && !facts.is_suspended() && facts.has_attempt() && !is_covered;
        let is_due = |since| facts.now_ms - since < SHOWN_FOR_MS;
        self.shown = (can_show && self.since.is_some_and(is_due)).then(|| Shown {
            label: self.label.clone(),
            seconds: self.seconds,
            landing: texts::whole(self.target),
            has_hours: facts.length().is_some_and(|length| length >= 3600.0),
            clocks: Clocks::at(position, facts, true),
        });
    }
}
