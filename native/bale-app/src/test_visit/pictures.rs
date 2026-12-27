//! The drawn Choose a picture.

use ui::avatars::{At, Chooser, Move};
use ui::avatars_content::{Content, Event};
use ui::input::Action;

use super::{Library, Screen, Visit};
use crate::page::Page;
use crate::profile_picture_page::Draw;

#[derive(Default)]
pub struct PicturesScreen {
    /// None: nothing was drawn yet.
    pub content: Option<Content>,
    chooser: Chooser,
    /// How often the page drew or put focus somewhere: the drawn page tells its focus each time.
    told: usize,
}

impl PicturesScreen {
    pub fn content(&self) -> &Content {
        self.content.as_ref().expect("the page is drawn")
    }

    pub fn at(&self) -> At {
        self.chooser.at()
    }

    /// The styles, and Shuffle if it is there.
    pub fn pills(&self) -> Vec<&str> {
        let content = self.content();
        let styles = content.pills.iter().map(|pill| pill.label.as_str());
        styles.chain(content.shuffle.as_deref()).collect()
    }

    pub fn style(&self) -> &str {
        let mut active = self.content().pills.iter().filter(|pill| pill.active);
        let style = active.next().expect("a style is active");
        assert!(active.next().is_none());
        &style.label
    }

    /// The current picture.
    pub fn current(&self) -> Option<usize> {
        let mut pictures = self.content().pictures.iter();
        pictures.position(|picture| picture.current)
    }
}

impl<P: Page<Drawn = Event, Draw = Draw>, L: Library> Visit<P, PicturesScreen, L> {
    pub fn press_at(&mut self, at: At) {
        if self.screen.at() != at {
            assert!(self.screen.chooser.focus(at));
            self.tell_focus();
        }
        self.drawn(Event::Chosen(at));
    }

    /// Presses the style with this name, or Shuffle.
    pub fn press_pill(&mut self, name: &str) {
        let pills = self.screen.pills();
        let pill = pills.iter().position(|pill| *pill == name);
        self.press_at(At::Pill(pill.expect(name)));
    }

    /// Moves focus as a key does; false: the key leaves what is drawn.
    pub fn go(&mut self, key: Action) -> bool {
        let moved = self.screen.chooser.apply(key);
        if moved == Move::Moved {
            self.tell_focus();
        }
        moved != Move::LeaveUp && moved != Move::Back
    }
}

impl Screen for PicturesScreen {
    type Draw = Draw;
    type Told = Event;
    type Focus = usize;

    fn new() -> Self {
        Self::default()
    }

    fn draw(&mut self, draw: Draw) {
        match draw {
            Draw::Content(content) => {
                if self.content.as_ref() == Some(&*content) {
                    return;
                }
                let pills = content.pills.len() + usize::from(content.shuffle.is_some());
                let active = content.pills.iter().position(|pill| pill.active);
                let pictures = content.pictures.len();
                self.chooser.set(pills, pictures, active.unwrap_or(0));
                self.content = Some(*content);
            }
            Draw::Focus { at, picture } => {
                self.chooser.remember_picture(picture);
                assert!(self.chooser.focus(at));
            }
        }
        self.told += 1;
    }

    fn focus(&self) -> usize {
        self.told
    }

    fn focus_told(&self) -> Option<Event> {
        let content = self.content.as_ref()?;
        let at = self.at();
        let name = match at {
            At::Pill(pill) => self.pills()[pill].to_owned(),
            At::Picture(picture) => content.pictures[picture].name.clone(),
        };
        Some(Event::Focus(at, name))
    }
}
