//! What the face has the host do, in its order, before the host goes on with what it called the face for.

use std::sync::Arc;
use std::time::Duration;

use bale_core::catalog::address::Address;
use bale_core::catalog::title::Title;
use bale_core::title_choice::Launch;

use super::calls::Call;
use crate::host::PlayedSeries;

#[derive(Clone, Debug)]
pub enum Request {
    Log(String),
    /// The queue of skips goes to this second of the film.
    SeekTo(f64),
    /// A skip reached the film's end: it stops where it is, and counts as ended here.
    EndAt(f64),
    /// Play or pause; the word says in the log which way it came.
    Toggle(&'static str),
    PickAudio(i32),
    /// -1 for off, and below that a channel of closed captions.
    PickSubtitle(i32),
    AnswerPill(PillAnswer),
    Retry,
    /// Back to the page the player was opened from.
    Leave,
    /// The series' page goes on with this episode. None: no episode played.
    RecordReturn(Option<PlayedSeries>),
    /// The server can begin with what every start waits for; the next episode follows.
    BeginStart,
    /// It doesn't follow after all: nothing takes what that began.
    DropStart,
    /// The host reads the playback's figures and hands them over ([`super::PlayerFace::figures`]) before it goes on.
    ReadFigures,
    PlayNext(Box<NextPlay>),
    /// The next episode can't be had: back to the page the player was opened from, as things stand.
    GiveUp,
    /// The subtitles make room for the controls, or come back, within this many milliseconds.
    CoverSubtitles {
        is_covered: bool,
        milliseconds: u32,
    },
    HideSubtitles(bool),
    /// The host's element with the drawing: whether it is on screen, and whether focus can go there.
    ShowHost(bool),
    LetHostFocus(bool),
    FocusHost,
    FocusPage,
    /// What Narrator says now.
    Announce(String),
    Toast(&'static str),
    ShowVersionNotice(String),
    HideVersionNotice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillAnswer {
    /// Lower or restore the quality, whichever the pill offers.
    Primary,
    Keep,
    Back,
}

#[derive(Clone, Debug)]
pub struct NextPlay {
    pub title: Arc<Title>,
    pub launch: Launch,
    /// The last episode its file plays, as the season's list has it.
    pub episode_number_end: Option<i64>,
    /// What the page behind goes on with, if the viewer goes back before the next player is there.
    pub played: Option<PlayedSeries>,
}

/// One thing to be done after a call into the face.
#[derive(Debug)]
pub enum Step {
    /// By the host, before anything else happens.
    Ask(Request),
    /// Away from the UI thread; its answer comes to [`super::PlayerFace::answered`].
    Call(Call),
    /// The picture's file comes to [`super::PlayerFace::picture`].
    Picture(Picture, Address),
    /// The time is up at [`super::PlayerFace::waited`].
    Wait(Timer, Duration),
}

/// What a picture is for. One that comes too late finds nothing that waits for its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    Backdrop { start: u32 },
    Logo { start: u32 },
    Still { card: u32 },
    Chapter { shelf: u32, index: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timer {
    /// The start screen has faded out.
    StartFaded { start: u32 },
}
