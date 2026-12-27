//! The pad for a profile's PIN (ui-pages.md B.2 item 10): four digits from its keys or a keyboard, and Backspace. The digits
//! are nowhere but here and in the answer: not in a log, and gone with the pad.

use bale_core::avatar_presets::tile_tint;
use ui::dialog::{BACKSPACE, Content, Pin};
use ui::input::{Action, Press};
use ui::profiles::AvatarPicture;

use super::layout::TOKENS;
use super::open::{Asker, Open, What};
use super::{Overlays, Step};
use crate::host::{Told, Viewer};
use crate::profile_faces::initial;
use crate::text_fields::Text;

const PIN_LENGTH: usize = 4;

/// What becomes of a PIN that the page has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PadChange {
    Checks,
    /// This came of it; the pad takes another one.
    Refused(String),
    /// The pad has done its work, and closes without an answer.
    Done,
}

pub struct PinPad {
    prompt: &'static str,
    face: Viewer,
    /// The picture's file, once it is there.
    picture: Option<String>,
    digits: String,
    state: State,
}

enum State {
    /// It takes digits.
    Asks,
    Checks,
    /// What came of the last PIN. It takes digits.
    Refused(String),
}

/// What became of a key.
#[derive(Debug, PartialEq, Eq)]
pub enum Entered {
    /// The pad looks the same.
    Nothing,
    Something,
    /// These are all.
    All(Text),
}

impl PinPad {
    pub fn new(prompt: &'static str, face: Viewer) -> Self {
        Self {
            prompt,
            face,
            picture: None,
            digits: String::new(),
            state: State::Asks,
        }
    }

    /// The digit of a key of the keyboard, or of its number pad.
    fn digit_of(key: i32) -> Option<u8> {
        let digit = match key {
            48..=57 => key - 48,
            96..=105 => key - 96,
            _ => return None,
        };
        u8::try_from(digit).ok()
    }

    /// A key of the pad.
    pub fn choose(&mut self, key: usize) -> Entered {
        match u8::try_from(key) {
            Ok(digit @ 0..=9) => self.enter(digit),
            _ if key == BACKSPACE => self.delete(),
            _ => Entered::Nothing,
        }
    }

    fn enter(&mut self, digit: u8) -> Entered {
        if self.is_checking() || self.digits.len() >= PIN_LENGTH {
            return Entered::Nothing;
        }
        self.digits.push(char::from(b'0' + digit));
        if self.digits.len() < PIN_LENGTH {
            self.state = State::Asks;
            return Entered::Something;
        }
        self.state = State::Checks;
        Entered::All(Text(self.digits.clone()))
    }

    fn delete(&mut self) -> Entered {
        if self.is_checking() {
            return Entered::Nothing;
        }
        self.digits.pop();
        self.state = State::Asks;
        Entered::Something
    }

    fn refuse(&mut self, text: String) {
        self.digits.clear();
        self.state = State::Refused(text);
    }

    /// Where the profile's picture is.
    pub fn picture(&self) -> Option<&str> {
        self.face.picture.as_deref()
    }

    fn is_checking(&self) -> bool {
        matches!(self.state, State::Checks)
    }

    pub(super) fn content(&self) -> Content {
        let tokens = &*TOKENS;
        let unit = tokens.unit;
        let key_gap = tokens.gap_small + 2.0 * unit;
        let width = 3.0 * tokens.button_height + 2.0 * key_gap + 4.0 * tokens.gap_large;
        let (status, error) = match &self.state {
            State::Asks => (self.prompt, false),
            State::Checks => ("Checking…", false),
            State::Refused(text) => (text.as_str(), true),
        };
        let pin = Pin {
            name: self.face.name.clone(),
            status: status.to_owned(),
            error,
            digits: self.digits.len(),
            width: width as f32,
            picture: (28.0 * unit) as f32,
            unit: unit as f32,
            avatar: self.avatar(),
            dot: (
                (6.0 * unit) as f32,
                (7.0 * unit) as f32,
                (0.75 * unit) as f32,
            ),
            key_gap: key_gap as f32,
            radius: tokens.panel_radius as f32,
            // White at 10 %.
            key_fill: 0x1AFF_FFFF,
        };
        Content {
            pin: Some(pin),
            ..Content::default()
        }
    }

    fn avatar(&self) -> AvatarPicture {
        let tint = tile_tint(&self.face.id);
        AvatarPicture {
            tint,
            // One of the app's own pictures ([`Step::OpenDialog`]).
            fill: format!("ProfileAvatar-{tint:08X}.png"),
            initial: initial(&self.face.name),
            path: self.picture.clone().unwrap_or_default(),
        }
    }
}

/// The pad while it is open. It is the page's that asked.
impl Overlays {
    /// Digits and Backspace come from a keyboard too, and Back closes the pad. None: the key is the drawing's.
    pub(super) fn key_for_pin(&mut self, press: Press) -> Option<Vec<Step>> {
        const BACKSPACE: i32 = 8;
        let What::Pin(pad) = &mut self.open.as_mut()?.what else {
            return None;
        };
        let is_back = Action::from_key(press.key) == Some(Action::Back);
        let digit = PinPad::digit_of(press.key);
        if !is_back && press.key != BACKSPACE && digit.is_none() {
            return None;
        }
        if !press.is_down {
            return Some(Vec::new());
        }
        if is_back {
            let steps = if press.is_repeat {
                Vec::new()
            } else {
                self.dismiss()
            };
            return Some(steps);
        }
        let entered = match digit {
            Some(digit) => pad.enter(digit),
            None => pad.delete(),
        };
        Some(self.entered(entered))
    }

    pub(super) fn entered(&mut self, entered: Entered) -> Vec<Step> {
        let asker = self.open.as_ref().map(|open| open.asker);
        match (entered, asker) {
            (Entered::Nothing, _) => Vec::new(),
            (Entered::All(digits), Some(Asker::Page(app))) => {
                let told = Told::Pin { digits };
                let mut steps = self.redraw_pad();
                steps.push(Step::Tell { app, told });
                steps
            }
            _ => self.redraw_pad(),
        }
    }

    /// Changes this page's pad, if it is open.
    pub(super) fn change_pad(&mut self, asker: Asker, change: PadChange) -> Vec<Step> {
        let Some(Open {
            number,
            what: What::Pin(pad),
            ..
        }) = self.open.as_mut().filter(|open| open.asker == asker)
        else {
            return Vec::new();
        };
        match change {
            PadChange::Checks => pad.state = State::Checks,
            PadChange::Refused(text) => pad.refuse(text),
            PadChange::Done => {
                let number = *number;
                return self.close_silently(number);
            }
        }
        self.redraw_pad()
    }

    /// The picture's file is there.
    pub(super) fn picture_came(&mut self, number: u64, path: String) -> Vec<Step> {
        let Some(What::Pin(pad)) = self.open_as(number) else {
            return Vec::new();
        };
        pad.picture = Some(path);
        self.redraw_pad()
    }

    fn redraw_pad(&self) -> Vec<Step> {
        let content = self.open.as_ref().map(|open| open.what.content());
        let draw = content.map(|content| Step::DrawDialog(Box::new(content)));
        draw.into_iter().collect()
    }
}

/// Never the digits.
impl std::fmt::Debug for PinPad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PinPad(…)")
    }
}
