//! What the debug server does with the player, and what it has the player do differently. A viewer's build sets none of it.

use std::sync::Arc;

use bale_core::catalog::title::Title;
use bale_core::dotnet::is_blank;
use bale_core::playback_closed_captions as captions;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::playback_stats::labels::trimmed_number;
use bale_core::{seek_watchdog, start_budget};

use super::adoption::check_playable;
use super::beside::Beside;
use super::debug_file::DebugRoute;
use super::leaving::AfterEnd;
use super::order::{Number, Order, Question};
use super::playback_control::{self, BUSY, CONFLICT, Control, OK};
use super::recovering::Failed;
use super::seeking::{self, Outcome, Seek};
use super::world::{SubtitleAnswer, SubtitleCall};
use super::{PlayerFlow, Turn};
use crate::player_face::facts::Media;
use crate::player_host::DisplayWish;

const LOGS_READS_EVERY: i64 = 5_000;

/// Who waits for a command's answer.
pub(super) type Asker = Number;

/// What only a debug build's flows ask of the player.
pub trait DebugWorld {
    /// What the debug server has set. An attempt keeps those that it began with.
    fn debug(&self) -> Switches;
    /// A hang that the debug server asked for once.
    fn take_hang(&mut self) -> Option<Hang>;
    /// The next seek never lands, once.
    fn take_seek_hang(&mut self) -> bool;
    /// A debug file has told what it is.
    fn take_debug_title(&mut self, title: Arc<Title>);
    /// `; rav1g=…` for a debug file in AV1.
    fn rav1g_trouble(&self) -> Option<String>;
    /// The closed captions' readout.
    fn describe_captions(&self, film: Option<String>) -> String;
}

/// What the debug server has set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Switches {
    pub start_budget_ms: i64,
    pub seek_watchdog_ms: i64,
    /// A plan in HDR plays without the display's HDR10 mode.
    pub pretends_hdr: bool,
    pub matches_frame_rate: bool,
    /// `av1-claim`, for what is said of a debug file.
    pub av1_claim: i32,
    /// Whether films may open beside their place. None: as in a viewer's build.
    pub opens_near: Option<bool>,
}

impl Default for Switches {
    fn default() -> Self {
        Self {
            start_budget_ms: start_budget::BUDGET_MS,
            seek_watchdog_ms: seek_watchdog::BUDGET_MS,
            pretends_hdr: false,
            matches_frame_rate: false,
            av1_claim: 2160,
            opens_near: None,
        }
    }
}

/// How a mount hangs, once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hang {
    /// It never finishes opening.
    Open,
    /// It never says that it has opened.
    Ready,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Control(Control),
    Seek {
        seconds: f64,
        pauses: bool,
    },
    PickAudio(i32),
    /// A channel of closed captions, or None for off.
    PickCaptions(Option<u32>),
    /// The film fails now.
    Fail,
    /// The buffering controller hears a wait that isn't there.
    Stall(i64),
    /// The visit ends as with Back, but the player stays on screen.
    Stop,
}

#[derive(Default)]
pub struct DebugState {
    /// As they were when the attempt began.
    pub switches: Switches,
    /// What the debug server says of a file that plays without a server.
    pub diagnostics: String,
    /// Why a start by the debug server failed.
    pub failure: Option<(&'static str, String)>,
    /// What became of a pick of an audio track: local, feed, reopened or replanned.
    track_outcome: Option<&'static str>,
    /// The track that was picked, in words, and whether it played already.
    picked: Option<(String, bool)>,
    /// Why a debug file doesn't play although it opened.
    pub refused: Option<String>,
    /// The film that the engine refused.
    pub refused_film: Option<u64>,
    pub route: Option<DebugRoute>,
    /// The newest film's, if it hangs.
    hang: Option<(u64, Hang)>,
    /// The film whose frames aren't counted, because a seek runs.
    seeking_film: Option<u64>,
    ranges_logged_at: i64,
    replies: Vec<Reply>,
}

/// It goes out once the places that were on their way are told: a script that has its answer finds the place on the server.
struct Reply {
    number: Number,
    status: &'static str,
    body: String,
}

pub const NO_PIPELINE: &str = "no active player pipeline\n";
const NO_FAILURE_SAID: &str = "Playback failed\n";

impl PlayerFlow {
    pub(super) fn debug_command(&mut self, turn: &mut Turn<'_>, number: Number, command: Command) {
        match command {
            Command::Control(control) => {
                self.enter_control(turn, control, playback_control::By::DebugServer(number));
            }
            Command::Seek { seconds, pauses } => {
                let seek = Seek::new(seconds, pauses, seeking::By::DebugServer(number));
                self.enter_seek(turn, seek);
            }
            Command::PickAudio(track) => self.debug_pick_audio(turn, number, track),
            Command::PickCaptions(channel) => self.debug_pick_captions(turn, number, channel),
            Command::Fail => self.debug_fail(turn, number),
            Command::Stall(ms) => self.debug_stall(turn, number, ms),
            Command::Stop => self.end_visit(turn, Some(AfterEnd::Reply(number))),
        }
    }

