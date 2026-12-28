//! Where a film opens.

use serde::Serialize;

use super::{MediaOptions, Question, Settings, overrides::OpenAt};

/// In player seconds: the last keyframe between `from` and `to`, or exactly `place` when there is none. From a keyframe
/// the picture comes at once. Anywhere else the decoder first works through the film since the last one: 1.5 s instead of
/// 0.15 s on the console (docs/player-plan.md, "A film opens where it plays").
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct StartWindow {
    pub place: f64,
    pub from: f64,
    pub to: f64,
}

impl StartWindow {
    pub fn exact(place: f64) -> Self {
        Self {
            place,
            from: place,
            to: place,
        }
    }

    /// A resume starts 7 s before where the viewer stopped, to show what went before; 4 to 12 s do that as well.
    pub fn resume(place: f64) -> Self {
        Self {
            place,
            from: (place - 5.0).max(0.0),
            to: place + 3.0,
        }
    }
}

/// How long the engine is told that a forward-only film lasts: from where it begins to the end of the title. The engine
/// ends where it was told to when it loaded, and FFmpeg only guesses from what it has read by then.
pub fn rest_of(title: Option<f64>, begins: f64) -> Option<f64> {
    let title = title.filter(|seconds| *seconds > 0.0)?;
    Some((title - begins).max(1.0))
}

impl Question {
    pub(super) fn window(&self) -> StartWindow {
        let open_at = self.overrides.as_ref().and_then(|debug| debug.open_at);
        let resumes = match open_at {
            Some(OpenAt::Window) => true,
            Some(OpenAt::Exact) => false,
            _ => self.resumes,
        };
        if resumes {
            StartWindow::resume(self.place)
        } else {
            StartWindow::exact(self.place)
        }
    }

    /// Opens the source where the mount plays (wrapper bale.146), before it gives its first picture. Otherwise the engine
    /// first reads and shows itself the film's beginning, and then jumps. False: the player has to seek there.
    pub(super) fn open_at_start(&self, settings: &mut Settings) -> bool {
        // A paused start still seeks: its position is read from the player's clock at once, which stays at 0 until the
        // first picture when the source opens at its place by itself.
        if self.stream.is_forward_only() || self.place <= 0.0 || self.paused {
            return false;
        }
        let window = self.window();
        // Software video lands on a keyframe wherever it goes: any before the place will do. 0 would mean unset.
        let from = if settings.fast_seek {
            0.001
        } else {
            window.from
        };
        let options = &mut settings.options;
        options.set("bale_start_ms", milliseconds(window.place));
        options.set("bale_start_from_ms", milliseconds(from));
        options.set("bale_start_to_ms", milliseconds(window.to));
        match self.overrides.as_ref().and_then(|debug| debug.open_at) {
            Some(OpenAt::Seek) => options.set("bale_start_mode", "1"),
            Some(OpenAt::Off) => forget_start(options),
            _ => return true,
        }
        false
    }
}

fn forget_start(options: &mut MediaOptions) {
    for key in ["bale_start_ms", "bale_start_from_ms", "bale_start_to_ms"] {
        options.remove(key);
    }
}

fn milliseconds(seconds: f64) -> String {
    format!("{:.0}", (seconds * 1000.0).round_ties_even())
}
