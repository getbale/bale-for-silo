//! The drawn Settings, with the focus model it has on the screen.

use ui::input::Action;
use ui::settings::{Choice, ChoiceMove, Move, Settings};
use ui::settings_content::{AccentData, ChoiceData, Content, Event, Line, Row};

use super::{Library, Screen, Visit};
use crate::page::Page;
use crate::settings_page::Draw;

/// The accent chooser: the place in its strip, and in the panel behind Custom while that is open.
pub struct Chooser {
    pub data: AccentData,
    strip: usize,
    custom: Option<usize>,
}

pub struct SettingsScreen {
    pub content: Content,
    model: Settings,
    pub choice: Option<(ChoiceData, Choice)>,
    pub accent: Option<Chooser>,
    /// How often the content was drawn, and how often the page moved focus itself.
    pub drawings: usize,
    pub moves: usize,
}

impl<P: Page<Drawn = Event, Draw = Draw>, L: Library> Visit<P, SettingsScreen, L> {
    pub fn key(&mut self, action: Action) -> Move {
        if action == Action::Back && self.page.takes_back() {
            assert!(self.take(|page| page.key_beside(action)));
            return Move::Nothing;
        }
        if self.screen.accent.is_some() {
            self.accent_key(action);
            return Move::Nothing;
        }
        if let Some((_, choice)) = &mut self.screen.choice {
            let event = match choice.apply(action) {
                ChoiceMove::Moved => return self.moved(),
                ChoiceMove::Nothing => return Move::Nothing,
                ChoiceMove::Chosen(index) => Event::Chosen { index },
                ChoiceMove::Closed => Event::ChoiceClosed,
            };
            self.screen.choice = None;
            self.tell_focus();
            self.drawn(event);
            return Move::Nothing;
        }
        let moved = self.screen.model.apply(action);
        match moved {
            Move::Moved => self.moved(),
            Move::Selected { category, row } => {
                self.drawn(Event::Select { category, row });
                moved
            }
            Move::SelectedCategory(category) => {
                self.drawn(Event::SelectCategory { category });
                moved
            }
            other => other,
        }
    }

    fn moved(&mut self) -> Move {
        self.tell_focus();
        Move::Moved
    }

    /// Select, Left, Right and Back: Up and Down change the shade in the panel behind Custom.
    fn accent_key(&mut self, action: Action) {
        let chooser = self.screen.accent.as_mut().unwrap();
        let last = chooser.data.swatches.len() - 1;
        let event = match (action, chooser.custom) {
            (Action::Left, None) if chooser.strip > 0 => {
                chooser.strip -= 1;
                None
            }
            (Action::Right, None) if chooser.strip < last => {
                chooser.strip += 1;
                None
            }
            (Action::Select, None) if chooser.strip == last => {
                chooser.custom = Some(chooser.data.custom_focus);
                None
            }
            (Action::Down, Some(index)) => {
                chooser.custom = Some(index + 1);
                None
            }
            (Action::Back, Some(_)) => {
                chooser.custom = None;
                None
            }
            (Action::Select, None) => Some(Event::AccentChosen {
                index: chooser.strip,
            }),
            (Action::Select, Some(index)) => Some(Event::AccentCustom { index }),
            (Action::Back, None) => Some(Event::AccentClosed),
            _ => panic!("{action:?} does nothing here"),
        };
        if event.is_some() {
            self.screen.accent = None;
        }
        self.tell_focus();
        if let Some(event) = event {
            self.drawn(event);
        }
    }

    /// The viewer goes to this row by the directions, from wherever focus is on the page.
    pub fn go_to(&mut self, category: &str, row: &str) {
        let index = self.screen.rows(category);
        let index = index.iter().position(|shown| shown.label == row);
        let index = index.expect(row);
        if self.screen.content.single {
            self.go(index, |screen| screen.model.row().unwrap());
            return;
        }
        if self.screen.model.row().is_some() {
            self.key(Action::Left);
        }
        let mut categories = self.screen.content.categories.iter();
        let category = categories.position(|shown| shown.label == category);
        self.go(category.unwrap(), |screen| screen.model.category());
        assert_eq!(self.key(Action::Right), Move::Moved);
        self.go(index, |screen| screen.model.row().unwrap());
    }

    fn go(&mut self, to: usize, at: impl Fn(&SettingsScreen) -> usize) {
        while at(&self.screen) != to {
            let direction = if at(&self.screen) < to {
                Action::Down
            } else {
                Action::Up
            };
            assert_eq!(self.key(direction), Move::Moved);
        }
    }

    /// Goes to a row and chooses it.
    pub fn select(&mut self, category: &str, row: &str) {
        self.go_to(category, row);
        self.key(Action::Select);
    }

    /// Goes to an option of the open panel and chooses it.
    pub fn choose_option(&mut self, name: &str) {
        let (data, _) = self.screen.choice.as_ref().expect("a panel is open");
        let index = data.options.iter().position(|option| option == name);
        self.go(index.expect(name), |screen| {
            screen.choice.as_ref().unwrap().1.index
        });
        self.key(Action::Select);
    }

