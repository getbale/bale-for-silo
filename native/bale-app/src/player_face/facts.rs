//! What the host says of the film with every call: a plain copy, so that nothing is asked back.

/// What the player that shows the film does.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Media {
    #[default]
    None = 0,
    Opening = 1,
    Buffering = 2,
    Playing = 3,
    Paused = 4,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Facts {
    /// A clock that only goes forward.
    pub now_ms: i64,
    /// The film's own second.
    pub position: f64,
    /// NaN: not known.
    pub duration: f64,
    /// Where a seek that is on its way goes; NaN for none.
    pub skip_target: f64,
    pub rate: f64,
    /// The seconds since the viewer's midnight.
    pub day_seconds: f64,
    /// A [`Media`].
    pub media: u32,
    /// The bits below.
    pub flags: u32,
}

macro_rules! flags {
    ($($(#[$doc:meta])* $name:ident = $bit:literal as $ask:ident;)*) => {
        impl Facts {
            $($(#[$doc])* pub const $name: u32 = 1 << $bit;)*
            $($(#[$doc])* pub fn $ask(&self) -> bool { self.flags & Self::$name != 0 })*
        }
    };
}

flags! {
    /// The page is on screen and hasn't begun to shut down.
    ACTIVE = 0 as is_active;
    LEAVING = 1 as is_leaving;
    /// The viewer left the app.
    SUSPENDED = 2 as is_suspended;
    HAS_ATTEMPT = 3 as has_attempt;
    /// A seek can be asked for: one runs already, or the film plays.
    CAN_SEEK = 4 as can_seek;
    /// The film has shown its first picture in the player that is mounted.
    STARTED = 5 as is_started;
    /// The same, and nothing has failed since.
    IS_SHOWN = 6 as is_shown;
    SEEKING = 7 as is_seeking;
    /// The queue of skips is at work.
    SKIPPING = 8 as is_skipping;
    /// The error page is up.
    ERROR = 9 as has_error;
    /// The player's state is "loading".
    LOADING = 10 as is_loading;
    /// The player's state is "playing" or "paused".
    RUNNING = 11 as is_running;
    /// The film's end was reached.
    ENDED = 12 as has_ended;
    /// The system's animations are on.
    ANIMATIONS = 13 as animates;
    /// The version notice is still on screen.
    NOTICE_SHOWS = 14 as shows_version_notice;
    /// The host waits for the film: its loading, as the spinner has it.
    WAITS = 15 as waits;
    /// An attempt is being started.
    STARTING = 16 as is_starting;
    /// The state is "error".
    FAILED = 17 as has_failed;
    /// The host's element has the keyboard focus.
    HOST_FOCUSED = 18 as is_host_focused;
}

impl Facts {
    /// Before the host has filled them in: a player that is gone.
    pub fn unknown() -> Self {
        Self {
            now_ms: 0,
            position: 0.0,
            duration: f64::NAN,
            skip_target: f64::NAN,
            rate: 1.0,
            day_seconds: 0.0,
            media: 0,
            flags: 0,
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_active() && !self.is_leaving()
    }

    pub fn media(&self) -> Media {
        match self.media {
            1 => Media::Opening,
            2 => Media::Buffering,
            3 => Media::Playing,
            4 => Media::Paused,
            _ => Media::None,
        }
    }

    /// A length that says something.
    pub fn length(&self) -> Option<f64> {
        (self.duration.is_finite() && self.duration > 0.0).then_some(self.duration)
    }

    /// As the host has it, for the rules that judge it themselves.
    pub fn raw_length(&self) -> Option<f64> {
        (!self.duration.is_nan()).then_some(self.duration)
    }

    /// Where playback is heading: a seek in flight counts at its target.
    pub fn heading(&self) -> f64 {
        if self.skip_target.is_nan() {
            self.position
        } else {
            self.skip_target
        }
    }
}
