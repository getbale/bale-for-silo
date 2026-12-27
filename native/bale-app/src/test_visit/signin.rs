//! The drawn page of sign-in, and of New and Edit profile, which look like it.

use ui::input::Action;
use ui::settings::{Choice, ChoiceMove};
use ui::settings_content::ChoiceData;
use ui::signin::{Column, Move};
use ui::signin_content::{Content, Event, Item};

use super::{Library, Screen, Visit};
use crate::page::Page;
use crate::profile_editor_page::Draw;

#[derive(Default)]
pub struct SignInScreen {
    /// None: nothing was drawn yet.
    pub content: Option<Content>,
    column: Column,
    /// Each focus row's item.
    items: Vec<usize>,
    pub choice: Option<ChoiceData>,
    choice_at: usize,
    /// How often the page drew or put focus somewhere: the drawn page tells its focus each time.
    told: usize,
}

fn controls(item: &Item) -> usize {
    match item {
        Item::Field { button, .. } => 1 + usize::from(button.is_some()),
        Item::Row { .. } => 1,
        Item::Buttons(buttons) => buttons.len(),
        Item::Pills(pills) => pills.len(),
        _ => 0,
    }
}

impl SignInScreen {
    pub fn content(&self) -> &Content {
        self.content.as_ref().expect("the page is drawn")
    }

    /// What stands on the row with this name.
    pub fn value(&self, row: &str) -> &str {
        let mut items = self.content().items.iter();
        let value = items.find_map(|placed| match &placed.item {
            Item::Row { name, value, .. } if name == row => Some(value),
            _ => None,
        });
        value.expect(row)
    }

    /// The buttons, and whether each can act.
    pub fn buttons(&self) -> Vec<(&str, bool)> {
        let items = self.content().items.iter();
        let buttons = items.flat_map(|placed| match &placed.item {
            Item::Buttons(buttons) => &buttons[..],
            _ => &[],
        });
        buttons
            .map(|button| (button.label.as_str(), button.ready))
            .collect()
    }

    /// The options of the open choices, and which of them are checked.
    pub fn options(&self) -> (Vec<&str>, Vec<&str>) {
        let choice = self.choice.as_ref().expect("choices are open");
        let options: Vec<_> = choice.options.iter().map(String::as_str).collect();
        let checked = (0..options.len()).filter(|index| choice.checked(*index));
        let checked = checked.map(|index| options[index]).collect();
        (options, checked)
    }

    /// The name of what has focus.
    pub fn focused(&self) -> String {
        let (item, index) = self.at();
        match self.content().items.get(item).map(|placed| &placed.item) {
            None => self.content().side.as_ref().unwrap().button.clone(),
            Some(Item::Field { name, button, .. }) => match (index, button) {
                (1, Some(button)) => button.name.clone(),
                _ => name.clone(),
            },
            Some(Item::Pills(pills)) => pills[index].label.clone(),
            Some(Item::Row { name, value, .. }) => format!("{name}, {value}"),
            Some(Item::Buttons(buttons)) => buttons[index].label.clone(),
            Some(other) => panic!("focus on {other:?}"),
        }
    }

    fn at(&self) -> (usize, usize) {
        let (row, index) = self.column.at();
        let side = self.content().items.len();
        (self.items.get(row).copied().unwrap_or(side), index)
    }

    fn place(&self, name: &str) -> (usize, usize) {
        for (item, placed) in self.content().items.iter().enumerate() {
            match &placed.item {
                Item::Field {
                    button: Some(button),
                    ..
                } if button.name == name => return (item, 1),
                Item::Pills(pills) => {
                    if let Some(index) = pills.iter().position(|pill| pill.label == name) {
                        return (item, index);
                    }
                }
                Item::Field { name: own, .. } | Item::Row { name: own, .. } if own == name => {
                    return (item, 0);
                }
                Item::Buttons(buttons) => {
                    if let Some(index) = buttons.iter().position(|button| button.label == name) {
                        return (item, index);
                    }
                }
                _ => {}
            }
        }
        let side = self.content().side.as_ref();
        assert_eq!(side.map(|side| side.button.as_str()), Some(name));
        (self.content().items.len(), 0)
    }

