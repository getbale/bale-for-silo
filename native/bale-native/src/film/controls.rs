//! The system's media controls: the media remote, and the Guide's tile with the film's title. They belong to the app's view,
//! so everything here is the UI thread's but the presses.

use std::cell::RefCell;
use std::sync::{Arc, Weak};

use bale_core::film_order::watch::Runs;
use windows::Foundation::TypedEventHandler;
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows_core::{HSTRING, Ref, Result};

use super::notice::{Button, News};
use super::shared::Shared;

/// What the Guide's tile says.
#[derive(Clone, Debug, Default)]
pub struct Titles {
    pub title: String,
    /// Of an episode its own.
    pub subtitle: Option<String>,
}

struct Controls {
    film: Arc<Shared>,
    controls: SystemMediaTransportControls,
    pressed: Option<i64>,
}

thread_local! {
    /// There is one set of controls, so one film has them.
    static CURRENT: RefCell<Option<Controls>> = const { RefCell::new(None) };
}

/// The film takes the controls over.
pub fn open(film: &Arc<Shared>, titles: &Titles) {
    if film.is_closed() {
        return;
    }
    if let Some(before) = CURRENT.take() {
        before.close();
    }
    match take(film, titles) {
        Ok(controls) => CURRENT.set(Some(controls)),
        Err(error) => failed(film, "open", &error),
    }
}

fn take(film: &Arc<Shared>, titles: &Titles) -> Result<Controls> {
    let controls = SystemMediaTransportControls::GetForCurrentView()?;
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    controls.SetIsFastForwardEnabled(true)?;
    controls.SetIsRewindEnabled(true)?;
    controls.SetIsStopEnabled(false)?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Changing)?;
    if let Err(error) = name(&controls, titles) {
        failed(film, "display", &error);
    }
    // The controls outlive the film, which their handler must not keep.
    let presses = Arc::downgrade(film);
    let pressed = controls.ButtonPressed(&TypedEventHandler::new(
        move |_, args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            press(&presses, args.ok()?.Button()?);
            Ok(())
        },
    ))?;
    Ok(Controls {
        film: Arc::clone(film),
        controls,
        pressed: Some(pressed),
    })
}

fn name(controls: &SystemMediaTransportControls, titles: &Titles) -> Result<()> {
    let display = controls.DisplayUpdater()?;
    display.ClearAll()?;
    display.SetType(MediaPlaybackType::Video)?;
    let video = display.VideoProperties()?;
    video.SetTitle(&HSTRING::from(&titles.title))?;
    let subtitle = titles.subtitle.as_deref().unwrap_or_default();
    if !subtitle.trim().is_empty() {
        video.SetSubtitle(&HSTRING::from(subtitle))?;
    }
    display.Update()
}

/// On a thread of the system's.
fn press(film: &Weak<Shared>, button: SystemMediaTransportControlsButton) {
    type Pressed = SystemMediaTransportControlsButton;
    let button = match button {
        Pressed::Play => Button::Play,
        Pressed::Pause => Button::Pause,
        Pressed::Next | Pressed::FastForward => Button::Forward,
        Pressed::Previous | Pressed::Rewind => Button::Back,
        _ => return,
    };
    if let Some(film) = film.upgrade() {
        film.tell(News::Button(button));
    }
}

/// Shows on the controls how the film runs.
pub fn show(film: &Shared, runs: Runs) {
    let status = match runs {
        Runs::Playing => MediaPlaybackStatus::Playing,
        Runs::Paused => MediaPlaybackStatus::Paused,
        Runs::Opening | Runs::Buffering => MediaPlaybackStatus::Changing,
    };
    CURRENT.with_borrow(|current| {
        let current = current.as_ref();
        if let Some(current) = current.filter(|current| current.film.number == film.number)
            && let Err(error) = current.controls.SetPlaybackStatus(status)
        {
            failed(film, "status", &error);
        }
    });
}

/// The film gives the controls up, if it has them.
pub fn close(film: u64) {
    let is_its = |current: &mut Controls| current.film.number == film;
    let current = CURRENT.with_borrow_mut(|current| current.take_if(is_its));
    if let Some(current) = current {
        current.close();
    }
}

impl Controls {
    fn close(mut self) {
        let closed = (|| {
            if let Some(pressed) = self.pressed.take() {
                self.controls.RemoveButtonPressed(pressed)?;
            }
            (self.controls).SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
            let display = self.controls.DisplayUpdater()?;
            display.ClearAll()?;
            display.Update()
        })();
        if let Err(error) = closed {
            failed(&self.film, "close", &error);
        }
    }
}

fn failed(film: &Shared, step: &str, error: &windows_core::Error) {
    let code = error.code().0;
    film.log(&format!("player: system controls {step} 0x{code:08X}"));
}
