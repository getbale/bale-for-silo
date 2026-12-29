//! What a screen reader is told about the page: a snapshot of named things with places, which the view replaces as it
//! changes. Ids stay the same for the same thing, and a thing that is gone has no node.

/// The page itself.
pub const ROOT: u32 = 1;
pub const BAR: u32 = 2;
pub const RESULTS: u32 = 3;
const FIELD: u32 = 10;
const TAB: u32 = 20;
const ROW: u32 = 100;
const RESULT: u32 = 1_000;
const CARD: u32 = 1_000_000;
const CARDS_IN_ROW: u32 = 10_000;

/// Something focus can go to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Tab(usize),
    Card(usize, usize),
    Field(usize),
}

impl Place {
    pub fn id(self) -> u32 {
        match self {
            Self::Tab(index) => TAB + index as u32,
            Self::Field(index) => FIELD + index as u32,
            Self::Card(row, column) => CARD + row as u32 * CARDS_IN_ROW + column as u32,
        }
    }

    pub fn of(id: u32) -> Option<Self> {
        Some(match id {
            FIELD..TAB => Self::Field((id - FIELD) as usize),
            TAB..ROW => Self::Tab((id - TAB) as usize),
            CARD.. => {
                let at = id - CARD;
                Self::Card((at / CARDS_IN_ROW) as usize, (at % CARDS_IN_ROW) as usize)
            }
            _ => return None,
        })
    }
}

pub fn row_id(row: usize) -> u32 {
    ROW + row as u32
}

pub fn result_id(index: usize) -> u32 {
    RESULT + index as u32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Page,
    Bar,
    /// Things that belong together, without a role of their own.
    Group,
    /// Only to be read.
    Text,
    Button,
    List,
    Item,
    Edit,
    /// Of the shell's bar.
    Tab,
    /// Of an open menu.
    MenuRow,
}

/// Which one of a row's cards, or of a list's, something is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InRow {
    /// What they are called together; empty: as the page is.
    pub row: String,
    /// From 0.
    pub index: usize,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Frame {
    fn contains(&self, x: f32, y: f32) -> bool {
        (self.left..self.left + self.width).contains(&x)
            && (self.top..self.top + self.height).contains(&y)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: u32,
    /// 0 for the page.
    pub parent: u32,
    pub role: Role,
    pub name: String,
    pub frame: Frame,
    /// An edit field's text.
    pub value: String,
    /// The text is secret: `value` is empty.
    pub password: bool,
    /// The tab whose page is on screen.
    pub selected: bool,
    /// An edit field that takes no text now.
    pub read_only: bool,
    /// What it says changes by itself: read at once (true), or when there is nothing else to say.
    pub live: Option<bool>,
    /// Which one it is, from 1, and of how many.
    pub place: Option<(usize, usize)>,
    /// What it is called among those who made the screen reader; empty when nobody asks.
    pub class: &'static str,
}

impl Node {
    /// One without a place on the screen.
    pub fn new(parent: u32, id: u32, role: Role, name: &str) -> Self {
        Self {
            id,
            parent,
            role,
            name: name.to_owned(),
            frame: Frame::default(),
            value: String::new(),
            password: false,
            selected: false,
            read_only: false,
            live: None,
            place: None,
            class: "",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Parent,
    Next,
    Previous,
    First,
    Last,
}

/// The nodes in reading order, each after its parent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub focus: u32,
}

impl Tree {
    pub fn add(&mut self, parent: u32, id: u32, role: Role, name: &str, frame: Frame) {
        self.nodes.push(Node {
            frame,
            ..Node::new(parent, id, role, name)
        });
    }

    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// The node beside `id`. `None` when there is none, or no `id`.
    pub fn step(&self, id: u32, step: Step) -> Option<u32> {
        let parent = self.node(id)?.parent;
        let children = |of: u32| self.nodes.iter().filter(move |n| n.parent == of);
        let found = match step {
            Step::Parent => return (parent != 0).then_some(parent),
            Step::First => children(id).next(),
            Step::Last => children(id).next_back(),
            Step::Next if parent != 0 => children(parent).skip_while(|n| n.id != id).nth(1),
            Step::Previous if parent != 0 => children(parent).take_while(|n| n.id != id).last(),
            Step::Next | Step::Previous => None,
        };
        found.map(|node| node.id)
    }

    /// The last (innermost) node at a point, or the page.
    pub fn at(&self, x: f32, y: f32) -> u32 {
        self.nodes
            .iter()
            .rfind(|node| node.frame.contains(x, y))
            .map_or(ROOT, |node| node.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Tree {
        let mut tree = Tree::default();
        let frame = |left, width| Frame {
            left,
            top: 0.0,
            width,
            height: 10.0,
        };
        tree.add(0, ROOT, Role::Page, "Home", frame(0.0, 100.0));
        tree.add(ROOT, BAR, Role::Bar, "Bar", frame(0.0, 10.0));
        tree.add(ROOT, row_id(0), Role::List, "Row", frame(10.0, 50.0));
        for column in 0..3 {
            let id = Place::Card(0, column).id();
            let frame = frame(10.0 + 10.0 * column as f32, 10.0);
            tree.add(row_id(0), id, Role::Item, "Card", frame);
        }
        tree
    }

    #[test]
    fn steps_between_nodes() {
        let t = tree();
        let card = |column| Place::Card(0, column).id();
        assert_eq!(t.step(ROOT, Step::First), Some(BAR));
        assert_eq!(t.step(ROOT, Step::Last), Some(row_id(0)));
        assert_eq!(t.step(ROOT, Step::Parent), None);
        assert_eq!(t.step(ROOT, Step::Next), None);
        assert_eq!(t.step(BAR, Step::First), None);
        assert_eq!(t.step(row_id(0), Step::First), Some(card(0)));
        assert_eq!(t.step(card(0), Step::Next), Some(card(1)));
        assert_eq!(t.step(card(2), Step::Next), None);
        assert_eq!(t.step(card(2), Step::Previous), Some(card(1)));
        assert_eq!(t.step(card(0), Step::Previous), None);
        assert_eq!(t.step(card(1), Step::Parent), Some(row_id(0)));
        // Gone: nothing beside it either.
        assert_eq!(t.step(card(9), Step::Parent), None);
    }

    #[test]
    fn finds_the_innermost_node_at_a_point() {
        let t = tree();
        assert_eq!(t.at(25.0, 5.0), Place::Card(0, 1).id());
        assert_eq!(t.at(55.0, 5.0), row_id(0));
        assert_eq!(t.at(500.0, 5.0), ROOT);
    }

    #[test]
    fn ids_name_their_places() {
        for place in [
            Place::Tab(0),
            Place::Tab(7),
            Place::Field(1),
            Place::Card(0, 0),
            Place::Card(5, 19),
            Place::Card(99, 9999),
        ] {
            assert_eq!(Place::of(place.id()), Some(place));
        }
        for id in [0, ROOT, BAR, RESULTS, row_id(3), result_id(12)] {
            assert_eq!(Place::of(id), None);
        }
    }
}
