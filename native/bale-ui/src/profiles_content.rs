//! What Who's watching and Manage profiles show and tell their host, without a call of Windows: `win/profiles.rs` draws it,
//! and the page's logic (native/bale-app) makes it.

use crate::icon::Icon;
use crate::profiles::At;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub name: String,
    pub initial: String,
    /// The colour of the circle behind the picture, one of those the app package has a drawn circle for.
    pub tint: Option<u32>,
    /// The picture's key.
    pub picture: Option<String>,
    pub locked: bool,
    pub add: bool,
    /// Manage profiles' pencil badge.
    pub badge: bool,
    /// What a screen reader says on focus; the name when empty.
    pub spoken: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: String,
    pub icon: Option<Icon>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub title: String,
    pub subtitle: String,
    /// Manage profiles' line is secondary; Who's watching's quaternary.
    pub subtitle_secondary: bool,
    /// Empty for none.
    pub error: String,
    pub tiles: Vec<Tile>,
    pub buttons: Vec<Button>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A tile or a button was chosen.
    Chosen(At),
    /// The keys of the pictures the page wants.
    Want(Vec<String>),
    /// Focus moved; its name for a screen reader.
    Focus(At, String),
}
