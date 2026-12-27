//! The drawn Who's watching.

use ui::input::Action;
use ui::profiles::{At, Move, Picker};
use ui::profiles_content::{Content, Event};

use super::{Library, Screen, Visit};
use crate::page::Page;
use crate::profiles_page::Draw;

#[derive(Default)]
pub struct ProfilesScreen {
    /// None: nothing was drawn yet.
    pub content: Option<Content>,
    picker: Picker,
    /// How often the page drew or put focus somewhere: the drawn page tells its focus each time.
    told: usize,
}

impl ProfilesScreen {
    pub fn content(&self) -> &Content {
        self.content.as_ref().expect("the page is drawn")
    }

    /// The names under the pictures.
    pub fn tiles(&self) -> Vec<&str> {
        let tiles = self.content().tiles.iter();
        tiles.map(|tile| tile.name.as_str()).collect()
    }

    pub fn buttons(&self) -> Vec<&str> {
        let buttons = self.content().buttons.iter();
        buttons.map(|button| button.label.as_str()).collect()
    }

    /// The name of what has focus.
    pub fn focused(&self) -> &str {
        match self.picker.at() {
            At::Tile(tile) => &self.content().tiles[tile].name,
            At::Button(button) => &self.content().buttons[button].label,
        }
    }
}

impl<P: Page<Drawn = Event, Draw = Draw>, L: Library> Visit<P, ProfilesScreen, L> {
    /// Presses the tile or the button with this name.
    pub fn press(&mut self, name: &str) {
        let tile = self.screen.tiles().iter().position(|tile| *tile == name);
        let at = match tile {
            Some(tile) => At::Tile(tile),
            None => {
                let buttons = self.screen.buttons();
                let button = buttons.iter().position(|button| *button == name);
                At::Button(button.expect(name))
            }
        };
        assert!(self.screen.picker.focus(at));
        self.tell_focus();
        self.drawn(Event::Chosen(at));
    }

    /// Moves focus as a key does; false: the key leaves what is drawn.
    pub fn go(&mut self, key: Action) -> bool {
        let moved = self.screen.picker.apply(key);
        if moved == Move::Moved {
            self.tell_focus();
        }
        moved != Move::LeaveUp && moved != Move::Back
    }
}

impl Screen for ProfilesScreen {
    type Draw = Draw;
    type Told = Event;
    type Focus = (At, usize);

    fn new() -> Self {
        Self::default()
    }

    fn draw(&mut self, draw: Draw) {
        match draw {
            Draw::Content(content) => {
                if self.content.as_ref() == Some(&content) {
                    return;
                }
                self.picker.set(content.tiles.len(), content.buttons.len());
                self.content = Some(content);
            }
            Draw::Focus(tile) => assert!(self.picker.focus(At::Tile(tile))),
            Draw::FocusButton { button, tile } => {
                self.picker.remember_tile(tile.unwrap_or(usize::MAX));
                assert!(self.picker.focus(At::Button(button)));
            }
        }
        self.told += 1;
    }

    fn focus(&self) -> (At, usize) {
        (self.picker.at(), self.told)
    }

    fn focus_told(&self) -> Option<Event> {
        let content = self.content.as_ref()?;
        let at = self.picker.at();
        let name = match at {
            At::Tile(tile) => &content.tiles.get(tile)?.spoken,
            At::Button(button) => &content.buttons.get(button)?.label,
        };
        Some(Event::Focus(at, name.clone()))
    }
}
