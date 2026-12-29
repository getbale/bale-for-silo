//! What a screen reader hears of the window, and when. What it finds there is [`Reading`]'s; here that gets its names, classes
//! and patterns, and each change its event.

use ui::access::{Node, ROOT, Role, Tree};

use crate::host::Request;
use crate::overlays::host::Tell;
use crate::player_host;
use crate::reading::{Part, Reading};
use crate::window::host::Ask;

#[cfg(test)]
mod tests;

/// The line that says something by itself. Every other number is [`Reading`]'s or [`ROOT`].
const LIVE: u32 = 2;

/// Something that the window, the layer over it or a player just said, which [`Reading`] has heard.
#[derive(Clone, Copy)]
pub enum Said<'a> {
    Window(&'a Ask<'a>),
    Layer(&'a Tell),
    Player(&'a player_host::Ask<'a>),
}

/// What the screen reader is to hear, in this order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hears {
    /// The focus is there, even if it was before.
    Focus(u32),
    /// The text of the field with the focus is another one.
    Text {
        id: u32,
        before: String,
        after: String,
    },
    Live(u32),
}

#[derive(Debug, Default)]
pub struct Narrator {
    /// What all of it was called when that was heard last, and whose it was.
    heard: Option<(Part, String)>,
    /// The field with the focus, as it was told last.
    field: Option<Node>,
    /// What says something by itself, and whether at once.
    live: (String, bool),
}

/// Whether focus can go to it, as far as a screen reader asks: only the keys move it.
pub fn can_focus(id: u32) -> bool {
    id != LIVE
}

impl Narrator {
    /// Everything that it finds now.
    pub fn tree(&self, reading: &Reading) -> Tree {
        let mut tree = reading.tree();
        let part = reading.part();
        for node in &mut tree.nodes {
            if node.role == Role::Bar {
                node.role = Role::Group;
            }
            node.class = class(part, node);
        }
        let (text, is_urgent) = &self.live;
        tree.nodes.push(Node {
            live: Some(*is_urgent),
            class: "TextBlock",
            ..Node::new(ROOT, LIVE, Role::Text, text)
        });
        tree
    }

    /// Whether anything can follow from it. The others needn't be looked into.
    pub fn follows(said: Said<'_>) -> bool {
        use player_host::Ask as PlayerAsk;
        match said {
            Said::Window(Ask::Request {
                is_on_screen,
                request,
                ..
            }) => {
                *is_on_screen
                    && matches!(
                        request,
                        Request::BarItems { .. }
                            | Request::Page { .. }
                            | Request::Names { .. }
                            | Request::Focused { .. }
                            | Request::FocusedCard { .. }
                            | Request::FocusedField { .. }
                    )
            }
            Said::Window(ask) => matches!(
                ask,
                Ask::Attach { .. }
                    | Ask::Closed { .. }
                    | Ask::Reads { .. }
                    | Ask::PlayerComes
                    | Ask::PlayerLeaves
            ),
            Said::Layer(tell) => !matches!(tell, Tell::Look),
            Said::Player(ask) => matches!(
                ask,
                PlayerAsk::Announce { .. }
                    | PlayerAsk::CloseLayer
                    | PlayerAsk::NamePage { .. }
                    | PlayerAsk::FocusHost
                    | PlayerAsk::FocusPage
                    | PlayerAsk::ShowHost { .. }
            ),
        }
    }

    /// What was said, and what it is to hear of that.
    pub fn hear(&mut self, reading: &Reading, said: Said<'_>) -> Vec<Hears> {
        let mut hears = Vec::new();
        let part = reading.part();
        let tree = reading.tree();
        let moves_focus = moves_focus(part, said);
        if self.is_elsewhere(part, &tree, moves_focus) {
            // A page that just comes has nothing with the focus: said now, its name would be cut off by what gets it.
            let is_to_come = part == Part::Page && tree.focus == ROOT;
            // As when focus goes from one element to the next: first what all of it is called.
            hears.extend((!is_to_come).then_some(Hears::Focus(ROOT)));
            self.heard = (!is_to_come).then(|| (part, title(&tree).to_owned()));
            self.field = None;
        }
        let field = tree.node(tree.focus).filter(|node| node.role == Role::Edit);
        if moves_focus && (field.is_none() || self.is_another(field)) {
            hears.push(Hears::Focus(tree.focus));
        } else if let (Some(before), Some(after)) = (&self.field, field)
            && !after.password
            && before.value != after.value
        {
            hears.push(Hears::Text {
                id: after.id,
                before: before.value.clone(),
                after: after.value.clone(),
            });
        }
        self.field = field.cloned();
        if let Said::Layer(Tell::Announce { text, is_urgent }) = said {
            self.live = (text.clone(), *is_urgent);
            if !text.is_empty() {
                hears.push(Hears::Live(LIVE));
            }
        }
        // It hears of one place once.
        hears.dedup();
        hears
    }

    /// Another part has the focus, or it is on another page or menu. That has its name only once something on it gets the focus.
    fn is_elsewhere(&self, part: Part, tree: &Tree, moves_focus: bool) -> bool {
        self.heard
            .as_ref()
            .is_none_or(|(heard, name)| *heard != part || moves_focus && name != title(tree))
    }

    fn is_another(&self, field: Option<&Node>) -> bool {
        self.field.as_ref().map(|field| &field.name) != field.map(|field| &field.name)
    }
}

/// What all of it is called.
fn title(tree: &Tree) -> &str {
    tree.node(ROOT).map_or("", |all| &all.name)
}

/// Whether something of what is read got the focus with this, be it the same thing again: it may be called something else.
fn moves_focus(part: Part, said: Said<'_>) -> bool {
    match (part, said) {
        (Part::Page, Said::Window(Ask::Request { request, .. })) => matches!(
            request,
            Request::Focused { .. } | Request::FocusedCard { .. } | Request::FocusedField { .. }
        ),
        (Part::Bar, Said::Window(Ask::Request { request, .. })) => {
            matches!(
                request,
                Request::BarItems {
                    focused: Some(_),
                    ..
                }
            )
        }
        (Part::Layer, Said::Layer(tell)) => matches!(tell, Tell::Focused { .. }),
        (Part::Controls, Said::Player(ask)) => matches!(ask, player_host::Ask::Announce { .. }),
        // An error has its text there, and takes the focus with it.
        (Part::Player, Said::Player(ask)) => matches!(ask, player_host::Ask::FocusPage),
        _ => false,
    }
}

/// The class name of what is drawn, as screen readers know it from earlier versions.
fn class(part: Part, node: &Node) -> &'static str {
    match (part, node.role) {
        (Part::Player, _) => "Page",
        (Part::Bar, Role::Tab) => "RustShellTab",
        (Part::Bar, Role::Button) => "RustShellAvatar",
        (Part::Bar, Role::MenuRow) => "RustShellRow",
        (Part::Bar, _) => "ShellFocusHost",
        (_, Role::Item) => "RustGridCard",
        (_, Role::Button) => "RustGridButton",
        (_, Role::Edit) if node.password => "PasswordBox",
        (_, Role::Edit) => "TextBox",
        _ => "RustGridHost",
    }
}
