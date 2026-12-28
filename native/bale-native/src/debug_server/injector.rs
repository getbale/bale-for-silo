//! Presses of a controller and a keyboard, as Windows makes them for an app that may. They come to whatever has the focus, in a
//! window of any kind. On the window's thread.

use std::cell::RefCell;

use bale_app::debug_server::keys::{Button, Input, Key};
use windows::Gaming::Input::GamepadButtons;
use windows::UI::Input::Preview::Injection::{
    InjectedInputGamepadInfo, InjectedInputKeyOptions, InjectedInputKeyboardInfo, InputInjector,
};
use windows_collections::IIterable;
use windows_core::Result;

use crate::app_log;

thread_local! {
    static INJECTOR: RefCell<Option<InputInjector>> = const { RefCell::new(None) };
}

/// As the server starts: the first press after this is lost otherwise.
pub fn set_up() {
    let made = InputInjector::TryCreate().and_then(|injector| {
        injector.InitializeGamepadInjection()?;
        Ok(injector)
    });
    let is_ready = made.is_ok();
    INJECTOR.set(made.ok());
    let says = if is_ready { "ready" } else { "unavailable" };
    app_log::info(&format!("Debug server: input injection {says}"));
}

/// Presses and lets go. False: this app may not.
pub fn press(input: &Input) -> Result<bool> {
    let Some(injector) = INJECTOR.with_borrow(Clone::clone) else {
        return Ok(false);
    };
    match input {
        Input::Button(button) => press_button(&injector, *button)?,
        Input::Keys(keys) => {
            // One at a time: Windows refuses a mixture of characters and keys.
            for key in keys {
                press_key(&injector, *key)?;
            }
        }
    }
    Ok(true)
}

fn press_button(injector: &InputInjector, button: Button) -> Result<()> {
    let info = InjectedInputGamepadInfo::new()?;
    // A trigger has a way to go: all of it.
    match button {
        Button::LeftTrigger => info.SetLeftTrigger(1.0)?,
        Button::RightTrigger => info.SetRightTrigger(1.0)?,
        button => info.SetButtons(buttons(button))?,
    }
    injector.InjectGamepadInput(&info)?;
    injector.InjectGamepadInput(&InjectedInputGamepadInfo::new()?)
}

fn buttons(button: Button) -> GamepadButtons {
    match button {
        Button::Up => GamepadButtons::DPadUp,
        Button::Down => GamepadButtons::DPadDown,
        Button::Left => GamepadButtons::DPadLeft,
        Button::Right => GamepadButtons::DPadRight,
        Button::A => GamepadButtons::A,
        Button::B => GamepadButtons::B,
        Button::Menu => GamepadButtons::Menu,
        Button::View => GamepadButtons::View,
        Button::LeftShoulder => GamepadButtons::LeftShoulder,
        Button::RightShoulder => GamepadButtons::RightShoulder,
        Button::LeftTrigger | Button::RightTrigger => GamepadButtons::None,
    }
}

fn press_key(injector: &InputInjector, key: Key) -> Result<()> {
    let info = |is_up: bool| {
        let info = InjectedInputKeyboardInfo::new()?;
        let mut options = InjectedInputKeyOptions::None;
        match key {
            Key::Virtual(number) => info.SetVirtualKey(number)?,
            Key::Character(unit) => {
                info.SetScanCode(unit)?;
                options |= InjectedInputKeyOptions::Unicode;
            }
        }
        if is_up {
            options |= InjectedInputKeyOptions::KeyUp;
        }
        info.SetKeyOptions(options)?;
        Result::Ok(info)
    };
    let presses = IIterable::from(vec![Some(info(false)?), Some(info(true)?)]);
    injector.InjectKeyboardInput(&presses)
}
