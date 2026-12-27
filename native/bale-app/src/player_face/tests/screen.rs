//! A pretended drawing of the player. Focus in its controls moves by the real rules (native/bale-ui's player.rs).

use std::path::PathBuf;

use ui::input::Action;
use ui::overlay::Piece;
use ui::player::{At, Controls, Move};
use ui::player_content::{Content, Event, Progress};
use ui::shelf::Shelf;

use crate::player_face::drawing::{Drawing, Layer, Pressed};

pub struct Screen {
    /// How the page is: a drawing opens only where there is room.
    pub has_room: bool,
    /// The next ones can't be opened.
    pub fails: bool,
    /// Something of the open one went wrong.
    pub broke: bool,
    /// Whoever opens it, or shows or hides the controls, panics.
    pub panics: bool,
    pub is_open: bool,
    /// How many were opened.
    pub opened: u32,
    pub size: (f64, f64),
    pub content: Option<Content>,
    pub progress: Option<Progress>,
    pub are_controls_shown: bool,
    pub is_active: bool,
    pub controls: Controls,
    pub overlay: Vec<Vec<Piece>>,
    pub shelf: Option<Shelf>,
    pub shelf_pictures: Vec<(String, Option<PathBuf>)>,
    /// How often something was sent to it.
    pub sent: u32,
    pub events: Vec<Event>,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            has_room: true,
            fails: false,
            broke: false,
            panics: false,
            is_open: false,
            opened: 0,
            size: (960.0, 540.0),
            content: None,
            progress: None,
            are_controls_shown: false,
            is_active: false,
            controls: Controls::default(),
            overlay: Vec::new(),
            shelf: None,
            shelf_pictures: Vec::new(),
            sent: 0,
            events: Vec::new(),
        }
    }
}

impl Screen {
    /// The layer went, and no other one can be opened.
    pub fn close_for_good(&mut self) {
        self.close();
        self.fails = true;
    }

    /// The text of every piece over the film.
    pub fn texts(&self) -> Vec<&str> {
        let pieces = self.overlay.iter().flatten();
        pieces
            .filter_map(|piece| match piece {
                Piece::Text { text, .. } | Piece::SkipChip { change: text, .. } => Some(&**text),
                _ => None,
            })
            .collect()
    }

    pub fn shows(&self, text: &str) -> bool {
        self.texts().contains(&text)
    }

    /// The controls' focused one.
    pub fn at(&self) -> &str {
        match self.controls.at() {
            At::Bar => "bar",
            At::Button(index) => {
                let content = self.content.as_ref().expect("the controls were sent");
                &content.buttons[index].glyph
            }
        }
    }

    fn tell(&mut self) {
        let plays = self
            .progress
            .as_ref()
            .is_some_and(|progress| progress.playing);
        let name = match self.at() {
            "bar" => "Timeline",
            "play-pause" if plays => "Pause",
            "play-pause" => "Play",
            glyph => {
                let mut buttons = self.content.as_ref().unwrap().buttons.iter();
                &buttons.find(|button| button.glyph == glyph).unwrap().name
            }
        };
        let event = Event::Focus(self.controls.at(), name.to_owned());
        self.events.push(event);
    }
}

impl Drawing for Screen {
    fn open(&mut self) -> Layer {
        assert!(!self.panics, "the drawing is broken");
        if self.is_open {
            return Layer::Open;
        }
        if !self.has_room {
            return Layer::NoRoom;
        }
        if self.fails {
            return Layer::Failed;
        }
        *self = Self {
            opened: self.opened + 1,
            size: self.size,
            sent: self.sent,
            is_open: true,
            ..Self::default()
        };
        Layer::New
    }

    fn is_open(&self) -> bool {
        self.is_open
    }

    fn close(&mut self) {
        self.is_open = false;
        self.are_controls_shown = false;
        self.overlay.clear();
        self.shelf = None;
    }

    fn has_failed(&mut self) -> bool {
        std::mem::take(&mut self.broke)
    }

    fn size(&self) -> (f64, f64) {
        self.size
    }

    fn measure(&mut self, text: &str, size: f32, _: u32, wraps: Option<(f32, f32)>) -> f64 {
        let width = text.chars().count() as f64 * f64::from(size) / 2.0;
        match wraps {
            Some((room, line)) => (width / f64::from(room)).ceil().max(1.0) * f64::from(line),
            None => width,
        }
    }

    fn set_controls(&mut self, content: Content) {
        assert!(self.is_open);
        self.sent += 1;
        let mut buttons = content.buttons.iter();
        let primary = buttons.position(|button| button.glyph == "play-pause");
        self.controls.set(content.buttons.len(), primary.unwrap());
        self.content = Some(content);
    }

    fn set_progress(&mut self, progress: Progress) {
        assert!(self.is_open);
        self.sent += 1;
        let looks = |progress: &Progress| (progress.playing, progress.scrubbing);
        let is_same = self.progress.as_ref().map(looks) == Some(looks(&progress));
        self.progress = Some(progress);
        if self.are_controls_shown && !is_same {
            self.tell();
        }
    }

    fn show_controls(&mut self, is_shown: bool) {
        assert!(!self.panics, "the drawing is broken");
        assert!(self.is_open);
        if !std::mem::replace(&mut self.are_controls_shown, is_shown) && is_shown {
            self.tell();
        }
    }

    fn focus(&mut self, at: At) {
        assert!(self.controls.focus(at));
        self.tell();
    }

    fn set_active(&mut self, is_active: bool) {
        self.is_active = is_active;
    }

    fn set_overlay(&mut self, parts: Vec<Vec<Piece>>) {
        assert!(self.is_open);
        self.sent += 1;
        self.overlay = parts;
    }

    fn set_shelf(&mut self, shelf: Option<Shelf>) {
        assert!(self.is_open);
        self.sent += 1;
        self.shelf = shelf;
    }

    fn set_shelf_picture(&mut self, key: &str, path: Option<PathBuf>) {
        assert!(self.is_open);
        self.shelf_pictures.push((key.to_owned(), path));
    }

    fn key(&mut self, key: i32, is_down: bool, is_repeat: bool) -> Pressed {
        let Some(action) = Action::from_key(key).filter(|_| is_down && self.is_open) else {
            return Pressed::NotTaken;
        };
        if is_repeat && !action.is_direction() {
            return Pressed::Taken;
        }
        match self.controls.apply(action) {
            Move::Nothing => {}
            Move::Moved => self.tell(),
            Move::Nudge(forward) => self.events.push(Event::Nudge(forward)),
            Move::Chosen(at) => self.events.push(Event::Chosen(at)),
            Move::LeaveUp => return Pressed::LeavesUp,
            Move::Back => return Pressed::LeavesBack,
        }
        Pressed::Taken
    }
}