    pub(super) fn reply(&mut self, number: Number, status: &'static str, body: impl Into<String>) {
        let body = body.into();
        self.debug.replies.push(Reply {
            number,
            status,
            body,
        });
    }

    /// A place is on its way to the server.
    fn is_posting(&self) -> bool {
        let mut pending = self.pending.values();
        pending.any(|pending| matches!(pending.what, Beside::Post(_)))
    }

    pub(super) fn send_debug_replies(&mut self, turn: &mut Turn<'_>) {
        if self.debug.replies.is_empty() || self.is_posting() {
            return;
        }
        for reply in std::mem::take(&mut self.debug.replies) {
            let (status, body) = (reply.status.to_owned(), reply.body);
            (turn.world).order(Order::Reply(reply.number, status, body));
        }
    }

    fn debug_fail(&mut self, turn: &mut Turn<'_>, number: Number) {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        let film = media
            .filter(|media| media.has_player && !media.has_failed)
            .map(|media| media.number);
        let Some(film) = film.filter(|film| self.is_current(*film)) else {
            return self.reply(number, CONFLICT, NO_PIPELINE);
        };
        let failed = Failed {
            hresult: 0xC00D_5212_u32.cast_signed(),
            is_decoder: true,
            ..Failed::default()
        };
        self.queue_failure(turn, film, failed);
        self.reply(number, OK, "");
    }

    fn debug_pick_captions(&mut self, turn: &mut Turn<'_>, number: Number, channel: Option<u32>) {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        let sound = media.filter(|media| media.has_opened && !media.has_failed);
        if !sound.is_some_and(|media| self.is_current(media.number)) {
            return self.reply(number, CONFLICT, NO_PIPELINE);
        }
        if let Some(channel) = channel
            && !self.has_captions(turn, channel)
        {
            let captions = self.describe_captions(turn);
            let body = format!(
                "no closed captions found on cc{channel} of this playback yet\nCaptions: {captions}\n"
            );
            return self.reply(number, CONFLICT, body);
        }
        let row = channel.and_then(captions::track_index_of).unwrap_or(-1);
        self.pick_subtitle(turn, row, Some(number));
    }

    fn has_captions(&mut self, turn: &mut Turn<'_>, channel: u32) -> bool {
        match self.subtitles(turn, SubtitleCall::Captions) {
            SubtitleAnswer::Captions(captions) => captions.found & (1 << (channel - 1)) != 0,
            _ => false,
        }
    }

    /// The channels that the play offers and the one that is picked, and the film's decoder.
    pub fn describe_captions(&self, turn: &Turn<'_>) -> String {
        let Some(attempt) = self.attempt.as_ref() else {
            return "offered=no picked=no decoder=none (no mount)".to_owned();
        };
        let film = attempt.media.as_ref().map(|media| {
            let route = if media.route.use_ffmpeg {
                "ffmpeg"
            } else {
                "windows"
            };
            let codec = media.route.video_codec.as_deref().unwrap_or("unknown");
            format!("route={route} codec={codec}")
        });
        turn.world.describe_captions(film)
    }

    /// `bale-debug.sh audio-track`: the tracks of the file that plays. None: nothing plays.
    pub fn describe_audio_tracks(&self) -> Option<String> {
        let (lines, current) = self.audio_lines()?;
        if lines.is_empty() {
            return Some("no audio tracks\n".to_owned());
        }
        let lines = lines.into_iter().enumerate().map(|(at, line)| {
            let is_current = i32::try_from(at).ok() == current;
            line + if is_current { " current\n" } else { "\n" }
        });
        Some(lines.collect())
    }