    fn put_focus(&mut self, (item, index): (usize, usize)) {
        let row = self.items.iter().position(|own| *own == item);
        assert!(self.column.focus(row.unwrap_or(self.items.len()), index));
    }

    fn set(&mut self, content: Content) {
        let before = self
            .content
            .is_some()
            .then(|| (self.at(), self.focus_name()));
        let rows: Vec<_> = content
            .items
            .iter()
            .enumerate()
            .filter_map(|(k, placed)| {
                let count = controls(&placed.item);
                (count > 0).then_some((k, count, placed.entry))
            })
            .collect();
        self.items = rows.iter().map(|(k, ..)| *k).collect();
        self.column.set(rows.iter().map(|row| row.1).collect());
        self.column
            .set_entries(rows.iter().map(|row| row.2).collect());
        self.column.set_side(content.side.is_some());
        self.content = Some(content);
        // A value that changed in place is said again.
        if before != Some((self.at(), self.focus_name())) {
            self.told += 1;
        }
    }

    fn focus_name(&self) -> String {
        match &self.choice {
            Some(choice) => {
                let name = &choice.options[self.choice_at];
                match choice.checked(self.choice_at) {
                    true => format!("{name}, Selected"),
                    false => name.clone(),
                }
            }
            None => self.focused(),
        }
    }
}

impl<P: Page<Drawn = Event, Draw = Draw>, L: Library> Visit<P, SignInScreen, L> {
    /// Moves to the control with this name: a field, a row or a button.
    pub fn go_to(&mut self, name: &str) {
        let place = self.screen.place(name);
        if place != self.screen.at() {
            self.screen.put_focus(place);
            self.tell_focus();
        }
    }

    pub fn press(&mut self, name: &str) {
        self.go_to(name);
        let (item, index) = self.screen.at();
        self.drawn(Event::Chosen(item, index));
    }

    /// Moves focus as a key does; false: the key leaves what is drawn.
    pub fn go(&mut self, key: Action) -> bool {
        if let Some(choice) = &self.screen.choice {
            let mut focus = Choice::new(choice.options.len(), Some(self.screen.choice_at));
            let moved = focus.apply(key);
            self.screen.choice_at = focus.index;
            if moved == ChoiceMove::Moved {
                self.tell_focus();
            }
            return moved != ChoiceMove::Closed;
        }
        let moved = self.screen.column.apply(key);
        if moved == Move::Moved {
            self.tell_focus();
        }
        moved != Move::LeaveUp && moved != Move::Back
    }

    /// Chooses this one of the open choices.
    pub fn pick(&mut self, option: &str) {
        let (options, _) = self.screen.options();
        let index = options.iter().position(|own| *own == option);
        self.screen.choice_at = index.expect(option);
        self.tell_focus();
        self.drawn(Event::ChoiceChosen(self.screen.choice_at));
    }
}

impl Screen for SignInScreen {
    type Draw = Draw;
    type Told = Event;
    type Focus = usize;

    fn new() -> Self {
        Self::default()
    }

    fn draw(&mut self, draw: Draw) {
        match draw {
            Draw::Content(content) => {
                if self.content.as_ref() != Some(&*content) {
                    self.set(*content);
                }
                return;
            }
            Draw::Focus { item, index } => self.put_focus((item, index)),
            Draw::OpenChoice(data) => {
                self.choice_at = Choice::new(data.options.len(), data.selected).index;
                self.choice = Some(data);
            }
            Draw::Check(checks) => self.choice.as_mut().unwrap().checks = Some(checks),
            Draw::CloseChoice => assert!(self.choice.take().is_some()),
        }
        self.told += 1;
    }

    fn focus(&self) -> usize {
        self.told
    }

    fn focus_told(&self) -> Option<Event> {
        self.content.as_ref()?;
        let name = self.focus_name();
        if self.choice.is_some() {
            return Some(Event::ChoiceFocus(self.choice_at, name));
        }
        let (item, index) = self.at();
        Some(Event::Focus(item, index, name))
    }
}
