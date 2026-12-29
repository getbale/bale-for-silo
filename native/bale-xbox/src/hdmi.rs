//! The TV's mode: asked of the system, and switched as `bale_app::program::hdmi` says. The system's own answers come later, on
//! any thread.

use bale_app::program::hdmi::{Display, Next, Step};
use bale_core::models::DisplayMode;
use windows::Graphics::Display::Core::{
    HdmiDisplayHdrOption, HdmiDisplayInformation, HdmiDisplayMode,
};
#[cfg(feature = "debug-probes")]
use windows::Graphics::Display::{AdvancedColorKind, DisplayInformation};
use windows_core::Result;
use windows_future::{IAsyncAction, IAsyncOperation};

use crate::player::Player;
use crate::{log, players, thread};

/// The TV as it is at one question. The modes are read anew for each.
struct Tv {
    hdmi: HdmiDisplayInformation,
    current: HdmiDisplayMode,
    modes: Vec<HdmiDisplayMode>,
}

impl Tv {
    fn read() -> Result<Self> {
        let hdmi = HdmiDisplayInformation::GetForCurrentView()?;
        Ok(Self {
            current: hdmi.GetCurrentDisplayMode()?,
            modes: hdmi.GetSupportedDisplayModes()?.into_iter().collect(),
            hdmi,
        })
    }

    fn switch(&self, mode: usize, is_hdr: bool) -> Result<IAsyncOperation<bool>> {
        let option = if is_hdr {
            HdmiDisplayHdrOption::Eotf2084
        } else {
            HdmiDisplayHdrOption::None
        };
        // Its place in the list came from this list.
        let mode = &self.modes[mode];
        self.hdmi
            .RequestSetCurrentDisplayModeWithHdrAsync(mode, option)
    }
}

/// None: this view has no HDMI display.
struct Asked(Option<Tv>);

impl Display for Asked {
    fn modes(&self) -> Option<(DisplayMode, Vec<DisplayMode>)> {
        let tv = self.0.as_ref()?;
        let modes: Result<_> = tv.modes.iter().map(facts).collect();
        Some((facts(&tv.current).ok()?, modes.ok()?))
    }

    #[cfg(feature = "debug-probes")]
    fn is_current(&self, mode: usize) -> Option<bool> {
        let tv = self.0.as_ref()?;
        tv.modes.get(mode)?.IsEqual(&tv.current).ok()
    }

    #[cfg(feature = "debug-probes")]
    fn shows_hdr(&self) -> Option<bool> {
        let display = DisplayInformation::GetForCurrentView().ok()?;
        let color = display.GetAdvancedColorInfo().ok()?;
        let kind = color.CurrentAdvancedColorKind().ok()?;
        Some(kind == AdvancedColorKind::HighDynamicRange)
    }
}

fn facts(mode: &HdmiDisplayMode) -> Result<DisplayMode> {
    Ok(DisplayMode {
        smpte2084: mode.IsSmpte2084Supported()?,
        metadata2086: mode.Is2086MetadataSupported()?,
        stereo: mode.StereoEnabled()?,
        width: mode.ResolutionWidthInRawPixels()?,
        height: mode.ResolutionHeightInRawPixels()?,
        refresh_rate: mode.RefreshRate()?,
    })
}

/// What the player asks of the TV.
#[derive(Clone, Copy)]
pub enum Wish {
    Hdr,
    #[cfg(feature = "debug-probes")]
    Match(bale_app::player_host::DisplayWish),
    Restore,
}

/// Carries out a question of the player's, whose answer comes with this `number`.
pub fn ask(player: &Player, number: u64, wish: Wish) {
    let tv = Asked(match wish {
        Wish::Restore => None,
        _ => Tv::read().ok(),
    });
    let (next, line): Step = {
        let mut hdmi = player.hdmi.borrow_mut();
        match wish {
            Wish::Hdr => hdmi.enable_hdr(&tv),
            #[cfg(feature = "debug-probes")]
            Wish::Match(wish) => hdmi.match_film(wish, &tv),
            Wish::Restore => hdmi.restore(),
        }
    };
    if let Some(line) = line {
        log::write(&line);
    }
    match next {
        Next::Answer(answer) => player.answer(number, answer),
        Next::Switch { mode, is_hdr } => switch(player, number, tv.0, (mode, is_hdr)),
        Next::Restore => restore(player, number),
    }
}

fn switch(player: &Player, number: u64, tv: Option<Tv>, (mode, is_hdr): (usize, bool)) {
    let id = player.id();
    let ended = move |is_done: bool| {
        thread::post("the display's mode", move || {
            let Some(player) = players::with_number(id) else {
                return;
            };
            let (answer, line) = player.hdmi.borrow_mut().switched(is_done);
            log::write(&line);
            player.answer(number, answer);
        });
    };
    let asked = tv.map(|tv| tv.switch(mode, is_hdr));
    let waits = asked.is_some_and(|asked| {
        let asked = log::or_say("the display's mode", asked);
        asked.is_some_and(|asked| {
            let done = asked.when(move |answer| {
                ended(log::or_say("the display's mode", answer) == Some(true));
            });
            log::or_say("the display's mode", done).is_some()
        })
    });
    if !waits {
        ended(false);
    }
}

fn restore(player: &Player, number: u64) {
    let id = player.id();
    let ended = move |is_done: bool| {
        thread::post("the display's own mode", move || {
            let Some(player) = players::with_number(id) else {
                return;
            };
            let line = player.hdmi.borrow_mut().restored(is_done);
            log::write(&line);
            player.answer(number, true);
        });
    };
    let ask = || -> Result<IAsyncAction> {
        HdmiDisplayInformation::GetForCurrentView()?.SetDefaultDisplayModeAsync()
    };
    let waits = log::or_say("the display's own mode", ask()).is_some_and(|asked| {
        let done = asked.when(move |done| {
            ended(log::or_say("the display's own mode", done).is_some());
        });
        log::or_say("the display's own mode", done).is_some()
    });
    if !waits {
        ended(false);
    }
}
