//! What a screen reader finds in the window. It can't see what Rust draws, so the pages, the shell's bar, what is open over them
//! and the player say what they show by name, and what has the focus. It finds one of them at a time: the one with the focus.
//!
//! This listens to what the window asks of its host, so nobody has to tell it anything besides: [`Reading::window_asks`],
//! [`Reading::layer_tells`] and [`Reading::player_asks`].

use std::borrow::Cow;

use ui::access::{Frame, InRow, Node, ROOT, Role, Tree};

use crate::host::{BarItem, BarItemKind, Request};
use crate::overlays::host::Tell;
use crate::player_host;
use crate::window::host::{Ask, Holder};

#[cfg(test)]
mod tests;

/// Who has the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Page,
    /// The shell's bar, with its menus.
    Bar,
    /// What is open over the pages or the player.
    Layer,
    /// The player's page itself, with nothing on it to choose: a film that plays, or an error with its Retry.
    Player,
    /// The player's controls.
    Controls,
}

/// The highest number of something in a part.
const LAST: u32 = 0x00FF_FFFF;

impl Part {
    /// The number of something in it, which stays the same for the same thing.
    fn id(self, number: u32) -> u32 {
        (self as u32 + 1) << 24 | number.min(LAST)
    }
}

#[derive(Debug, Default)]
pub struct Reading {
    page: Items,
    layer: Items,
    controls: Items,
    bar: Bar,
    /// The number of the page on screen.
    page_id: Option<u64>,
    /// What the player's page is called: an error's text.
    player_name: String,
    has_player: bool,
    is_in_controls: bool,
    is_layer_open: bool,
    is_in_bar: bool,
}

/// A list of things that are named, and what has the focus in it.
#[derive(Debug, Default)]
struct Items {
    title: String,
    list: Vec<Named>,
    /// How many of the list there are, if more of them can come.
    total: Option<usize>,
    /// What isn't in the list and had the focus last, such as Retry. It keeps its number while everything is drawn anew.
    other: Other,
    focused: Focused,
    numbers: Numbers,
}

/// Something with a number of its own: a screen reader says nothing when the focus goes to the number that had it.
#[derive(Debug, Default)]
struct Named {
    number: u32,
    name: String,
}

/// Gives each thing of a part its number. This one was the last.
#[derive(Clone, Copy, Debug, Default)]
struct Numbers(u32);

impl Numbers {
    fn next(&mut self) -> u32 {
        self.0 = self.0 % LAST + 1;
        self.0
    }
}

#[derive(Debug, Default)]
struct Other {
    /// Where on the page it is, if the page says so: two can have one name.
    place: Option<usize>,
    /// Of a card.
    in_row: Option<InRow>,
    named: Named,
}

#[derive(Debug, Default)]
enum Focused {
    #[default]
    Nothing,
    /// One of the list.
    Item(usize),
    /// [`Items::other`].
    Other,
    Field(Field),
}

#[derive(Debug)]
struct Field {
    named: Named,
    /// Empty for a password.
    text: String,
    is_password: bool,
    takes_text: bool,
}

#[derive(Debug, Default)]
struct Bar {
    /// Each with its number.
    items: Vec<(u32, BarItem)>,
    focused: Option<usize>,
    numbers: Numbers,
}

impl Reading {
    // ---- What it listens to

    pub fn window_asks(&mut self, ask: &Ask) {
        match ask {
            Ask::Attach { page, kind } if *kind != "shell" => {
                self.page.clear();
                self.page_id = Some(*page);
            }
            Ask::Closed { page } if self.page_id == Some(*page) => {
                self.page.clear();
                self.page_id = None;
            }
            Ask::Request {
                page,
                is_on_screen: true,
                is_current,
                request,
            } => match request {
                Request::BarItems { items, focused } if *is_current => {
                    self.bar.set(items);
                    self.bar.focused = *focused;
                }
                request if self.page_id == Some(*page) => self.page.hear(request),
                _ => {}
            },
            Ask::Reads { whose } => {
                let is_in_bar = *whose == Holder::Bar;
                if self.is_in_bar && !is_in_bar {
                    self.bar.focused = None;
                }
                self.is_in_bar = is_in_bar;
            }
            Ask::PlayerComes => {
                self.has_player = true;
                self.is_in_controls = false;
                self.controls.clear();
                self.player_name.clear();
            }
            Ask::PlayerLeaves => self.has_player = false,
            _ => {}
        }
    }

