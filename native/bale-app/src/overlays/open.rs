//! What is open over the page and has every key: a dialog. There is one at a time, and another one takes its place.
//!
//! It goes in one order (`OverlayLayer.cs`): the focus is back where it was before the drawing is gone, so that nothing else
//! gets it in between; then whoever asked hears the answer, which may bring the next question.

use ui::dialog::Reader;
use ui::input::{Action, Press, Presses};

use super::dialogs::{Answer, Dialog, Does, Kind};
use super::{Overlays, Step, Toast};
use crate::host::{ToastKind, Told};

/// Whoever asked, and gets the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    /// This page of Rust's.
    Page(u64),
    /// One of the host's own, by the question's number.
    Host,
}

pub struct Open {
    number: u64,
    asker: Asker,
    dialog: Dialog,
    /// Back went down in it. A Back that is held from before, and let go here, was for what was there then.
    goes_back: bool,
    presses: Presses,
}

/// Back on every remote and keyboard, as far as it comes as a key.
fn is_back(key: i32) -> bool {
    const BACKSPACE: i32 = 8;
    key == BACKSPACE || Action::from_key(key) == Some(Action::Back)
}

impl Overlays {
    /// Whether something over the page has the keys.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Opens a dialog, unless the same one is open already.
    pub(super) fn show(&mut self, number: u64, asker: Asker, dialog: Dialog) -> Vec<Step> {
        let is_there = |open: &Open| open.dialog.kind == dialog.kind && dialog.kind.stays();
        if self.open.as_ref().is_some_and(is_there) {
            return Vec::new();
        }
        let Some(window) = self.window else {
            return Vec::new();
        };
        let draw = Step::OpenDialog {
            number,
            content: Box::new(dialog.content()),
            window,
        };
        self.open = Some(Open {
            number,
            asker,
            dialog,
            goes_back: false,
            presses: Presses::default(),
        });
        vec![draw]
    }

    /// What came of the drawing. Without one the dialog takes the answer that Back gives it, once this turn of whoever asked
    /// is over (behavior-spec ST-6a).
    pub(super) fn drawn(&mut self, number: u64, is_drawn: bool) -> Vec<Step> {
        let Some(open) = self.open.as_ref().filter(|open| open.number == number) else {
            return Vec::new();
        };
        if is_drawn {
            return vec![
                Step::SetActive(self.has_focus),
                Step::TakeFocus {
                    name: open.dialog.title().to_owned(),
                },
            ];
        }
        let as_label = open.dialog.safe_answer().to_owned();
        let toast = Toast {
            title: "This couldn't open".into(),
            detail: None,
            kind: ToastKind::Info,
        };
        let said = self.number();
        let mut steps = self.toasts.ask(said, toast);
        steps.push(Step::AnswerSoon { number, as_label });
        steps
    }

    /// As Back does; false when nothing is open. "Leave Bale?" stays: it takes its own Back.
    pub fn back(&mut self) -> (bool, Vec<Step>) {
        match &self.open {
            Some(open) if open.dialog.kind == Kind::Leave => (true, Vec::new()),
            Some(_) => (true, self.dismiss()),
            None => (false, Vec::new()),
        }
    }

    /// [`Step::AnswerSoon`]'s time has come.
    pub(super) fn dismiss_this(&mut self, number: u64) -> Vec<Step> {
        if self.is(number) {
            self.dismiss()
        } else {
            Vec::new()
        }
    }

    fn dismiss(&mut self) -> Vec<Step> {
        self.answer(Answer::Dismissed)
    }

    fn is(&self, number: u64) -> bool {
        self.open.as_ref().is_some_and(|open| open.number == number)
    }

