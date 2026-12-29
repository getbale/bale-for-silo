//! What a film says of itself: its state now, its reads, and its news.

use bale_core::film_order::Failure;

use super::order::Number;
use crate::player_face::facts::Media;

/// Where a film's reader begins, and how far into the film it is needed at once. Player seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilmStart {
    /// The play whose plan names the file. 0: a debug file's.
    pub play: Number,
    pub place: f64,
    pub needed_to: f64,
}

/// A film as it is now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilmNow {
    pub media: Media,
    /// The player's clock.
    pub position: f64,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub is_rav1g: bool,
    /// It comes as packets from HuitzilAV, and the connection didn't end them.
    pub packets_may_be_the_reason: bool,
}

impl Default for FilmNow {
    fn default() -> Self {
        Self {
            media: Media::None,
            position: 0.0,
            duration: f64::NAN,
            width: 0,
            height: 0,
            is_rav1g: false,
            packets_may_be_the_reason: false,
        }
    }
}

/// What a film's reader has fetched so far.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reads {
    /// A file that can be read anywhere: its last read failed for good, and the player's clock past it isn't the film's.
    pub has_given_up: bool,
    /// One response, forwards only.
    pub forward: Option<ForwardReads>,
    pub downloaded: Option<i64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForwardReads {
    /// The server sent all of it.
    pub is_complete: bool,
    /// The connection broke, and it goes no further.
    pub has_broken: bool,
    /// From its start to its end there was no media in it.
    pub has_no_media: bool,
    /// The bytes of its segments and how long they took to arrive.
    pub transferred: i64,
    pub transfer_us: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FilmNews {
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
    /// The engine can't go on with an open film. It says no more.
    Broke,
    WrongPicture,
    /// Its state changed.
    Runs,
    PictureSize,
    SeekLanded,
    SeekRefused(i32),
    Ended,
    Button(Button),
    Audio(AudioPick),
}

/// A button of the system's media controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Play,
    Pause,
    Forward,
    Back,
}

/// What became of a pick of an audio track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioPick {
    /// It plays. `is_fed`: in the stream that played already.
    Plays {
        is_fed: bool,
    },
    /// The film has to be opened anew for it. `from`: the track that played.
    Reopens {
        from: Option<i32>,
    },
    Failed {
        is_decoder: bool,
    },
}
