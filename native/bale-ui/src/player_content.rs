//! What the player's controls show, and what they report: `win::player` draws it.

use crate::player::At;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    /// skip-back, play-pause, skip-forward, up-next, audio, subtitles, options, close.
    pub glyph: String,
    /// Shown beside the glyph on focus (labelled buttons only).
    pub label: String,
    /// The selection after the label on focus ("English", "Off").
    pub value: String,
    /// What Narrator says.
    pub name: String,
    /// In the right-hand group.
    pub right: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub eyebrow: String,
    pub title: String,
    pub buttons: Vec<Button>,
    /// Chapter starts as fractions of the bar.
    pub chapters: Vec<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub fraction: f32,
    pub elapsed: String,
    pub remaining: String,
    pub playing: bool,
    pub scrubbing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Chosen(At),
    Nudge(bool),
    Focus(At, String),
}