    /// A press while something is open. False: it is nobody's here.
    pub fn key(&mut self, press: Press) -> (bool, Vec<Step>) {
        const TAB: i32 = 9;
        let Press {
            key,
            is_down,
            is_repeat,
        } = press;
        let Some(open) = &mut self.open else {
            return (false, Vec::new());
        };
        if is_back(key) {
            if is_down {
                open.goes_back |= !is_repeat;
                return (true, Vec::new());
            }
            let steps = if open.goes_back {
                self.dismiss()
            } else {
                Vec::new()
            };
            return (true, steps);
        }
        if key == TAB {
            return (true, Vec::new());
        }
        let Some(action) = Action::from_key(key) else {
            return (false, Vec::new());
        };
        let is_for_text = matches!(action, Action::Up | Action::Down);
        let acts =
            open.presses.accept(key, is_down, is_repeat) && (!is_for_text || open.dialog.scrolls());
        let steps = if acts {
            vec![Step::Press(action)]
        } else {
            Vec::new()
        };
        (true, steps)
    }

    pub(super) fn focused(&mut self, number: u64, index: usize, name: String) -> Vec<Step> {
        let open = self.open.as_mut().filter(|open| open.number == number);
        if open.is_some_and(|open| open.dialog.focused(index)) {
            vec![Step::Focused { index, name }]
        } else {
            Vec::new()
        }
    }

    /// A button was pressed.
    pub(super) fn chosen(&mut self, number: u64, index: usize) -> Vec<Step> {
        let Some(open) = self.open.as_mut().filter(|open| open.number == number) else {
            return Vec::new();
        };
        match open.dialog.does(index) {
            Some(Does::Dismiss) => self.dismiss(),
            Some(Does::Answer(answer)) => self.answer(answer),
            Some(Does::OpenLink) => {
                let address = open.dialog.launch();
                let launch = address.map(|address| Step::OpenLink { number, address });
                launch.into_iter().collect()
            }
            None => Vec::new(),
        }
    }

    /// Another text in the reader's place, if it is this page's and still open.
    pub(super) fn read_on(&mut self, asker: Asker, title: String, text: Reader) -> Vec<Step> {
        let is_its = |open: &&mut Open| open.asker == asker && open.dialog.kind == Kind::Reader;
        let Some(open) = self.open.as_mut().filter(is_its) else {
            return Vec::new();
        };
        open.dialog.read_on(title.clone(), text);
        let content = Box::new(open.dialog.content());
        vec![Step::DrawDialog(content), Step::TakeFocus { name: title }]
    }

    /// Whether a browser took the link: then the dialog closes as with Done.
    pub(super) fn link_opened(&mut self, number: u64, is_opened: bool) -> Vec<Step> {
        if is_opened {
            return self.dismiss_this(number);
        }
        if let Some(open) = self.open.as_mut().filter(|open| open.number == number) {
            open.dialog.launch_failed();
        }
        Vec::new()
    }

    /// Whoever asked is gone: what is open closes without an answer.
    pub(super) fn asker_left(&mut self, asker: Asker, number: Option<u64>) -> Vec<Step> {
        let is_its =
            |open: &Open| open.asker == asker && number.is_none_or(|number| open.number == number);
        if !self.open.as_ref().is_some_and(is_its) {
            return Vec::new();
        }
        self.open = None;
        vec![Step::Erase, Step::Closed]
    }

    /// Closes the dialog with an answer.
    fn answer(&mut self, answer: Answer) -> Vec<Step> {
        let Some(Open {
            number,
            asker,
            dialog,
            ..
        }) = self.open.take()
        else {
            return Vec::new();
        };
        let mut steps = vec![Step::GiveFocusBack, Step::Erase, Step::Closed];
        match asker {
            Asker::Host => steps.push(Step::Answer { number, answer }),
            Asker::Page(app) => {
                let told = dialog.tells(answer);
                steps.extend(told.into_iter().map(|told| Step::Tell { app, told }));
            }
        }
        steps
    }
}

impl Dialog {
    /// What the page that asked hears.
    fn tells(&self, answer: Answer) -> Vec<Told> {
        let answer = match answer {
            Answer::Confirmed => Told::Confirmed,
            Answer::Alternative => Told::Alternative,
            Answer::Dismissed => Told::Dismissed,
        };
        match self.kind {
            Kind::Question => vec![Told::RestoreFocus, answer],
            Kind::Offer => vec![answer],
            Kind::Reader | Kind::Link | Kind::Leave | Kind::SignOut => Vec::new(),
        }
    }
}