    /// Each audio track in words, and the place of the one that plays.
    fn audio_lines(&self) -> Option<(Vec<String>, Option<i32>)> {
        let attempt = self.attempt.as_ref()?;
        let play = attempt.play.as_ref()?;
        let selected = play.plan.selected_tracks.as_ref();
        let index = selected.and_then(|s| s.audio.as_ref()?.index);
        let index = index.and_then(|index| i32::try_from(index).ok());
        let file = attempt.playing_file();
        let mut versions = self.title.versions().iter();
        let tracks = versions
            .find(|version| version.file_id.as_deref() == file)
            .and_then(|version| version.audio_tracks.as_ref());
        let lines = tracks.into_iter().flatten().enumerate().map(|(at, track)| {
            let language = track.language.as_deref();
            let language = language.filter(|l| !is_blank(Some(l))).unwrap_or("und");
            let codec = track.codec.as_deref().unwrap_or("?");
            let channels = (track.channels).map_or_else(|| "?".to_owned(), |c| c.to_string());
            format!("{at} {language} {codec} {channels}")
        });
        Some((lines.collect(), index.or(play.asked.audio_track_index)))
    }

    fn debug_pick_audio(&mut self, turn: &mut Turn<'_>, number: Number, audio: i32) {
        let Some((lines, current)) = self.audio_lines() else {
            return self.reply(number, CONFLICT, "no active playback\n");
        };
        let line = usize::try_from(audio).ok().and_then(|at| lines.get(at));
        let Some(line) = line else {
            let last = lines.len().cast_signed() - 1;
            let body = format!("ordinal out of range (0..{last})\n");
            return self.reply(number, "400 Bad Request", body);
        };
        self.debug.track_outcome = None;
        self.debug.picked = Some((line.clone(), current == Some(audio)));
        self.debug_change_audio(turn, number, audio);
    }

    pub(super) fn note_track_outcome(&mut self, outcome: &'static str) {
        self.debug.track_outcome = Some(outcome);
    }

    pub(super) fn reply_captions(&mut self, turn: &Turn<'_>, number: Number) {
        let body = format!("Captions: {}\n", self.describe_captions(turn));
        self.reply(number, OK, body);
    }

    pub(super) fn reply_seek(&mut self, number: Number, outcome: Outcome) {
        let (status, body) = answer_to_seek(outcome);
        self.reply(number, status, body);
    }

    /// What became of the pick. One of the track that plays switches nothing.
    pub(super) fn reply_audio(&mut self, number: Number) {
        let (line, was_current) = self.debug.picked.take().unwrap_or_default();
        let nothing = if was_current { "unchanged" } else { "refused" };
        let outcome = self.debug.track_outcome.take().unwrap_or(nothing);
        self.reply(number, OK, format!("{line} {outcome}\n"));
    }

    /// The server's answer to a start that the debug server asked for.
    pub(super) fn note_debug_decision(
        &mut self,
        decision: &bale_core::playback_plan::PlaybackDecision,
    ) {
        let is_unavailable = decision.outcome.as_deref() == Some("adaptation_unavailable");
        self.debug.failure = is_unavailable.then(|| {
            let body = "file is not playable with the current client claims; no compatible server adaptation is available\n";
            (CONFLICT, body.to_owned())
        });
        debug_assert!(!is_unavailable || check_playable(decision).is_err());
    }

    /// What a start by the debug server says if it failed.
    pub fn debug_start_failure(&self) -> (&'static str, String) {
        let unknown = || ("500 Internal Server Error", NO_FAILURE_SAID.to_owned());
        self.debug.failure.clone().unwrap_or_else(unknown)
    }

    pub(super) fn forget_debug_failure(&mut self) {
        self.debug.failure = None;
    }

    pub(super) fn begin_debug_attempt(&mut self, turn: &Turn<'_>) {
        self.debug.switches = turn.world.debug();
        self.debug.refused = None;
        self.debug.route = None;
    }

    // ---- What hangs, once

    /// A film is about to be mounted: a hang that was asked for is this one's.
    pub(super) fn note_new_mount(&mut self, turn: &mut Turn<'_>, film: u64) {
        self.debug.hang = turn.world.take_hang().map(|hang| (film, hang));
    }

    pub(super) fn hangs(&self, film: u64, how: Hang) -> bool {
        self.debug.hang == Some((film, how))
    }

    /// It never finishes opening.
    pub(super) fn opening_hangs(&self, turn: &mut Turn<'_>, film: u64) -> bool {
        let hangs = self.hangs(film, Hang::Open);
        if hangs {
            self.say(turn, "player: debug start-budget hang: open waits");
        }
        hangs
    }

