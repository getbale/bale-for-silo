//! What the player asks of its page in C#, which has what only XAML and .NET have: the elements and their sizes, the focus,
//! the switch of HDMI, and .NET's own leases. As JSON; the number that comes with a question comes back with its [`Answer`].

use bale_core::display::requires_hdr10;
use bale_core::playback_plan::{EffectiveRecipe, PlaybackPlan, PlaybackSource};
use serde::{Deserialize, Serialize};

use crate::player_stats::plan_frame_rate;

#[cfg(any(test, feature = "debug-probes"))]
pub mod debug;
#[cfg(any(test, feature = "debug-probes"))]
pub mod debug_file;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask<'a> {
    // ---- With an answer
    /// The menus give up their memory, and what .NET still holds of the last film is freed. `true`: in the time a start waits.
    FreeMemory,
    /// HDMI goes to HDR10. `true`: it did.
    EnableHdr,
    /// A debug build has it go by the film.
    MatchDisplay(DisplayWish),
    /// It goes back to what it was before the player switched it.
    RestoreDisplay,
    /// What the debug server's file is, whose reader is open.
    #[cfg(any(test, feature = "debug-probes"))]
    ProbeFile {
        film: u64,
    },

    // ---- At once, with what it returns
    /// Makes the element for the controls and opens their layer in it (`bale_player_open_layer`): a [`Layer`].
    OpenLayer,
    CloseLayer,
    /// Makes the element that a film shows in, and lends its visual (`bale_player_show_film`).
    ShowPicture {
        film: u64,
    },
    /// It goes, with everything in it.
    HidePicture {
        film: u64,
    },
    /// Makes the element for an error screen, above the film, and lends its visual (`bale_player_open_error`).
    OpenError,
    CloseError,
    /// The debug server's switches (`bale_player_debug_settings`).
    #[cfg(any(test, feature = "debug-probes"))]
    DebugSettings,
    /// How the next film hangs, once: 1 as it opens, 2 when it has opened.
    #[cfg(any(test, feature = "debug-probes"))]
    TakeHang,
    /// 1: the next seek never lands, once.
    #[cfg(any(test, feature = "debug-probes"))]
    TakeSeekHang,

    // ---- To be done
    /// The element with the controls: whether it is on screen, and whether the focus can go there.
    ShowHost {
        is_shown: bool,
    },
    LetHostFocus {
        takes_focus: bool,
    },
    FocusHost,
    FocusPage,
    /// What Narrator says of the element with the controls.
    Announce {
        name: &'a str,
    },
    HideSubtitles {
        is_hidden: bool,
    },
    /// What Narrator has to say of the page. One with a name takes the focus.
    NamePage {
        name: &'a str,
    },
    /// The memory for films is the player's from now on.
    TakeResources,
    EndResources,
    /// .NET puts off its long collections.
    TakeGcLease,
    EndGcLease,
    /// .NET frees what it holds of a film, beside everything else.
    FreePlaybackMemory,
    /// What the player keeps while it is idle goes back to the system.
    ReleaseIdleMemory,
    /// Windows needn't wait for the player any longer.
    FinishSuspend,
    /// Nothing more comes from this player.
    Over,

    // ---- For the debug server
    /// A command's answer: an HTTP status and a text.
    #[cfg(any(test, feature = "debug-probes"))]
    Reply {
        number: u64,
        status: &'a str,
        body: &'a str,
    },
    /// Another film is about to open: what the decoders said of the last one doesn't count any more.
    #[cfg(any(test, feature = "debug-probes"))]
    FilmComes,
    /// rav1g is to decode it.
    #[cfg(any(test, feature = "debug-probes"))]
    Rav1gComes,
    /// Its picture is there, in surfaces of bale_gpu's format.
    #[cfg(any(test, feature = "debug-probes"))]
    PictureThere {
        film: u64,
        format: u32,
    },
    /// bale_gpu's own observer of its samples, by its address. The page reads it, and destroys it before the film's picture
    /// goes.
    #[cfg(any(test, feature = "debug-probes"))]
    ObserveFrames {
        film: u64,
        observer: u64,
    },
    /// A seek runs in it, or is over: the frames of one don't count.
    #[cfg(any(test, feature = "debug-probes"))]
    NoteSeek {
        film: u64,
        runs: bool,
    },
    /// Its engine is closed. The line about how smoothly it played, but for what only .NET read of the decoders, which goes
    /// between the two.
    #[cfg(any(test, feature = "debug-probes"))]
    Smoothness {
        begins: &'a str,
        ends: &'a str,
        frame_rate: Option<f64>,
    },
    /// The statistics were read: the page completes the rows, and shows them if its pane is up (`bale_player_debug_pane`).
    #[cfg(any(test, feature = "debug-probes"))]
    Figures(debug::Figures<'a>),
}

/// What the display is to be switched to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DisplayWish {
    pub hdr10: bool,
    /// None: the plan doesn't say.
    pub frame_rate: Option<f64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

impl DisplayWish {
    pub fn of(plan: &PlaybackPlan) -> Self {
        let is_original = (plan.delivery.as_deref())
            .is_some_and(|delivery| delivery.eq_ignore_ascii_case("original_http"));
        let made = plan.effective_recipe.as_ref().filter(|_| !is_original);
        let source = plan.source.as_ref();
        let of_made = |read: fn(&EffectiveRecipe) -> Option<i64>| made.and_then(read);
        let of_source = |read: fn(&PlaybackSource) -> Option<i64>| source.and_then(read);
        Self {
            hdr10: requires_hdr10(plan),
            frame_rate: plan_frame_rate(plan).filter(|rate| rate.is_finite()),
            width: of_made(|made| made.width).or_else(|| of_source(|source| source.width)),
            height: of_made(|made| made.height).or_else(|| of_source(|source| source.height)),
        }
    }
}

/// What became of the wish for a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// The page has no size yet.
    NoRoom,
    Open,
    Failed,
}

impl From<i32> for Layer {
    fn from(answer: i32) -> Self {
        match answer {
            1 => Self::NoRoom,
            2 => Self::Open,
            _ => Self::Failed,
        }
    }
}

/// What the page says to a question. Each gets one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Done,
    Is(bool),
    /// With .NET's number for it.
    Failed(i32),
}

/// What only the page knows of a visit as it opens.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Opening {
    /// How the viewer's region writes the time.
    pub clock: bale_core::calendar_calls::clock::Region,
}

#[cfg(test)]
mod tests;
