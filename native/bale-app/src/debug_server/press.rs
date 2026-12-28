//! `press`, `key` and `type`: real presses, so that the focus, Back and everything else do what they do with a controller or a
//! keyboard.

use super::Around;
use super::answer::Answer;
use super::keys::{self, Button, Input, Key};

/// What a press does shows a little later.
const SETTLES_MS: u64 = 150;
const UNAVAILABLE: &str = "input injection unavailable";

/// Says only where the focus is then.
pub fn button(name: &str, around: &impl Around) -> Answer {
    if let Some(button) = Button::of(name)
        && let Err(refused) = around.press(Input::Button(button))
    {
        return refused;
    }
    then_focus("", around)
}

pub fn key(name: &str, around: &impl Around) -> Answer {
    let Some(number) = keys::number(name) else {
        return then_focus(&format!("unknown key {name}; "), around);
    };
    let pressed = around.press(Input::Keys(vec![Key::Virtual(number as u16)]));
    says(pressed, &format!("key {}", keys::name(number)), around)
}

/// It never says what was typed: that may be a password.
pub fn text(text: &str, around: &impl Around) -> Answer {
    let keys = keys::typed(text);
    let said = format!("typed {} characters", keys.len());
    says(around.press(Input::Keys(keys)), &said, around)
}

fn says(pressed: Result<bool, Answer>, done: &str, around: &impl Around) -> Answer {
    match pressed {
        Ok(true) => then_focus(&format!("{done}; "), around),
        Ok(false) => then_focus(&format!("{UNAVAILABLE}; "), around),
        Err(refused) => refused,
    }
}

fn then_focus(said: &str, around: &impl Around) -> Answer {
    around.sleep(SETTLES_MS);
    match around.screen(false) {
        Ok(screen) => Answer::ok(format!("{said}{}\n", screen.focus.describe())),
        Err(refused) => refused,
    }
}