    /// Its word that it has opened doesn't count: the film hangs, or a debug file must not play.
    pub(super) fn ignores_opened_film(&mut self, turn: &mut Turn<'_>, film: u64) -> bool {
        if self.hangs(film, Hang::Ready) {
            let line = "player: debug start-budget hang: MediaOpened ignored";
            self.say(turn, line);
            return true;
        }
        self.debug_file_refuses(turn, film)
    }

    /// The seek that was just begun never reaches the film.
    pub(super) fn seek_hangs(&self, turn: &mut Turn<'_>) -> bool {
        let hangs = turn.world.take_seek_hang();
        if hangs {
            let line = "player: debug seek-watchdog hang: this seek never reaches the source";
            self.say(turn, line);
        }
        hangs
    }

    // ---- What the switches change

    /// Whether films may open beside their place, if that is set.
    pub(super) fn opens_near(&self) -> Option<bool> {
        self.debug.switches.opens_near
    }

    /// The film plays without the display's HDR10 mode.
    pub(super) fn pretends_hdr(&self, turn: &mut Turn<'_>) -> bool {
        let pretends = self.debug.switches.pretends_hdr;
        if pretends {
            turn.world.order(Order::LogPretendedHdr);
        }
        pretends
    }

    /// HDMI goes by the film's frame rate too.
    pub(super) fn match_display(&self, plan: &PlaybackPlan) -> Option<Question> {
        let matches = self.debug.switches.matches_frame_rate;
        matches.then(|| Question::MatchDisplay(DisplayWish::of(plan)))
    }

    // ---- What the scripts read

    /// The figures, which are read after everything that changes them.
    pub(super) fn read_debug_figures(&mut self, turn: &mut Turn<'_>) {
        if self.attempt.is_some() {
            let (samples, shows) = (true, false);
            turn.world.order(Order::ReadFigures { samples, shows });
        }
    }

    /// Now and then, what the film's reader fetched.
    pub(super) fn log_reads(&mut self, turn: &mut Turn<'_>, film: u64) {
        let reads_ranges = turn.world.reads(film).forward.is_none();
        if reads_ranges && turn.ms - self.debug.ranges_logged_at >= LOGS_READS_EVERY {
            self.debug.ranges_logged_at = turn.ms;
            turn.world.order(Order::LogReads(film));
        }
    }

    /// The frame log leaves out what a seek does to the picture.
    pub(super) fn note_seek_runs(&mut self, turn: &mut Turn<'_>, film: u64, runs: bool) {
        if self.debug.seeking_film.is_some() != runs {
            self.debug.seeking_film = runs.then_some(film);
            turn.world.order(Order::NoteSeek { film, runs });
        }
    }
}

pub(super) fn start_budget_ms(turn: &Turn<'_>) -> i64 {
    turn.world.debug().start_budget_ms
}

pub(super) fn seek_watchdog_ms(turn: &Turn<'_>) -> i64 {
    turn.world.debug().seek_watchdog_ms
}

fn answer_to_seek(outcome: Outcome) -> (&'static str, String) {
    let (status, body) = match outcome {
        Outcome::Completed {
            source,
            player,
            media,
        } => return (OK, describe_place(source, player, media)),
        Outcome::Busy => (CONFLICT, BUSY),
        Outcome::Deferred => (
            "202 Accepted",
            "a quality or track change is in flight; its stream starts at this seek or the seek follows it\n",
        ),
        Outcome::Unavailable => (
            CONFLICT,
            "no active seekable player pipeline or supported reanchor\n",
        ),
        Outcome::InvalidPosition => (
            "400 Bad Request",
            "position is outside the current source timeline\n",
        ),
        Outcome::TimedOut => (
            "408 Request Timeout",
            "player seek did not complete within 10 seconds\n",
        ),
        Outcome::Stopped => (CONFLICT, "player stopped during seek\n"),
        Outcome::Failed(hresult) => {
            let body = format!("seek failed hr=0x{hresult:08X}\n");
            return ("500 Internal Server Error", body);
        }
    };
    (status, body.to_owned())
}

/// What the debug server says after a seek, play or pause.
pub(super) fn describe_place(source: f64, player: f64, media: Media) -> String {
    let [source, player] = [source, player].map(trimmed_number);
    format!("Position: source={source}s player={player}s state={media:?}\n")
}
