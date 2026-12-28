//! What a player asks of the system besides the film: the display's modes, the media buttons, and the store for sign-ins. Each
//! of them belongs to a view or to the package, so step 0 (docs/rust-app-plan.md) tries them in an app without XAML.

use std::cell::RefCell;

use bale_ui::log;
use bale_ui::win::UiThread;
use serde_json::{Value, json};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Display::Core::{
    HdmiDisplayHdrOption, HdmiDisplayInformation, HdmiDisplayMode,
};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows::Security::Credentials::{PasswordCredential, PasswordVault};
use windows::UI::Input::Preview::Injection::{InjectedInputKeyboardInfo, InputInjector};
use windows_core::{HSTRING, Ref, Result};

use super::ask;

thread_local! {
    /// The view's media buttons while a film is open, with the handler to take off again.
    static BUTTONS: RefCell<Option<(SystemMediaTransportControls, i64)>> = const { RefCell::new(None) };
}

/// The display's current mode and all it can do. UI thread.
pub fn display() -> Result<Value> {
    let hdmi = HdmiDisplayInformation::GetForCurrentView()?;
    let modes = hdmi
        .GetSupportedDisplayModes()?
        .into_iter()
        .map(|mode| describe(&mode))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({ "now": describe(&hdmi.GetCurrentDisplayMode()?)?, "modes": modes }))
}

fn describe(mode: &HdmiDisplayMode) -> Result<Value> {
    Ok(json!({
        "width": mode.ResolutionWidthInRawPixels()?,
        "height": mode.ResolutionHeightInRawPixels()?,
        "hz": mode.RefreshRate()?,
        "bits": mode.BitsPerPixel()?,
        "pq": mode.IsSmpte2084Supported()?,
        "stereo": mode.StereoEnabled()?,
    }))
}

/// Changes only the refresh rate, to the mode nearest `hz`; without `hz`, back to the display's own mode.
pub fn switch_display(
    ui: &UiThread,
    hz: Option<f64>,
    hdr: bool,
) -> std::result::Result<Value, String> {
    // The system's object belongs to the view, its asynchronous answer to any thread; the UI thread must not wait.
    let Some(hz) = hz else {
        let restoring = ask(ui, || {
            HdmiDisplayInformation::GetForCurrentView()?.SetDefaultDisplayModeAsync()
        })?;
        restoring.join().map_err(|error| error.to_string())?;
        return ask(ui, display);
    };
    let switching = ask(ui, move || {
        let hdmi = HdmiDisplayInformation::GetForCurrentView()?;
        let now = hdmi.GetCurrentDisplayMode()?;
        let size = |mode: &HdmiDisplayMode| {
            Ok::<_, windows_core::Error>((
                mode.ResolutionWidthInRawPixels()?,
                mode.ResolutionHeightInRawPixels()?,
                mode.StereoEnabled()?,
            ))
        };
        let mut nearest: Option<(f64, HdmiDisplayMode)> = None;
        for mode in hdmi.GetSupportedDisplayModes()? {
            if size(&mode)? != size(&now)? || (hdr && !mode.IsSmpte2084Supported()?) {
                continue;
            }
            let away = (mode.RefreshRate()? - hz).abs();
            if nearest.as_ref().is_none_or(|(best, _)| away < *best) {
                nearest = Some((away, mode));
            }
        }
        let Some((_, mode)) = nearest else {
            return Ok(None);
        };
        let option = if hdr {
            HdmiDisplayHdrOption::Eotf2084
        } else {
            HdmiDisplayHdrOption::None
        };
        let switching = hdmi.RequestSetCurrentDisplayModeWithHdrAsync(&mode, option)?;
        Ok(Some((describe(&mode)?, switching)))
    })?;
    let Some((asked, switching)) = switching else {
        return Err("the display has no such mode".to_owned());
    };
    let switched = switching.join().map_err(|error| error.to_string())?;
    Ok(json!({ "asked": asked, "switched": switched, "now": ask(ui, display)?["now"] }))
}

/// Takes the media buttons for a film, as native/bale-native/src/film/controls.rs does. UI thread.
pub fn take_media_buttons(title: &str) -> Result<()> {
    release_media_buttons()?;
    let controls = SystemMediaTransportControls::GetForCurrentView()?;
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    let display = controls.DisplayUpdater()?;
    display.ClearAll()?;
    display.SetType(MediaPlaybackType::Video)?;
    display.VideoProperties()?.SetTitle(&HSTRING::from(title))?;
    display.Update()?;
    let pressed = controls.ButtonPressed(&TypedEventHandler::new(
        |_, args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            let button = args.ok()?.Button()?;
            log::write(&format!("media button {}", button.0));
            // On the system's own thread, so the engine may be called at once.
            let on = match button {
                SystemMediaTransportControlsButton::Play => true,
                SystemMediaTransportControlsButton::Pause => false,
                _ => return Ok(()),
            };
            if let Err(error) = super::play(on) {
                log::write(&format!("media button: {error}"));
            }
            Ok(())
        },
    ))?;
    BUTTONS.set(Some((controls, pressed)));
    Ok(())
}

/// Tells the system whether the film runs, which decides what the button on a remote sends. UI thread.
pub fn show_playing(on: bool) -> Result<()> {
    BUTTONS.with_borrow(|buttons| match buttons {
        Some((controls, _)) => controls.SetPlaybackStatus(if on {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        }),
        None => Ok(()),
    })
}

/// UI thread.
pub fn release_media_buttons() -> Result<()> {
    let Some((controls, pressed)) = BUTTONS.take() else {
        return Ok(());
    };
    controls.RemoveButtonPressed(pressed)?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
    controls.DisplayUpdater()?.ClearAll()?;
    controls.DisplayUpdater()?.Update()?;
    controls.SetIsEnabled(false)
}

/// Sends a key to the system as a keyboard would, such as 179 for play/pause.
pub fn inject_key(key: u16) -> Result<()> {
    let info = InjectedInputKeyboardInfo::new()?;
    info.SetVirtualKey(key)?;
    let injector = InputInjector::TryCreate()?;
    let keys = windows_collections::IIterable::from(vec![Some(info)]);
    injector.InjectKeyboardInput(&keys)
}

/// Stores a made-up sign-in, reads it back and removes it. The store is this package's own.
pub fn try_vault() -> Result<Value> {
    let (place, name, secret) = (
        HSTRING::from("bale-ui-test"),
        HSTRING::from("nobody"),
        HSTRING::from("not a password"),
    );
    let vault = PasswordVault::new()?;
    vault.Add(&PasswordCredential::CreatePasswordCredential(
        &place, &name, &secret,
    )?)?;
    let found = vault.Retrieve(&place, &name)?;
    found.RetrievePassword()?;
    let same = found.Password()? == secret;
    vault.Remove(&found)?;
    let gone = vault.Retrieve(&place, &name).is_err();
    Ok(json!({ "read_back": same, "removed": gone }))
}
