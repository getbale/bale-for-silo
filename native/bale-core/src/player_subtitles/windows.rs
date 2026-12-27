//! Pictures of a .sup file on the server, a few minutes of the film at a time. The next window is fetched before the last
//! one ends, and a seek away from it takes its pictures off the screen until those of the new place are there.

use std::sync::Arc;

use super::clock::milliseconds;
use super::layer::{DrawingLayer, Overlay, Window};
use super::loads::{Running, Waiting};
use super::play::{Cancel, FetchError};
use super::results::Outcome;
use super::{Moment, PlayerSubtitles};
use crate::pgs_schedule::{self, PgsRange};
use crate::subtitle_stage::StagedSubtitle;

pub(super) struct Windows {
    address: String,
    token: u64,
    /// The film's length and its video's size, as the plan has them.
    duration: Option<f64>,
    video: (u32, u32),
    loaded: Option<PgsRange>,
    loading: Option<Loading>,
    /// After a failure nothing is fetched before this time of the console.
    retry_after_ms: i64,
}

/// A window on its way. Dropped, it is no longer wanted.
struct Loading {
    number: u64,
    range: PgsRange,
    cancel: Arc<Cancel>,
}

impl Drop for Loading {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl<L: DrawingLayer> PlayerSubtitles<L> {
    /// Only what fails here asks for another plan. A window that fails is fetched again.
    pub(super) fn start_windows(&mut self, address: String, moment: &Moment) {
        let Some(overlay) = self.ensure_overlay() else {
            return self.note_failure("pgs_overlay");
        };
        let token = self.next_picture_token();
        if overlay.call(|overlay| overlay.bind_pictures(token)) < 0 {
            return self.note_failure("pgs_bind");
        }
        let plan = self.mount.as_ref().and_then(|mount| mount.plan.as_ref());
        self.windows = Some(Windows {
            address,
            token,
            duration: plan.and_then(|plan| plan.duration),
            video: plan.map_or((0, 0), |plan| plan.video),
            loaded: None,
            loading: None,
            retry_after_ms: 0,
        });
        // Fetches the first window. The file's times are the film's.
        self.origin = 0.0;
        self.push_clock(moment, true);
    }

    /// Fetches the window for this place of the film, when it is time to.
    pub(super) fn refresh_windows(&mut self, moment: &Moment) {
        if !self.plays(moment) {
            return;
        }
        let (Some(windows), Some(overlay)) = (&mut self.windows, &self.overlay) else {
            return;
        };
        let plan = pgs_schedule::plan_refresh(
            moment.position,
            windows.duration,
            windows.loaded,
            windows.loading.as_ref().map(|loading| loading.range),
            moment.now_ms,
            windows.retry_after_ms,
        );
        if plan.cancel_loading {
            windows.loading = None;
            let is_window = |waiting: &Waiting| matches!(waiting, Waiting::Window(..));
            self.loads.waiting.retain(|waiting| !is_window(waiting));
        }
        if !plan.start_fetch {
            return;
        }
        if plan.clear_loaded {
            overlay.call(|overlay| overlay.bind_pictures(0));
            overlay.call(|overlay| overlay.bind_pictures(windows.token));
            windows.loaded = None;
        }
        self.fetch_window(plan.fetch_range);
    }

    fn fetch_window(&mut self, range: PgsRange) {
        let play = self.mount.as_ref().and_then(|mount| mount.play.clone());
        let (Some(play), Some(windows)) = (play, &self.windows) else {
            return;
        };
        let address = windows.address.clone();
        let cancel = Arc::new(Cancel::default());
        let stop = cancel.clone();
        let number = self.start_job(move |owed| {
            owed.give(Outcome::Window(play.fetch_window(&address, range, &stop)));
        });
        if let Some(windows) = &mut self.windows {
            windows.loading = Some(Loading {
                number,
                range,
                cancel,
            });
        }
    }

    pub(super) fn finish_window_fetch(
        &mut self,
        number: u64,
        fetched: Result<StagedSubtitle, FetchError>,
        moment: &Moment,
    ) {
        if self.loading_window(number).is_none() {
            return;
        }
        match fetched {
            Ok(data) => self.load(Waiting::Window(number, data), moment),
            Err(error) => self.window_failed(error, moment),
        }
    }

    fn loading_window(&self, number: u64) -> Option<&Loading> {
        let loading = self.windows.as_ref()?.loading.as_ref();
        loading.filter(|loading| loading.number == number)
    }

    fn window_failed(&mut self, error: FetchError, moment: &Moment) {
        let plays = self.plays(moment);
        if let Some(windows) = &mut self.windows {
            windows.loading = None;
            if plays {
                windows.retry_after_ms = pgs_schedule::retry_after_ms(moment.now_ms);
            }
        }
        if plays || error != FetchError::ENDED {
            self.log_failure("pgs_fetch", error.0);
        }
    }

    /// Its turn has come.
    pub(super) fn decode_window(
        &mut self,
        window: u64,
        data: StagedSubtitle,
    ) -> Option<(u64, Running)> {
        let end = milliseconds(self.loading_window(window)?.range.end);
        let video = self.windows.as_ref()?.video;
        let decode = self.layer.window_decoder();
        let number = self.start_job(move |owed| {
            let pictures = decode(data.text(), end, video);
            // The file is large, and of no use to anybody now.
            drop(data);
            owed.give(Outcome::Decoded(pictures));
        });
        Some((number, Running::Window(window)))
    }

    /// The new window replaces the old one whole.
    pub(super) fn finish_window(
        &mut self,
        number: u64,
        pictures: Option<L::Window>,
        moment: &Moment,
    ) {
        if self.loading_window(number).is_none() {
            return;
        }
        let Some(pictures) = pictures else {
            return self.window_failed(FetchError::INVALID, moment);
        };
        let plays = self.plays(moment);
        let Some(windows) = &mut self.windows else {
            return;
        };
        let range = windows.loading.take().map(|loading| loading.range);
        if !plays {
            return;
        }
        let result = pictures.bind(windows.token, milliseconds(moment.position));
        if result < 0 {
            windows.retry_after_ms = pgs_schedule::retry_after_ms(moment.now_ms);
            return self.log_failure("pgs_bind", result);
        }
        windows.loaded = range;
        windows.retry_after_ms = 0;
        self.lay_out();
        self.push_clock(moment, true);
        self.log("player: subtitles mode=render format=sup windowed=1");
    }
}
