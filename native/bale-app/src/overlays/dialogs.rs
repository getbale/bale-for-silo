//! The dialogs (ui-components.md B.4): a question of a page or of the host, a long text to read, a link. One of the buttons
//! does what Back does, which is always the safe answer.

use serde::Serialize;
use ui::dialog::{Button, Content, Qr, Reader};

use super::layout::dialog_places;
use crate::host::Button as First;

/// Which one it is. Of some there is one at a time: to ask for it once more does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Question,
    /// Whether something is to be done from now on. The page places its focus itself when it hears the answer.
    Offer,
    Reader,
    Link,
    /// "Leave Bale?"
    Leave,
    SignOut,
}

impl Kind {
    /// Whether asking for it again while it is open changes nothing (behavior-spec BK-2).
    pub fn stays(self) -> bool {
        !matches!(self, Self::Question | Self::Offer)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Confirmed,
    /// The third button.
    Alternative,
    /// The safe one, or Back.
    Dismissed,
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    /// As Back.
    Dismiss,
    Answer(Answer),
    /// Gives the link to a browser. The dialog stays open until that has it.
    OpenLink,
}

#[derive(Clone, Debug, PartialEq)]
struct Choice {
    label: String,
    is_destructive: bool,
    does: Does,
}

#[derive(Clone, Debug, PartialEq)]
enum Body {
    Text {
        text: Option<String>,
        /// Up and Down scroll it.
        scrolls: bool,
    },
    Reader(Reader),
    Link {
        text: Option<String>,
        address: String,
        /// The same as a code for a phone.
        svg: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dialog {
    pub kind: Kind,
    title: String,
    body: Body,
    /// In the order shown.
    choices: Vec<Choice>,
    focus: usize,
    /// The link is on its way to a browser.
    is_launching: bool,
}

fn choice(label: impl Into<String>, does: Does) -> Choice {
    Choice {
        label: label.into(),
        is_destructive: false,
        does,
    }
}

fn destructive(label: impl Into<String>) -> Choice {
    Choice {
        is_destructive: true,
        ..choice(label, Does::Answer(Answer::Confirmed))
    }
}

/// None for one without a word.
fn worded(text: String) -> Option<String> {
    Some(text).filter(|text| !text.trim().is_empty())
}

/// What a page asks before something that can't be undone ([`Request::Question`](crate::host::Request::Question)).
pub struct Question {
    pub title: String,
    pub text: String,
    pub scrolls: bool,
    pub confirm: String,
    pub alternative: Option<String>,
    pub other: String,
    pub first: First,
}

impl Dialog {
    fn new(kind: Kind, title: String, body: Body, choices: Vec<Choice>, focus: usize) -> Self {
        Self {
            kind,
            title,
            body,
            choices,
            focus,
            is_launching: false,
        }
    }

    /// The safe button comes first, unless another one has the focus.
    pub fn question(question: Question) -> Self {
        let Question {
            title,
            text,
            scrolls,
            confirm,
            alternative,
            other,
            first,
        } = question;
        let alternative = alternative.filter(|label| !label.is_empty());
        let has_alternative = alternative.is_some();
        let mut choices = vec![choice(other, Does::Dismiss)];
        choices.extend(alternative.map(|label| choice(label, Does::Answer(Answer::Alternative))));
        choices.push(destructive(confirm));
        let focus = match first {
            First::Other => 0,
            First::Confirm => usize::from(has_alternative),
            First::Alternative => 0,
        };
        if first != First::Other {
            choices.rotate_left(1);
        }
        let text = worded(text);
        let body = Body::Text { text, scrolls };
        Self::new(Kind::Question, title, body, choices, focus)
    }

    /// `accept` is the second one and has the focus: the offer can be taken back later.
    pub fn offer(title: String, text: String, accept: &str, decline: &str) -> Self {
        let choices = vec![
            choice(decline, Does::Dismiss),
            choice(accept, Does::Answer(Answer::Confirmed)),
        ];
        Self::new(Kind::Offer, title, plain(text), choices, 1)
    }

    /// `decline` is the second one and has the focus: it is the safe answer.
    pub fn consent(title: String, text: String, accept: &str, decline: &str) -> Self {
        let choices = vec![
            choice(accept, Does::Answer(Answer::Confirmed)),
            choice(decline, Does::Dismiss),
        ];
        Self::new(Kind::Question, title, plain(text), choices, 1)
    }

    pub fn reader(title: String, text: Reader) -> Self {
        let choices = vec![choice("Close", Does::Dismiss)];
        Self::new(Kind::Reader, title, Body::Reader(text), choices, 0)
    }

    pub fn link(title: String, text: String, address: String, svg: String) -> Self {
        let choices = vec![
            choice("Done", Does::Dismiss),
            choice("Open in Edge", Does::OpenLink),
        ];
        let text = worded(text);
        let body = Body::Link { text, address, svg };
        Self::new(Kind::Link, title, body, choices, 0)
    }

    /// behavior-spec BK-1 item 5: wherever Back would close the app. To leave destroys nothing.
    pub fn leave() -> Self {
        let choices = vec![
            choice("Stay", Does::Dismiss),
            choice("Leave", Does::Answer(Answer::Confirmed)),
        ];
        let body = plain("Are you sure you want to leave the app?".into());
        Self::new(Kind::Leave, "Leave Bale?".into(), body, choices, 0)
    }

    pub fn sign_out(title: String, text: String, confirm: String) -> Self {
        let choices = vec![choice("Cancel", Does::Dismiss), destructive(confirm)];
        Self::new(Kind::SignOut, title, plain(text), choices, 0)
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// Another text in the reader's place.
    pub fn read_on(&mut self, title: String, text: Reader) {
        self.title = title;
        self.body = Body::Reader(text);
    }

    pub fn does(&self, choice: usize) -> Option<Does> {
        Some(self.choices.get(choice)?.does)
    }

    pub fn focused(&mut self, choice: usize) -> bool {
        let is_one = choice < self.choices.len();
        if is_one {
            self.focus = choice;
        }
        is_one
    }

    /// Up and Down are for the text.
    pub fn scrolls(&self) -> bool {
        match &self.body {
            Body::Text { scrolls, .. } => *scrolls,
            Body::Reader(_) => true,
            Body::Link { .. } => false,
        }
    }

    /// The address to open; None while it is on its way already.
    pub fn launch(&mut self) -> Option<String> {
        let Body::Link { address, .. } = &self.body else {
            return None;
        };
        let address = (!self.is_launching).then(|| address.clone());
        self.is_launching = true;
        address
    }

    /// Nothing took the link: the dialog stays, and the button works again.
    pub fn launch_failed(&mut self) {
        self.is_launching = false;
    }

    /// What Back answers, by the label of its button (behavior-spec ST-6a).
    pub fn safe_answer(&self) -> &str {
        let safe = self
            .choices
            .iter()
            .find(|choice| choice.does == Does::Dismiss);
        safe.map_or("Back", |choice| &choice.label)
    }

    pub fn content(&self) -> Content {
        let (message, qr, reader) = match &self.body {
            Body::Text { text, .. } => (text.clone(), None, None),
            Body::Reader(reader) => (None, None, Some(reader.clone())),
            Body::Link { text, address, svg } => (text.clone(), Some(code(svg, address)), None),
        };
        let button = |choice: &Choice| Button {
            label: choice.label.clone(),
            destructive: choice.is_destructive,
            enabled: true,
        };
        Content {
            title: self.title.clone(),
            message,
            buttons: self.choices.iter().map(button).collect(),
            focus: self.focus,
            places: dialog_places(self.choices.len()),
            qr,
            scroll: reader.is_none() && self.scrolls(),
            reader,
            pin: None,
        }
    }
}

fn plain(text: String) -> Body {
    let text = worded(text);
    let scrolls = false;
    Body::Text { text, scrolls }
}

/// The code in its white frame, with the address under it.
fn code(svg: &str, address: &str) -> Qr {
    Qr {
        svg: svg.to_owned(),
        address: address.to_owned(),
        frame: 160.0,
        radius: 12.0,
        pad: 8.0,
        address_width: 320.0,
        gap: 10.0,
    }
}
