//! What is open over the page and has every key: a dialog or the PIN pad. There is one at a time, and another one takes its
//! place.
//!
//! It goes in one order (`OverlayLayer.cs`): the focus is back where it was before the drawing is gone, so that nothing else
//! gets it in between; then whoever asked hears the answer, which may bring the next question.

use ui::dialog::{Content, Reader};
use ui::input::{Action, Press, Presses};

use super::dialogs::{Answer, Dialog, Does, Kind};
use super::pin_pad::PinPad;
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
    pub(super) number: u64,
    pub(super) asker: Asker,
    pub(super) what: What,
    /// Back went down in it. A Back that is held from before, and let go here, was for what was there then.
    goes_back: bool,
    presses: Presses,
}

pub enum What {
    Dialog(Dialog),
    Pin(PinPad),
}

impl What {
    pub(super) fn content(&self) -> Content {
        match self {
            Self::Dialog(dialog) => dialog.content(),
            Self::Pin(pad) => pad.content(),
        }
    }

    /// What a screen reader calls it.
    fn name(&self) -> &str {
        match self {
            Self::Dialog(dialog) => dialog.title(),
            Self::Pin(_) => "PIN entry",
        }
    }

    /// What Back answers (behavior-spec ST-6a).
    fn safe_answer(&self) -> &str {
        match self {
            Self::Dialog(dialog) => dialog.safe_answer(),
            Self::Pin(_) => "Close",
        }
    }

    fn dialog(&self) -> Option<&Dialog> {
        match self {
            Self::Dialog(dialog) => Some(dialog),
            Self::Pin(_) => None,
        }
    }

    fn dialog_mut(&mut self) -> Option<&mut Dialog> {
        match self {
            Self::Dialog(dialog) => Some(dialog),
            Self::Pin(_) => None,
        }
    }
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
    pub(super) fn show_dialog(&mut self, number: u64, asker: Asker, dialog: Dialog) -> Vec<Step> {
        if dialog.kind.stays() && self.open_kind() == Some(dialog.kind) {
            return Vec::new();
        }
        self.show(number, asker, What::Dialog(dialog))
    }

    fn open_kind(&self) -> Option<Kind> {
        Some(self.open.as_ref()?.what.dialog()?.kind)
    }

