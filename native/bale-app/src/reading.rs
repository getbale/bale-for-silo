//! What a screen reader finds in the window. It can't see what Rust draws, so the pages, the shell's bar, what is open over them
//! and the player say what they show by name, and what has the focus. It finds one of them at a time: the one with the focus.
//!
//! This listens to what the window asks of its host, so nobody has to tell it anything besides: [`Reading::window_asks`],
//! [`Reading::layer_tells`] and [`Reading::player_asks`].

use std::borrow::Cow;

use ui::access::{Frame, Node, ROOT, Role, Tree};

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

/// Something with the focus that isn't in the list, such as Retry, and a text field.
const OTHER: u32 = 0x00FF_FFFE;
const FIELD: u32 = 0x00FF_FFFF;

impl Part {
    /// The number of something in it, which stays the same for the same thing.
    fn id(self, place: u32) -> u32 {
        (self as u32 + 1) << 24 | place.min(FIELD)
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
    names: Vec<String>,
    focused: Focused,
}

#[derive(Debug, Default)]
enum Focused {
    #[default]
    Nothing,
    /// One of the list.
    Item(usize),
    Other(String),
    Field(Field),
}

#[derive(Debug)]
struct Field {
    name: String,
    /// Empty for a password.
    text: String,
    is_password: bool,
    takes_text: bool,
}

#[derive(Debug, Default)]
struct Bar {
    items: Vec<BarItem>,
    focused: Option<usize>,
}

impl Reading {
    // ---- What it listens to

    pub fn window_asks(&mut self, ask: &Ask) {
        match ask {
            Ask::Attach { page, kind } if *kind != "shell" => {
                self.page = Items::default();
                self.page_id = Some(*page);
            }
            Ask::Closed { page } if self.page_id == Some(*page) => {
                self.page = Items::default();
                self.page_id = None;
            }
            Ask::Request {
                page,
                is_on_screen: true,
                is_current,
                request,
            } => match request {
                Request::BarItems { items, focused } if *is_current => {
                    self.bar.items.clone_from(items);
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
                self.controls = Items::default();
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
                self.layer = Items::default();
            }
            Tell::Focused { name, .. } => self.layer.focused = Focused::Other(name.clone()),
            Tell::Look | Tell::Announce { .. } => {}
        }
    }

    pub fn player_asks(&mut self, ask: &player_host::Ask) {
        use player_host::Ask;
        match ask {
            Ask::Announce { name } => self.controls.focused = Focused::Other((*name).to_owned()),
            Ask::CloseLayer => self.controls = Items::default(),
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
            Part::Page => (Role::List, self.page.title.as_str()),
            Part::Layer => (Role::List, self.layer.title.as_str()),
        };
        let mut tree = Tree::default();
        tree.add(0, ROOT, role, title, Frame::default());
        let focus = if part == Part::Bar {
            self.bar.add_to(&mut tree);
            self.bar.focused().map(|(place, _)| place as u32)
        } else {
            self.items().and_then(|items| items.add_to(&mut tree, part))
        };
        tree.focus = focus.map_or(ROOT, |place| part.id(place));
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
    fn hear(&mut self, request: &Request) {
        match request {
            Request::Page { title } => self.title.clone_from(title),
            Request::Names { names, append } => {
                if !append {
                    self.names.clear();
                    // A field isn't one of the list: it stays where the viewer types while its results come.
                    if !matches!(self.focused, Focused::Field(_)) {
                        self.focused = Focused::Nothing;
                    }
                }
                self.names.extend_from_slice(names);
            }
            Request::Focused { index, name } => {
                let item = index.and_then(|index| Some((index, self.names.get_mut(index)?)));
                self.focused = if let Some((index, known)) = item {
                    // It may have another name with the focus.
                    known.clone_from(name);
                    Focused::Item(index)
                } else {
                    Focused::Other(name.clone())
                };
            }
            Request::FocusedField {
                name,
                text,
                is_password,
                takes_text,
            } => {
                self.focused = Focused::Field(Field {
                    name: name.clone(),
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

    fn focused_name(&self) -> &str {
        match &self.focused {
            Focused::Nothing => "",
            Focused::Item(index) => self.names.get(*index).map_or("", String::as_str),
            Focused::Other(name) | Focused::Field(Field { name, .. }) => name,
        }
    }

    /// Adds what is in it, and gives the place of what has the focus.
    fn add_to(&self, tree: &mut Tree, part: Part) -> Option<u32> {
        for (place, name) in (0..).zip(&self.names) {
            tree.add(ROOT, part.id(place), Role::Item, name, Frame::default());
        }
        match &self.focused {
            Focused::Nothing => None,
            Focused::Item(index) => Some(*index as u32),
            Focused::Other(name) => {
                tree.add(ROOT, part.id(OTHER), Role::Button, name, Frame::default());
                Some(OTHER)
            }
            Focused::Field(field) => {
                tree.nodes.push(Node {
                    value: field.text.clone(),
                    password: field.is_password,
                    read_only: !field.takes_text,
                    ..Node::new(ROOT, part.id(FIELD), Role::Edit, &field.name)
                });
                Some(FIELD)
            }
        }
    }
}

impl Bar {
    fn focused(&self) -> Option<(usize, &BarItem)> {
        let place = self.focused?;
        Some((place, self.items.get(place)?))
    }

    fn add_to(&self, tree: &mut Tree) {
        for (place, item) in (0..).zip(&self.items) {
            let role = match item.kind {
                BarItemKind::Tab => Role::Tab,
                BarItemKind::Avatar => Role::Button,
                BarItemKind::Row => Role::MenuRow,
            };
            tree.nodes.push(Node {
                selected: item.selected && item.kind == BarItemKind::Tab,
                ..Node::new(ROOT, Part::Bar.id(place), role, &item.name)
            });
        }
    }
}

/// The names in one line each, for the debug server: the one with the focus has a star.
pub fn lines(tree: &Tree) -> Vec<String> {
    tree.nodes
        .iter()
        .map(|node| {
            let mark = if node.id == tree.focus { '*' } else { ' ' };
            let text = match (node.role, node.password) {
                (Role::Edit, true) => Cow::Borrowed(" (a password)"),
                (Role::Edit, false) => Cow::Owned(format!(" = \"{}\"", node.value)),
                _ => Cow::Borrowed(""),
            };
            let selected = if node.selected { " (selected)" } else { "" };
            format!("{mark} {:?} \"{}\"{text}{selected}", node.role, node.name)
        })
        .collect()
}
