//! What a page asks of the layer over it, among the rest that it asks.

use ui::dialog::Reader;

use super::Toast;
use super::dialogs::{Dialog, Question};
use super::pin_pad::PadChange;
use crate::host::{Menu, MenuRow, Request, Viewer};

#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Toast(Toast),
    Dialog(Dialog),
    /// Another text in the reader's place, if it is still open.
    ReadOn {
        title: String,
        text: Reader,
    },
    /// An address with its code, which the host makes ([`Step::MakeCode`](super::Step::MakeCode)).
    Link(Link),
    /// A profile's PIN.
    Pin(Pin),
    /// Something about the open pad.
    Pad(PadChange),
    Menu(Menu),
    /// The open menu's rows as they are now.
    MenuRows(Vec<MenuRow>),
    CloseMenu,
}

/// Whose PIN is asked for, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub title: &'static str,
    pub profile: Viewer,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub title: String,
    pub text: String,
    pub address: String,
}

impl Asked {
    /// Back comes what is for the host.
    pub fn of(request: Request) -> Result<Self, Box<Request>> {
        let asked = match request {
            Request::Toast { text, kind } => Self::Toast(Toast {
                title: text,
                detail: None,
                kind,
            }),
            Request::Question {
                title,
                text,
                scrolls,
                confirm,
                alternative,
                other,
                first,
            } => Self::Dialog(Dialog::question(Question {
                title,
                text,
                scrolls,
                confirm: confirm.into(),
                alternative: alternative.map(Into::into),
                other: other.into(),
                first,
            })),
            Request::Offer {
                title,
                text,
                accept,
                decline,
            } => Self::Dialog(Dialog::offer(title, text.into(), accept, decline)),
            Request::Consent {
                title,
                text,
                accept,
                decline,
            } => Self::Dialog(Dialog::consent(title.into(), text, accept, decline)),
            Request::Reader {
                title,
                facts,
                tagline,
                text,
            } => Self::Dialog(Dialog::reader(title, reader(facts, tagline, text))),
            Request::UpdateReader {
                title,
                facts,
                tagline,
                text,
            } => Self::ReadOn {
                title,
                text: reader(facts, tagline, text),
            },
            Request::LinkCode {
                title,
                text,
                address,
                // A screen reader reads the title and the buttons; nothing on screen has this name.
                code: _,
            } => Self::Link(Link {
                title: title.into(),
                text: text.into(),
                address: address.into(),
            }),
            Request::AskPin { title, profile } => Self::Pin(Pin { title, profile }),
            Request::CheckingPin => Self::Pad(PadChange::Checks),
            Request::RefusePin { text } => Self::Pad(PadChange::Refused(text)),
            Request::ClosePin => Self::Pad(PadChange::Done),
            Request::ShowMenu(menu) => Self::Menu(menu),
            Request::UpdateMenu { rows } => Self::MenuRows(rows),
            Request::CloseMenu => Self::CloseMenu,
            request => return Err(Box::new(request)),
        };
        Ok(asked)
    }
}

/// What is blank has no line.
fn reader(facts: Option<String>, tagline: Option<String>, text: String) -> Reader {
    let worded = |text: &String| !text.trim().is_empty();
    Reader {
        facts: facts.filter(worded),
        tagline: tagline.filter(worded),
        synopsis: Some(text).filter(worded),
    }
}
