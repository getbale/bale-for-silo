//! The drawn layer as the face uses it: native/bale-native has the real one, the tests a pretended one.

use std::path::PathBuf;

use ui::overlay::Piece;
use ui::player::At;
use ui::player_content::{Content, Progress};
use ui::shelf::Shelf;

/// How the drawn layer is after [`Drawing::open`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// It can't be drawn.
    Failed,
    /// The page has no size yet, and there is none.
    NoRoom,
    /// It was there.
    Open,
    /// It is new, and nothing is on it. One that was there before is closed.
    New,
}

/// What became of a key that the controls got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    NotTaken,
    Taken,
    /// Up from the bar.
    LeavesUp,
    /// The page's Back.
    LeavesBack,
}

pub trait Drawing {
    /// Has the host open the layer where there is none. It asks for nothing else meanwhile.
    fn open(&mut self) -> Layer;
    fn is_open(&self) -> bool;
    fn close(&mut self);
    /// Something of it went wrong since the last question.
    fn has_failed(&mut self) -> bool;
    /// Its size in epx.
    fn size(&self) -> (f64, f64);
    /// A line's width, or with `wraps` the height of the text in that width and with that line height.
    fn measure(&mut self, text: &str, size: f32, weight: u32, wraps: Option<(f32, f32)>) -> f64;

    fn set_controls(&mut self, content: Content);
    fn set_progress(&mut self, progress: Progress);
    fn show_controls(&mut self, is_shown: bool);
    fn focus(&mut self, at: At);
    /// The controls show their focus.
    fn set_active(&mut self, is_active: bool);
    fn set_overlay(&mut self, parts: Vec<Vec<Piece>>);
    fn set_shelf(&mut self, shelf: Option<Shelf>);
    fn set_shelf_picture(&mut self, key: &str, path: Option<PathBuf>);
    /// A key for the controls.
    fn key(&mut self, key: i32, is_down: bool, is_repeat: bool) -> Pressed;
}
