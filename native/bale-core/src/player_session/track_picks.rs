//! The tracks that the viewer picked in the player and that no plan has played yet. Once one plays a pick, it is remembered for
//! the film or the series, as a pick on the title's page is, so that the next start keeps it.
//!
//! TvPlayerViewModel.kt does the same: rememberSeriesAudioChoice and rememberSeriesSubtitleChoice hold the pick, and
//! sendCommittedSeriesWrites saves it. A change that the server refuses or that fails is therefore never the viewer's choice.
//! Neither is a track that the server or the player chose by itself: it doesn't come here. Off is a choice like any other. The
//! server may burn the subtitle into the picture: that plays the pick too.

use serde::Serialize;

use crate::playback_plan::PlaybackPlan;
use crate::track_preferences::{
    PlayedTitle, PlayerTrackKind, PlayerTrackPick, PlayerTrackPlayed, player_plays,
    player_write_for,
};

/// One waits of each kind at most: a newer pick takes the place of the one before.
#[derive(Default)]
pub struct TrackPicks {
    audio: Option<Waiting>,
    subtitle: Option<Waiting>,
    picked: u64,
}

struct Waiting {
    number: u64,
    pick: PlayerTrackPick,
}

/// What the player hears of a pick.
#[derive(Debug, PartialEq, Serialize)]
pub struct Picked {
    /// By which the pick is refused.
    pub pick: u64,
    /// The plan that plays has this track already: there is nothing to change, only to remember.
    pub is_playing: bool,
}

impl TrackPicks {
    pub fn pick(&mut self, pick: PlayerTrackPick, plan: &PlaybackPlan) -> Picked {
        self.picked += 1;
        let is_playing = player_plays(&pick, plan, Some(&pick.file_id));
        let number = self.picked;
        let kind = pick.kind;
        *self.waiting(kind) = Some(Waiting { number, pick });
        Picked {
            pick: number,
            is_playing,
        }
    }

    /// The change that this pick asked for didn't come about. A newer pick stays.
    pub fn refuse(&mut self, number: u64) {
        for waiting in [&mut self.audio, &mut self.subtitle] {
            waiting.take_if(|waiting| waiting.number == number);
        }
    }

    /// The picks that `plan` plays, each once, with what remembers them. The others wait for a later plan, which asks for them
    /// too. `file_id`: the file of the start, for a plan that names none.
    pub fn take_played(
        &mut self,
        title: &PlayedTitle,
        plan: &PlaybackPlan,
        file_id: &str,
    ) -> Vec<PlayerTrackPlayed> {
        let plays = |waiting: &mut Waiting| player_plays(&waiting.pick, plan, Some(file_id));
        let picks = [&mut self.audio, &mut self.subtitle];
        let played = picks.into_iter().filter_map(|pick| pick.take_if(plays));
        let remembered = played.map(|Waiting { pick, .. }| PlayerTrackPlayed {
            kind: pick.kind,
            write: player_write_for(title, plan, &pick, Some(file_id)),
        });
        remembered.collect()
    }

    fn waiting(&mut self, kind: PlayerTrackKind) -> &mut Option<Waiting> {
        match kind {
            PlayerTrackKind::Audio => &mut self.audio,
            PlayerTrackKind::Subtitle => &mut self.subtitle,
        }
    }
}