    pub fn layer_tells(&mut self, tell: &Tell) {
        match tell {
            Tell::TakeFocus { name } => {
                self.layer.title.clone_from(name);
                self.is_layer_open = true;
            }
            Tell::GiveFocusBack => self.is_layer_open = false,
            Tell::Closed => {
                self.is_layer_open = false;
                self.layer.clear();
            }
            Tell::Focused { index, name } => self.layer.focus_other(Some(*index), name, None),
            Tell::Look | Tell::Announce { .. } => {}
        }
    }

    pub fn player_asks(&mut self, ask: &player_host::Ask) {
        use player_host::Ask;
        match ask {
            Ask::Announce { name } => self.controls.focus_other(None, name, None),
            Ask::CloseLayer => self.controls.clear(),
            Ask::NamePage { name } => (*name).clone_into(&mut self.player_name),
            Ask::FocusHost => self.is_in_controls = true,
            Ask::FocusPage | Ask::ShowHost { is_shown: false } => self.is_in_controls = false,
            _ => {}
        }
    }

    // ---- What it says

    /// The number of the page on screen, which a text for its field goes to.
    pub fn page(&self) -> Option<u64> {
        self.page_id
    }

    pub fn part(&self) -> Part {
        if self.is_layer_open {
            Part::Layer
        } else if self.has_player && self.is_in_controls {
            Part::Controls
        } else if self.has_player {
            Part::Player
        } else if self.is_in_bar {
            Part::Bar
        } else {
            Part::Page
        }
    }

    /// What has the focus is called; empty when nothing has it, or nothing that has a name.
    pub fn focused_name(&self) -> &str {
        match self.part() {
            Part::Bar => self
                .bar
                .focused()
                .map_or("", |(_, item)| item.name.as_str()),
            Part::Player => &self.player_name,
            _ => self.items().map_or("", Items::focused_name),
        }
    }

    /// Everything that it finds now, the focus with it. Nothing has a place on the screen: only the names count.
    pub fn tree(&self) -> Tree {
        let part = self.part();
        let (role, title) = match part {
            Part::Bar => (Role::Bar, "Top bar"),
            Part::Player => (Role::Page, self.player_name.as_str()),
            Part::Controls => (Role::List, "Player controls"),
            Part::Page => (Role::List, self.page.title()),
            Part::Layer => (Role::List, self.layer.title()),
        };
        let mut tree = Tree::default();
        tree.add(0, ROOT, role, title, Frame::default());
        let focus = if part == Part::Bar {
            self.bar.add_to(&mut tree);
            self.bar.focused().map(|(number, _)| *number)
        } else {
            self.items().and_then(|items| items.add_to(&mut tree, part))
        };
        tree.focus = focus.map_or(ROOT, |number| part.id(number));
        tree
    }

    fn items(&self) -> Option<&Items> {
        match self.part() {
            Part::Page => Some(&self.page),
            Part::Layer => Some(&self.layer),
            Part::Controls => Some(&self.controls),
            Part::Bar | Part::Player => None,
        }
    }
}

impl Items {
    /// Other things come: no number is given again.
    fn clear(&mut self) {
        *self = Self {
            numbers: self.numbers,
            ..Self::default()
        };
    }

    fn named(&mut self, name: &str) -> Named {
        Named {
            number: self.numbers.next(),
            name: name.to_owned(),
        }
    }

    fn hear(&mut self, request: &Request) {
        match request {
            Request::Page { title } => self.title.clone_from(title),
            Request::Names {
                names,
                append,
                total,
            } => {
                self.total = *total;
                if !append {
                    self.list.clear();
                    // A field isn't one of the list: it stays where the viewer types while its results come.
                    if !matches!(self.focused, Focused::Field(_)) {
                        self.focused = Focused::Nothing;
                    }
                }
                for name in names {
                    let named = self.named(name);
                    self.list.push(named);
                }
            }
            Request::Focused { index, name } => match *index {
                Some(index) if index < self.list.len() => self.focus_item(index, name),
                place => self.focus_other(place, name, None),
            },
            Request::FocusedCard {
                place,
                name,
                in_row,
            } => self.focus_other(Some(*place), name, Some(in_row)),
            Request::FocusedField {
                name,
                text,
                is_password,
                takes_text,
            } => {
                let named = match std::mem::take(&mut self.focused) {
                    Focused::Field(field) if field.named.name == *name => field.named,
                    _ => self.named(name),
                };
                self.focused = Focused::Field(Field {
                    named,
                    text: if *is_password {
                        String::new()
                    } else {
                        text.clone()
                    },
                    is_password: *is_password,
                    takes_text: *takes_text,
                });
            }
            _ => {}
        }
    }

    /// It may have another name with the focus, which is heard as something else.
    fn focus_item(&mut self, index: usize, name: &str) {
        if self.list[index].name != name {
            self.list[index] = self.named(name);
        }
        self.focused = Focused::Item(index);
    }

