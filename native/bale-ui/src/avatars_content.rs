//! What Choose a picture shows and tells its host, without a call of Windows: `win/avatars.rs` draws it.

use crate::avatars::At;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pill {
    pub label: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub key: String,
    pub current: bool,
    /// What Narrator says ("Picture 3, current").
    pub name: String,
}

/// The places as the host's layout has them, in epx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub title: (f32, f32),
    /// The pill row's left, top and width (Shuffle ends on its right).
    pub pills: (f32, f32, f32),
    /// The grid's column lefts, top, row pitch and picture size.
    pub lefts: Vec<f32>,
    pub top: f32,
    pub pitch: f32,
    pub size: f32,
    /// The big picture's column: left, width, and its picture size; centred between the grid's top and `bottom`.
    pub preview: (f32, f32, f32),
    pub bottom: f32,
    pub check: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub title: String,
    pub pills: Vec<Pill>,
    /// Shuffle's label, when shown (not for Initials).
    pub shuffle: Option<String>,
    pub pictures: Vec<Picture>,
    /// The big picture until a picture has focus (the form's own), and the name under it.
    pub preview: Option<String>,
    pub name: String,
    /// No name typed: `name` is the placeholder, in the caption colour.
    pub placeholder: bool,
    /// The accent mark's fill and the check's ink on it.
    pub mark: u32,
    pub mark_ink: u32,
    pub places: Places,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Chosen(At),
    /// The keys of the pictures the page wants.
    Want(Vec<String>),
    Focus(At, String),
}
