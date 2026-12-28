//! What the player hears of a film.

use bale_core::film_order::Failure;

#[cfg(all(windows, feature = "debug-probes"))]
use super::probes::FrameObserver;

/// Something happened to the film.
pub enum News {
    /// Its bytes can be read, and its clock begins at `starts_at` player seconds.
    ReaderOpened {
        starts_at: f64,
    },
    /// It has a picture and is paused. `subtitles`: the streams of subtitles whose decoder opened.
    Opened {
        subtitles: Vec<i32>,
    },
    /// It didn't open. `was_engine`: everything up to the engine did.
    NotOpened {
        failure: Failure,
        was_engine: bool,
    },
    /// The engine can't go on with an open film.
    Broke,
    /// The film's decoded pictures aren't what its plan promised, and none of them was shown.
    WrongPicture,
    /// It runs another way: [`super::Moment`] says which.
    Runs,
    PictureSize,
    /// On the performance counter's clock, in seconds.
    WaitBegan(f64),
    WaitEnded(f64),
    SeekLanded,
    SeekRefused(i32),
    Ended,
    Button(Button),
    Audio(Picked),
    #[cfg(all(windows, feature = "debug-probes"))]
    Observes(FrameObserver),
}

/// A button of the system's media controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Play,
    Pause,
    Forward,
    Back,
}

/// What became of the viewer's pick of an audio track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    /// It plays. `is_fed`: Media Foundation doesn't know of it.
    Plays {
        is_fed: bool,
    },
    /// The film has to be opened once more to play it. `from` plays until then.
    Reopens {
        from: usize,
    },
    Failed(Failure),
}
