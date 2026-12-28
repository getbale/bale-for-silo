//! What a visit does outside the player: the window with its way back, the notices over the pages, the display that stays on,
//! and what the pages hear of the visit.

use std::cell::{Cell, RefCell};

use bale_app::host::{PlayedSeries, ToastKind};
use bale_app::navigation::Event;
use bale_app::overlays::host::Ask as LayerAsk;
use bale_app::player_face::request::NextPlay;
use bale_app::player_flow::errors::Trouble;
use bale_app::player_flow::order::{Leave, Number};
use bale_app::player_host::Ask;
use bale_core::track_preferences::{
    PlayerTrackChoiceReturn, TrackPreferenceWrite, choice_return_with,
};
use windows::System::Display::DisplayRequest;

use super::super::app_abi::overlays;
use super::super::app_abi::window::happen as tell_window;
use super::visit::Visit;
use super::{closed, is_on_screen, prepared};

thread_local! {
    /// One player can follow another before the title's page reads its choices again.
    static SAVED_TRACKS: RefCell<Option<PlayerTrackChoiceReturn>> = const { RefCell::new(None) };
}

/// A title's page comes, which reads its choices anew.
pub fn forget_saved_tracks() {
    SAVED_TRACKS.take();
}

#[derive(Default)]
pub struct Outside {
    /// Made for the first film.
    display: RefCell<Option<DisplayRequest>>,
    is_display_active: Cell<bool>,
    /// The notice about the film's version; 0 for none.
    notice: Cell<u64>,
}

impl Outside {
    /// The screen stays on, or may dim again.
    fn set_display_active(&self, is_active: bool) -> windows_core::Result<()> {
        if self.is_display_active.get() == is_active {
            return Ok(());
        }
        let mut display = self.display.borrow_mut();
        let request = match display.take() {
            Some(request) => request,
            None => DisplayRequest::new()?,
        };
        let request = display.insert(request);
        if is_active {
            request.RequestActive()?;
        } else {
            request.RequestRelease()?;
        }
        self.is_display_active.set(is_active);
        Ok(())
    }

    /// The notice about the film's version is up.
    pub fn shows_notice(&self) -> bool {
        let toast = self.notice.get();
        toast != 0 && ask_layer(LayerAsk::IsShowing { toast }) != 0
    }
}

impl Drop for Outside {
    /// Windows counts the requests of the whole app: one that stayed would keep the screen on.
    fn drop(&mut self) {
        if let Err(error) = self.set_display_active(false) {
            ui::log::write(&format!("the player's display request stays: {error}"));
        }
    }
}

fn ask_layer(ask: LayerAsk) -> i64 {
    overlays::guarded(|| overlays::ask(ask)).unwrap_or(0)
}

fn toast(title: String) -> u64 {
    let toast = ask_layer(LayerAsk::Toast {
        title,
        detail: None,
        kind: ToastKind::Info,
    });
    toast.try_into().unwrap_or(0)
}

impl Visit {
    pub fn set_display_active(&self, is_active: bool) {
        if let Err(error) = self.outside.set_display_active(is_active) {
            let trouble = Trouble::of_hresult(error.code().0);
            self.host.write(&trouble.line("display"));
        }
    }

    // ---- Notices

    pub fn toast(&self, words: &str) {
        toast(words.to_owned());
    }

    pub fn show_version_notice(&self, words: String) {
        self.outside.notice.set(toast(words));
    }

    pub fn hide_version_notice(&self) {
        let toast = self.outside.notice.get();
        ask_layer(LayerAsk::HideToast { toast });
    }

    // ---- The pages

    /// The page behind comes back. Nothing, when this player isn't on screen any more.
    pub fn leave_window(&self) {
        if is_on_screen(self.number) {
            tell_window(Event::PlayerLeft);
        }
    }

    /// The next episode's player takes this one's place, and has the same way back.
    pub fn open_next(&self, next: NextPlay, head_start: Option<Number>) {
        prepared::put_next(next, self.library.clone(), head_start);
        tell_window(Event::NextEpisode);
    }

    pub fn record_return(&self, series: Option<PlayedSeries>) {
        tell_window(Event::Played { series });
    }

    /// Its titles are read again: what was played counts in all of them.
    pub fn title_changed(&self) {
        self.session.memory.titles.note_change();
    }

    pub fn tracks_saved(&self, write: &TrackPreferenceWrite) {
        let tracks = SAVED_TRACKS.with_borrow_mut(|saved| {
            let tracks = choice_return_with(saved.as_ref(), &write.owner_id, write.kind);
            saved.insert(tracks).clone()
        });
        tell_window(Event::TracksSaved { tracks });
    }

    /// What waited for the visit's end goes on.
    pub fn finish_leave(&self, leave: Leave) {
        match leave {
            Leave::Suspended => _ = self.host.ask(&Ask::FinishSuspend),
            Leave::Background(leave) => closed(leave),
        }
    }
}