    pub(super) fn show(&mut self, number: u64, asker: Asker, what: What) -> Vec<Step> {
        let Some(window) = self.window else {
            return Vec::new();
        };
        let draw = Step::OpenDialog {
            number,
            content: Box::new(what.content()),
            window,
        };
        self.open = Some(Open {
            number,
            asker,
            what,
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
                    name: open.what.name().to_owned(),
                },
            ];
        }
        let as_label = open.what.safe_answer().to_owned();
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
        if self.open_kind() == Some(Kind::Leave) {
            return (true, Vec::new());
        }
        (self.is_open(), self.dismiss())
    }

    /// [`Step::AnswerSoon`]'s time has come.
    pub(super) fn dismiss_this(&mut self, number: u64) -> Vec<Step> {
        if self.is(number) {
            self.dismiss()
        } else {
            Vec::new()
        }
    }

    pub(super) fn dismiss(&mut self) -> Vec<Step> {
        self.answer(Answer::Dismissed)
    }

    fn is(&self, number: u64) -> bool {
        self.open.as_ref().is_some_and(|open| open.number == number)
    }

    /// A press while something is open. False: it is nobody's here.
    pub fn key(&mut self, press: Press) -> (bool, Vec<Step>) {
        const TAB: i32 = 9;
        match &self.open {
            None => return (false, Vec::new()),
            // There is nowhere else to go.
            Some(_) if press.key == TAB => return (true, Vec::new()),
            Some(Open {
                what: What::Pin(_), ..
            }) => {
                if let Some(steps) = self.key_for_pin(press) {
                    return (true, steps);
                }
            }
            Some(_) if is_back(press.key) => return (true, self.back_pressed(press)),
            Some(_) => {}
        }
        self.key_for_drawing(press)
    }

    /// It counts when it is let go: a Back that is held can't close this and leave the page too.
    fn back_pressed(&mut self, press: Press) -> Vec<Step> {
        let Some(open) = &mut self.open else {
            return Vec::new();
        };
        if press.is_down {
            open.goes_back |= !press.is_repeat;
            return Vec::new();
        }
        if open.goes_back {
            self.dismiss()
        } else {
            Vec::new()
        }
    }

    fn key_for_drawing(&mut self, press: Press) -> (bool, Vec<Step>) {
        let (Some(open), Some(action)) = (&mut self.open, Action::from_key(press.key)) else {
            return (false, Vec::new());
        };
        let accepts = open
            .presses
            .accept(press.key, press.is_down, press.is_repeat);
        // Up and Down stay where they are in a dialog without a long text.
        let is_vertical = matches!(action, Action::Up | Action::Down);
        let stays = is_vertical && open.what.dialog().is_some_and(|dialog| !dialog.scrolls());
        let steps = if accepts && !stays {
            vec![Step::Press(action)]
        } else {
            Vec::new()
        };
        (true, steps)
    }

    pub(super) fn focused(&mut self, number: u64, index: usize, name: String) -> Vec<Step> {
        let is_one = match self.open_as(number) {
            Some(What::Dialog(dialog)) => dialog.focused(index),
            Some(What::Pin(_)) => true,
            None => false,
        };
        if is_one {
            vec![Step::Focused { index, name }]
        } else {
            Vec::new()
        }
    }

    /// What is open, if it is this.
    pub(super) fn open_as(&mut self, number: u64) -> Option<&mut What> {
        let open = self.open.as_mut().filter(|open| open.number == number);
        open.map(|open| &mut open.what)
    }

    /// A button was pressed.
    pub(super) fn chosen(&mut self, number: u64, index: usize) -> Vec<Step> {
        let dialog = match self.open_as(number) {
            Some(What::Dialog(dialog)) => dialog,
            Some(What::Pin(pad)) => {
                let entered = pad.choose(index);
                return self.entered(entered);
            }
            None => return Vec::new(),
        };
        match dialog.does(index) {
            Some(Does::Dismiss) => self.dismiss(),
            Some(Does::Answer(answer)) => self.answer(answer),
            Some(Does::OpenLink) => {
                let address = dialog.launch();
                let launch = address.map(|address| Step::OpenLink { number, address });
                launch.into_iter().collect()
            }
            None => Vec::new(),
        }
    }

    /// Another text in the reader's place, if it is this page's and still open.
    pub(super) fn read_on(&mut self, asker: Asker, title: String, text: Reader) -> Vec<Step> {
        let open = self.open.as_mut().filter(|open| open.asker == asker);
        let dialog = open.and_then(|open| open.what.dialog_mut());
        let Some(reader) = dialog.filter(|dialog| dialog.kind == Kind::Reader) else {
            return Vec::new();
        };
        reader.read_on(title.clone(), text);
        let content = Box::new(reader.content());
        vec![Step::DrawDialog(content), Step::TakeFocus { name: title }]
    }

    /// Whether a browser took the link: then the dialog closes as with Done.
    pub(super) fn link_opened(&mut self, number: u64, is_opened: bool) -> Vec<Step> {
        if is_opened {
            return self.dismiss_this(number);
        }
        if let Some(What::Dialog(dialog)) = self.open_as(number) {
            dialog.launch_failed();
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

    /// Whoever asked is done with it: it closes without an answer, and the focus is back where it was.
    pub(super) fn close_silently(&mut self, number: u64) -> Vec<Step> {
        if !self.is(number) {
            return Vec::new();
        }
        self.open = None;
        vec![Step::GiveFocusBack, Step::Erase, Step::Closed]
    }

    /// Closes what is open with an answer.
    fn answer(&mut self, answer: Answer) -> Vec<Step> {
        let Some(open) = self.open.take() else {
            return Vec::new();
        };
        let Open {
            number,
            asker,
            what,
            ..
        } = open;
        let mut steps = vec![Step::GiveFocusBack, Step::Erase, Step::Closed];
        match asker {
            Asker::Host => steps.push(Step::Answer { number, answer }),
            Asker::Page(app) => {
                let told = match what {
                    What::Dialog(dialog) => dialog.tells(answer),
                    What::Pin(_) => vec![Told::PinLeft],
                };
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
