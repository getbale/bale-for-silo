//! What a player asks of its place (`bale_app::player_host::Ask`). It asks from inside a step, and may be called in turn.

use std::sync::Once;

use bale_app::player_host::Ask;
use bale_app::program::focus::{Focus, Place as FocusPlace};
use bale_app::program::narrator::Said;
use bale_app::program::player_place::Part;
use bale_core::ffmpeginteropx_bindings::{FFmpegInteropLogging, ILogProvider};
use bale_native::program::{PlaceFacts, PlayerHost, player as visits};
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::film_picture::FilmPicture;
use crate::hdmi::{self, Wish};
use crate::player::Player;
use crate::window::{Window, window};
use crate::{film_memory, host, log, narrator};

/// What an ask returns that has no result.
const DONE: i32 = 0;

impl PlayerHost for Player {
    fn facts(&self) -> PlaceFacts {
        let has_focus = window().and_then(|window| window.focus.borrow().has());
        PlaceFacts {
            day_seconds: day_seconds(),
            animates: self.settings.AnimationsEnabled().unwrap_or(true),
            is_host_focused: has_focus == Some(FocusPlace::Controls(self.id())),
        }
    }

    fn does(&self, number: u64, ask: &Ask<'_>) -> i32 {
        narrator::hears(Said::Player(ask));
        match ask {
            // Questions. There is no garbage to collect here, and the pages gave up their memory as the player came.
            Ask::FreeMemory => self.answer(number, true),
            Ask::EnableHdr => hdmi::ask(self, number, Wish::Hdr),
            Ask::MatchDisplay(wish) => hdmi::ask(self, number, Wish::Match(*wish)),
            Ask::RestoreDisplay => hdmi::ask(self, number, Wish::Restore),
            // It reads the file with what only the app in C# has.
            #[cfg(feature = "debug-probes")]
            Ask::ProbeFile { .. } => {
                self.reply(number, bale_app::player_host::Answer::Failed(E_NOTIMPL));
            }

            // At once
            Ask::OpenLayer => return self.open_controls() as i32,
            Ask::CloseLayer => self.close_controls(),
            Ask::ShowPicture { film } => self.show_picture(*film),
            Ask::HidePicture { film } => self.hide_picture(*film),
            Ask::OpenError => self.open_error(),
            Ask::CloseError => self.close_error(),

            // The places
            Ask::ShowHost { is_shown } => self.show_controls(*is_shown),
            Ask::LetHostFocus { takes_focus } => {
                self.move_controls_focus(|focus| focus.let_controls(*takes_focus));
            }
            Ask::FocusHost => self.move_controls_focus(Focus::controls_take),
            Ask::FocusPage => self.move_focus(Focus::player_takes),
            Ask::HideSubtitles { is_hidden } => {
                let opacity = if *is_hidden { 0.0 } else { 1.0 };
                let hidden = self.part(Part::Subtitles).SetOpacity(opacity);
                log::or_say("the subtitles' place", hidden);
            }

            // The memory
            Ask::TakeResources => with_window(|window| {
                window.resources.borrow_mut().take(self.id());
            }),
            Ask::EndResources => self.end_resources(),
            Ask::ReleaseIdleMemory => film_memory::release_idle("teardown"),

            // The end
            Ask::FinishSuspend => self.finish_suspends(),
            Ask::Over => {
                self.finish_suspends();
                self.end_resources();
            }
            // narrator.rs has heard what a screen reader reads, .NET isn't here, and the others are the debug server's.
            _ => {}
        }
        DONE
    }
}

#[cfg(feature = "debug-probes")]
const E_NOTIMPL: i32 = 0x8000_4001_u32.cast_signed();

fn with_window(work: impl FnOnce(&Window)) {
    if let Some(window) = window() {
        work(&window);
    }
}

/// The seconds since the viewer's midnight.
fn day_seconds() -> f64 {
    // SAFETY: it only gives the time.
    let now = unsafe { GetLocalTime() };
    let minutes = f64::from(now.wHour) * 60.0 + f64::from(now.wMinute);
    minutes * 60.0 + f64::from(now.wSecond) + f64::from(now.wMilliseconds) / 1000.0
}

impl Player {
    // ---- The film

    fn show_picture(&self, film: u64) {
        no_raw_log();
        let Some(window) = window() else {
            return;
        };
        let made = FilmPicture::new(film, &window, self.part(Part::Film));
        let Some(picture) = log::or_say("the film's place", made) else {
            return;
        };
        let size = window.size();
        let pixels = size.map_or((1, 1), |size| picture.lay_out(size));
        let visual = picture.visual.clone();
        self.place.borrow_mut().show_film(film);
        // The one before goes, if it hasn't.
        let before = self.picture.replace(Some(picture));
        drop(before);
        if let Err(hr) = visits::show_film(self.id(), film, visual, pixels) {
            log::failed_with("the film's place", hr);
        }
    }

    fn hide_picture(&self, film: u64) {
        if self.place.borrow_mut().hide_film(film) {
            let picture = self.picture.take();
            drop(picture);
        }
    }

    // ---- The controls

    fn show_controls(&self, is_shown: bool) {
        if self.place.borrow().has_controls() {
            let shown = self.part(Part::Controls).SetIsVisible(is_shown);
            log::or_say("the controls' place", shown);
        }
        self.move_controls_focus(|focus| focus.show_controls(is_shown));
    }

    /// Nothing can be shown, or have the focus, before the controls had their place once.
    fn move_controls_focus(&self, work: impl FnOnce(&mut Focus)) {
        if self.place.borrow().has_controls() {
            self.move_focus(work);
        }
    }

    /// Only the player on screen has a say in it.
    fn move_focus(&self, work: impl FnOnce(&mut Focus)) {
        if self.is_left.get() {
            return;
        }
        if let Some(window) = window() {
            work(&mut window.focus.borrow_mut());
            host::settle_focus(&window);
        }
    }

    // ---- The memory and the end

    fn end_resources(&self) {
        with_window(|window| window.resources.borrow_mut().end(self.id()));
    }

    pub fn finish_suspends(&self) {
        // Each tells the system as it goes.
        let waits = self.waits.take();
        drop(waits);
    }
}

/// FFmpeg's own lines can hold the film's address. Once, before the first film opens.
fn no_raw_log() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let off = FFmpegInteropLogging::SetLogProvider(None::<&ILogProvider>);
        log::or_say("FFmpeg's log off", off);
    });
}
