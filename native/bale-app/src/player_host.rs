//! What the player asks of the program, which has its place on screen: the places of what it draws and their sizes, the focus,
//! the switch of HDMI, and the memory for films.

#[cfg(any(test, feature = "debug-probes"))]
pub mod debug;
#[cfg(any(test, feature = "debug-probes"))]
pub mod debug_file;
#[cfg(any(test, feature = "debug-probes"))]
mod display_wish;

#[cfg(any(test, feature = "debug-probes"))]
pub use display_wish::DisplayWish;

/// What it asks with a number, which comes back with the [`Answer`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Question {
    /// The menus give up their memory, and what the program still holds of the last film is freed. `true`: in the time a start
    /// waits.
    FreeMemory,
    /// HDMI goes to HDR10. `true`: it did.
    EnableHdr,
    /// A debug build has it go by the film.
    #[cfg(any(test, feature = "debug-probes"))]
    MatchDisplay(DisplayWish),
    /// It goes back to what it was before the player switched it.
    RestoreDisplay,
}

/// What it has done at once, without an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask<'a> {
    /// The controls' layer goes, with its place.
    CloseLayer,
    /// Makes the place that a film shows in, and lends its visual.
    ShowPicture {
        film: u64,
    },
    /// It goes, with everything in it.
    HidePicture {
        film: u64,
    },
    /// Makes the place for an error screen, above the film, and lends its visual.
    OpenError,
    CloseError,
    /// The place of the controls: whether it is on screen, and whether the focus can go there.
    ShowHost {
        is_shown: bool,
    },
    LetHostFocus {
        takes_focus: bool,
    },
    FocusHost,
    FocusPage,
    /// What Narrator says of the controls.
    Announce {
        name: &'a str,
    },
    HideSubtitles {
        is_hidden: bool,
    },
    /// What Narrator has to say of the player itself. With a name it takes the focus.
    NamePage {
        name: &'a str,
    },
    /// The memory for films is the player's from now on.
    TakeResources,
    EndResources,
    /// What the player keeps while it is idle goes back to the system.
    ReleaseIdleMemory,
    /// Windows needn't wait for the player any longer.
    FinishSuspend,
    /// Nothing more comes from this player.
    Over,
}

/// What became of the wish for a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// The window has no size yet.
    NoRoom,
    Open,
    Failed,
}

/// What only the program knows of a visit as it opens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opening {
    /// How the viewer's region writes the time.
    pub clock: bale_core::calendar_calls::clock::Region,
}

#[cfg(test)]
mod tests;