    fn focus_other(&mut self, place: Option<usize>, name: &str, in_row: Option<&InRow>) {
        let before = self.other.in_row.as_ref().map(|before| &before.row);
        let is_in_another = before != in_row.map(|in_row| &in_row.row);
        if is_in_another || self.other.place != place || self.other.named.name != name {
            self.other.named = self.named(name);
        }
        self.other.place = place;
        // Cards can have come to its row since.
        self.other.in_row = in_row.cloned();
        self.focused = Focused::Other;
    }

    /// The row of the card with the focus, while it has one.
    fn row(&self) -> Option<&InRow> {
        match self.focused {
            Focused::Other => self.other.in_row.as_ref(),
            _ => None,
        }
    }

    /// What all of it is called: the row that the focus is in, or else the page. A screen reader says it when it changes.
    fn title(&self) -> &str {
        let row = self.row().map(|in_row| in_row.row.as_str());
        row.filter(|row| !row.is_empty()).unwrap_or(&self.title)
    }

    fn focused(&self) -> Option<&Named> {
        match &self.focused {
            Focused::Nothing => None,
            Focused::Item(index) => self.list.get(*index),
            Focused::Other => Some(&self.other.named),
            Focused::Field(field) => Some(&field.named),
        }
    }

    fn focused_name(&self) -> &str {
        self.focused().map_or("", |named| named.name.as_str())
    }

    /// Adds what is in it, and gives the number of what has the focus.
    fn add_to(&self, tree: &mut Tree, part: Part) -> Option<u32> {
        let mut add = |role, Named { number, name }: &Named, place| {
            tree.nodes.push(Node {
                place,
                ..Node::new(ROOT, part.id(*number), role, name)
            });
        };
        let count = self.total.unwrap_or_default().max(self.list.len());
        for (index, named) in self.list.iter().enumerate() {
            add(Role::Item, named, Some((index + 1, count)));
        }
        match &self.focused {
            Focused::Nothing | Focused::Item(_) => {}
            Focused::Other => {
                let place = self.row().map(|at| (at.index + 1, at.count));
                let role = if place.is_some() {
                    Role::Item
                } else {
                    Role::Button
                };
                add(role, &self.other.named, place);
            }
            Focused::Field(field) => tree.nodes.push(Node {
                value: field.text.clone(),
                password: field.is_password,
                read_only: !field.takes_text,
                ..Node::new(
                    ROOT,
                    part.id(field.named.number),
                    Role::Edit,
                    &field.named.name,
                )
            }),
        }
        self.focused().map(|named| named.number)
    }
}

impl Bar {
    /// What was in the same place before keeps its number. A menu's columns take each other's place.
    fn set(&mut self, items: &[BarItem]) {
        let mut before = std::mem::take(&mut self.items).into_iter();
        let is_same = |old: &BarItem, new: &BarItem| old.kind == new.kind && old.name == new.name;
        self.items.extend(items.iter().map(|item| {
            let known = before.next().filter(|(_, old)| is_same(old, item));
            let number = known.map_or_else(|| self.numbers.next(), |(number, _)| number);
            (number, item.clone())
        }));
    }

    fn focused(&self) -> Option<&(u32, BarItem)> {
        self.items.get(self.focused?)
    }

    fn add_to(&self, tree: &mut Tree) {
        for (number, item) in &self.items {
            let role = match item.kind {
                BarItemKind::Tab => Role::Tab,
                BarItemKind::Avatar => Role::Button,
                BarItemKind::Row => Role::MenuRow,
            };
            tree.nodes.push(Node {
                selected: item.selected && item.kind == BarItemKind::Tab,
                ..Node::new(ROOT, Part::Bar.id(*number), role, &item.name)
            });
        }
    }
}

/// The names in one line each, for the debug server: the one with the focus has a star, and its place.
pub fn lines(tree: &Tree) -> Vec<String> {
    tree.nodes
        .iter()
        .map(|node| {
            let has_focus = node.id == tree.focus;
            let mark = if has_focus { '*' } else { ' ' };
            let place = node.place.filter(|_| has_focus);
            let place = place.map_or_else(String::new, |(at, of)| format!(" {at} of {of}"));
            let text = match (node.role, node.password) {
                (Role::Edit, true) => Cow::Borrowed(" (a password)"),
                (Role::Edit, false) => Cow::Owned(format!(" = \"{}\"", node.value)),
                _ => Cow::Borrowed(""),
            };
            let selected = if node.selected { " (selected)" } else { "" };
            format!(
                "{mark} {:?} \"{}\"{text}{selected}{place}",
                node.role, node.name
            )
        })
        .collect()
}
