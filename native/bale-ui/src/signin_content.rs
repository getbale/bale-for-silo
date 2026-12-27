//! What the sign-in pages and the profile editor show and tell their host, without a call of Windows: `win/signin.rs`
//! draws it.

use crate::icon::Icon;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gap {
    #[default]
    None,
    S,
    M,
    L,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ink {
    #[default]
    Secondary,
    Tertiary,
    Quaternary,
    Destructive,
}

/// How wide a field is (SignInLayout).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Width {
    #[default]
    Column,
    /// The column less the reveal button and S.
    Password,
    /// Two poster slots.
    Port,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: String,
    pub ready: bool,
    /// Delete profile: destructive ink.
    pub destructive: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Title(String),
    Text {
        text: String,
        ink: Ink,
    },
    /// The host's text field; `name` is what Narrator says.
    Field {
        name: String,
        width: Width,
        /// A round button S after it (show password).
        button: Option<Round>,
    },
    /// An info line: the info icon S before secondary text, and a destructive part after it (Not encrypted).
    Notice {
        text: String,
        alert: String,
    },
    Buttons(Vec<Button>),
    /// Toggle pills in a row, one of them on (Advanced's Auto / HTTPS / HTTP, LayoutV2Pill).
    Pills(Vec<Pill>),
    /// A caption over rows (FOUND NEARBY).
    Header(String),
    Row {
        name: String,
        value: String,
        /// The row opens something (›); Kids profile doesn't.
        chevron: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pill {
    pub label: String,
    pub checked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub item: Item,
    pub gap: Gap,
    /// Where a move up or down into this row lands, always (MainPage.Entry), else where it was left.
    pub entry: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub icon: Icon,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub title: String,
    pub text: String,
}

/// The code page's card (MainPage CodeCard): the QR in its white frame (or the wait mark, or a line saying to use the
/// address), the code and where to enter it under it; or, once the code is gone, an icon in their place; and the
/// pairing line under all of it, with the small wait mark before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Code {
    /// The QR as SVG (dark modules on a clear field).
    pub qr: Option<String>,
    /// No QR yet: the dark wait mark in the frame.
    pub waiting: bool,
    /// The QR failed: this line in the frame instead.
    pub fallback: Option<String>,
    pub code: String,
    pub activate: String,
    /// The code is gone (approved, declined, failed): this icon in place of the frame, the code and the address.
    pub icon: Option<Icon>,
    pub status: String,
    /// The small wait mark before the pairing line.
    pub busy: bool,
    /// The marks' bands (ProfileAccent.Mark), ARGB.
    pub mark: u32,
    /// What Narrator says for the QR.
    pub qr_name: String,
}

/// The profile editor's card: the profile picture, the name under it, a button under that (Right of every row).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    /// Behind the picture, with the initial, until it is there.
    pub tint: u32,
    pub initial: String,
    /// The picture's key.
    pub picture: Option<String>,
    pub name: String,
    pub button: String,
    /// No name typed: `name` is the placeholder ("Name"), drawn in the caption colour.
    pub placeholder: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub items: Vec<Placed>,
    pub card: Option<Card>,
    /// The code page's card, in the phone card's place.
    pub code: Option<Code>,
    pub side: Option<Side>,
    /// The focused row's description on the safe bottom (ProfileEditorPage.Description), destructive for an error.
    pub description: Option<(String, bool)>,
    /// The page waits for what it edits (ProfileEditorPage loading a profile): only the skeleton shows, a placeholder
    /// in the place and shape of each field, row, the first button, the side picture and its button, and keys but
    /// Back do nothing.
    pub loading: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Select on an item's control (`index` inside a button row, else 0).
    Chosen(usize, usize),
    /// Focus moved to an item's control; its name for Narrator.
    Focus(usize, usize, String),
    /// Where a field is, in epx: x, y, width, height.
    Field(usize, [f32; 4]),
    ChoiceFocus(usize, String),
    ChoiceChosen(usize),
}
