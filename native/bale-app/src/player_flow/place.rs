//! Where the film is, and what the controls and the subtitles are told of it.

use bale_core::player_subtitles::Moment;

use super::films::{FilmNow, Reads};
use super::world::{SubtitleAnswer, SubtitleCall};
use super::{PlayerFlow, Shows, Turn};
use crate::player_face::facts::{Facts, Media};

/// The engine's length and its clock at the end can differ by as much. Seconds.
const AT_THE_END: f64 = 0.5;

/// The player's clock is no place of the film: it runs on to an end that isn't the film's after a failed read, and jumps to
/// the film's length once it has played all of a stream that broke off.
fn has_lost_its_place(reads: &Reads, now: &FilmNow) -> bool {
    let is_cut_off = reads.forward.is_some_and(|stream| !stream.is_complete);
    reads.has_given_up || is_cut_off && now.position >= now.duration - AT_THE_END
}

impl PlayerFlow {
    /// Where the film is, in its own seconds. Without a clock to go by, it is where it was last.
    pub(super) fn read_position(&mut self, turn: &Turn<'_>) -> f64 {
        let Some(attempt) = self.attempt.as_mut() else {
            return self.position;
        };
        if let Some(ended) = attempt.ended_at {
            attempt.position = ended;
        } else if let Some(media) = attempt.media.as_ref().filter(|m| m.is_open && m.has_player)
            && let now = turn.world.film(media.number)
            && !has_lost_its_place(&turn.world.reads(media.number), &now)
            // A source that opens where the film plays puts the clock there with its first picture.
            && (media.has_started || !media.opens_at_start)
            && let Some(source) = media.timeline.source_for(now.position)
        {
            attempt.position = source;
        }
        self.position = attempt.position;
        self.position
    }

    /// The film goes on from here, before it has a clock.
    pub(super) fn set_position(&mut self, position: f64) {
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.position = position;
        }
        self.position = position;
    }

    /// What the film does. Nothing, before everything after its reader was asked to open.
    pub(super) fn media(&self, turn: &Turn<'_>) -> Media {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        media
            .filter(|media| media.has_player)
            .map_or(Media::None, |media| turn.world.film(media.number).media)
    }

    /// The film is paused, or opens so.
    pub(super) fn is_paused(&self, turn: &Turn<'_>) -> bool {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        media.is_some_and(|media| {
            if media.is_open && media.has_player {
                turn.world.film(media.number).media == Media::Paused
            } else {
                media.starts_paused
            }
        })
    }

    /// What the controls go by, but for what only the page knows.
    pub fn facts(&mut self, turn: &Turn<'_>) -> Facts {
        let position = self.read_position(turn);
        Facts {
            now_ms: turn.ms,
            position,
            duration: self.duration.unwrap_or(f64::NAN),
            skip_target: self.skips.target.unwrap_or(f64::NAN),
            media: self.media(turn),
            flags: self.visit_flags() | self.film_flags(),
            ..Facts::unknown()
        }
    }

    fn visit_flags(&self) -> u32 {
        let shows = match self.shows {
            Shows::Loading => Facts::LOADING,
            Shows::Playing | Shows::Paused => Facts::RUNNING,
            Shows::Error => Facts::FAILED,
            Shows::Buffering => 0,
        };
        shows
            | flags([
                (self.is_active, Facts::ACTIVE),
                (self.is_leaving, Facts::LEAVING),
                (self.is_suspended, Facts::SUSPENDED),
                (self.has_error, Facts::ERROR),
                (self.is_loading, Facts::WAITS),
                (self.is_starting, Facts::STARTING),
            ])
    }

    fn film_flags(&self) -> u32 {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        flags([
            (self.attempt.is_some(), Facts::HAS_ATTEMPT),
            (self.can_seek(), Facts::CAN_SEEK),
            (media.is_some_and(|m| m.has_started), Facts::STARTED),
            (media.is_some_and(|m| m.is_shown()), Facts::IS_SHOWN),
            (self.is_seeking, Facts::SEEKING),
            (self.skips.is_running, Facts::SKIPPING),
            (self.quality.has_ended, Facts::ENDED),
        ])
    }

    /// The film's clock, as the subtitles go by it.
    pub fn moment(&mut self, turn: &Turn<'_>) -> Moment {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        let timeline_offset = media.map_or(0.0, |media| media.timeline.offset);
        let current = media.filter(|media| !media.has_failed && self.is_current(media.number));
        let mount = current.map_or(0, |media| media.number);
        let has_clock = current.is_some_and(|media| media.is_open && media.has_player);
        let position = if has_clock {
            self.read_position(turn)
        } else {
            self.position
        };
        Moment {
            mount,
            now_ms: turn.ms,
            position,
            rate: 1.0,
            timeline_offset,
            // Only once the clock really moves, not while the film loads.
            is_playing: has_clock && self.shows == Shows::Playing,
            is_seeking: self.is_seeking,
        }
    }

    pub(super) fn subtitles(&mut self, turn: &mut Turn<'_>, call: SubtitleCall) -> SubtitleAnswer {
        let now = self.moment(turn);
        turn.world.subtitles(call, now)
    }

    /// The subtitles hear where the film is. A jump has to be `forced`: what changes nothing goes no further.
    pub(super) fn tell_subtitles_clock(&mut self, turn: &mut Turn<'_>, is_forced: bool) {
        if self.subtitles(turn, SubtitleCall::Clock { is_forced }).is() {
            self.show_tracks(turn);
        }
    }
}

fn flags<const N: usize>(all: [(bool, u32); N]) -> u32 {
    let on = all.into_iter().filter(|(is_on, _)| *is_on);
    on.fold(0, |flags, (_, bit)| flags | bit)
}