    /// What a screen reader said last.
    pub fn on(&self) -> &str {
        &self.said.last().expect("something was said").1
    }
}

impl SettingsScreen {
    pub fn rows(&self, category: &str) -> Vec<&Row> {
        let rows = self
            .category(category)
            .iter()
            .filter_map(|line| match line {
                Line::Row(row) => Some(row),
                _ => None,
            });
        rows.collect()
    }

    pub fn row(&self, category: &str, label: &str) -> &Row {
        let rows = self.rows(category).into_iter();
        let mut rows = rows.filter(|row| row.label == label);
        rows.next().expect(label)
    }

    fn category(&self, label: &str) -> &[Line] {
        let mut categories = self.content.categories.iter();
        let category = categories.find(|category| category.label == label);
        &category.expect(label).lines
    }

    /// The lines of a category: "# A HEADER", "A row: its value", "> a result".
    pub fn lines(&self, category: &str) -> Vec<String> {
        let lines = self.category(category).iter().map(|line| match line {
            Line::Header(title) => format!("# {title}"),
            Line::Result(text) => format!("> {text}"),
            Line::Sample(text, _) => format!("~ {text}"),
            Line::Row(row) => row_text(row),
        });
        lines.collect()
    }

    /// The results alone, without their mark.
    pub fn results(&self, category: &str) -> Vec<String> {
        let lines = self.lines(category).into_iter();
        let results = lines.filter_map(|line| line.strip_prefix("> ").map(str::to_owned));
        results.collect()
    }

    /// The category with focus, and the row in it.
    pub fn place(&self) -> (usize, Option<usize>) {
        (self.model.category(), self.model.row())
    }

    fn name(&self) -> Option<String> {
        if let Some(chooser) = &self.accent {
            let data = &chooser.data;
            return Some(match chooser.custom {
                Some(index) => data.custom[index].1.clone(),
                None => data.swatches[chooser.strip].1.clone(),
            });
        }
        if let Some((data, choice)) = &self.choice {
            return Some(data.options[choice.index].clone());
        }
        let category = self.content.categories.get(self.model.category())?;
        let Some(row) = self.model.row() else {
            return Some(category.label.clone());
        };
        let row = self.rows(&category.label)[row];
        Some(match row.value.as_str() {
            "" => row.label.clone(),
            value => format!("{}, {value}", row.label),
        })
    }
}

fn row_text(row: &Row) -> String {
    let marks = [
        (row.chevron, " ›"),
        (row.destructive, " !"),
        (row.locked, " (locked)"),
    ];
    let marks = marks.into_iter().filter(|(shows, _)| *shows);
    let marks: String = marks.map(|(_, mark)| mark).collect();
    format!("{}: {}{marks}", row.label, row.value)
}

impl Screen for SettingsScreen {
    type Draw = Draw;
    type Told = Event;
    /// The place, and what a screen reader says of it: another value is told as well.
    type Focus = ((usize, Option<usize>), Option<String>);

    fn new() -> Self {
        Self {
            content: Content::default(),
            model: Settings::default(),
            choice: None,
            accent: None,
            drawings: 0,
            moves: 0,
        }
    }

    fn draw(&mut self, draw: Draw) {
        match draw {
            Draw::Content(content) => {
                assert_ne!(content, self.content, "drawn again for nothing");
                let rows = content.categories.iter().map(|category| {
                    let rows = category.lines.iter();
                    rows.filter(|line| matches!(line, Line::Row(_))).count()
                });
                self.model.set_rows(rows.collect());
                self.model.set_single(content.single);
                self.model.set_up_leaves(content.accounts);
                for (index, category) in content.categories.iter().enumerate() {
                    let rows = category.lines.iter().filter_map(|line| match line {
                        Line::Row(row) => Some(row),
                        _ => None,
                    });
                    let is_open = |row: &Row| row.account.as_ref().is_some_and(|it| it.current);
                    if let Some(open) = rows.into_iter().position(is_open) {
                        self.model.entry(index, open);
                    }
                }
                self.content = content;
                self.drawings += 1;
            }
            Draw::Focus { category, row } => {
                assert!(self.model.focus(category, row), "no {category}/{row:?}");
                self.moves += 1;
            }
            Draw::Choices(data) => {
                let choice = Choice::new(data.options.len(), data.selected);
                self.choice = Some((data, choice));
            }
            Draw::Accent(data) => {
                self.accent = Some(Chooser {
                    strip: data.selected,
                    custom: None,
                    data,
                });
            }
        }
    }

    fn focus(&self) -> Self::Focus {
        (self.place(), self.name())
    }

    fn focus_told(&self) -> Option<Event> {
        let name = self.name()?;
        if self.accent.is_some() {
            return Some(Event::AccentFocus { name });
        }
        if let Some((_, choice)) = &self.choice {
            let index = choice.index;
            return Some(Event::ChoiceFocus { index, name });
        }
        Some(match self.place() {
            (index, None) => Event::CategoryFocus { index, name },
            (category, Some(row)) => Event::RowFocus {
                category,
                row,
                name,
            },
        })
    }
}
