//! What the debug server does with the player, and what it has the player do differently. A viewer's build sets none of it.

use std::sync::Arc;

use bale_core::catalog::title::Title;
use bale_core::dotnet::is_blank;
use bale_core::playback_closed_captions as captions;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::{seek_watchdog, start_budget};

use super::adoption::check_playable;
use super::error_screen::ShowError;
use super::errors::Trouble;
use super::leaving::AfterEnd;
use super::order::{Answer, FilmOrder, Number, Order, Question};
use super::pipeline::{Flow, Input, Next, Until, Wait, Who};
use super::playback_control::Control;
use super::recovering::Failed;
use super::seeking::Seek;
use super::world::{SubtitleAnswer, SubtitleCall};
use super::{PlayerFlow, Turn};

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

/// What stands for the id of a file that no server knows, and for its title's.
pub const DEBUG_FILE: &str = "debug-file";

/// A file that plays without a server.
pub struct DebugFile {
    pub plan: PlaybackPlan,
    /// The subtitle stream that is shown.
    pub subtitle: Option<i32>,
}

impl std::fmt::Debug for DebugFile {
    /// Without the plan, which has the file's address.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DebugFile").finish_non_exhaustive()
    }
}

/// What it turned out to be.
pub struct ProbedFile {
    pub title: Arc<Title>,
    pub plan: PlaybackPlan,
    pub words: String,
}

impl std::fmt::Debug for ProbedFile {
    /// Without the plan, which has the file's address.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProbedFile").finish_non_exhaustive()
    }
}

/// How a debug file is played, which no server can change.
#[derive(Clone, Debug, Default)]
pub struct DebugRoute {
    pub words: String,
    pub refused: Option<String>,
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
    pub track_outcome: Option<&'static str>,
    /// The track that was picked, in words, and whether it played already.
    picked: Option<(String, bool)>,
    /// Why a debug file doesn't play although it opened.
    refused: Option<String>,
    route: Option<DebugRoute>,
    replies: Vec<Reply>,
}

/// It goes out once the places that were on their way are told: a script that has its answer finds the place on the server.
struct Reply {
    number: Number,
    status: &'static str,
    body: String,
}

pub const OK: &str = "200 OK";
pub const CONFLICT: &str = "409 Conflict";
pub const BUSY: &str = "player is changing its playback pipeline\n";
pub const NO_PIPELINE: &str = "no active player pipeline\n";
const NO_FAILURE_SAID: &str = "Playback failed\n";

impl PlayerFlow {
    pub(super) fn is_debug_file(&self) -> bool {
        self.debug_file().is_some()
    }

    pub(super) fn debug_file(&self) -> Option<&Arc<DebugFile>> {
        let request = self.attempt.as_ref().map(|attempt| &attempt.request);
        request.unwrap_or(&self.request).debug_file.as_ref()
    }

    pub(super) fn debug_command(&mut self, turn: &mut Turn<'_>, number: Number, command: Command) {
        match command {
            Command::Control(control) => self.debug_control(turn, number, control),
            Command::Seek { seconds, pauses } => {
                let seek = Seek::by_debug_server(seconds, pauses, number);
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

    pub(super) fn note_debug_route(&mut self, route: Option<DebugRoute>) {
        self.debug.route = route;
    }

    /// No server can give a debug file in another form: what this console can't play is said instead.
    pub(super) fn check_debug_route(&mut self) -> Result<(), Trouble> {
        if let Some(refused) = self.debug.route.as_mut().and_then(|r| r.refused.take()) {
            self.debug.refused = Some(refused);
        }
        self.debug_refusal()
    }

    pub(super) fn debug_refusal(&self) -> Result<(), Trouble> {
        match self.debug.refused {
            Some(_) => Err(Trouble::refused_by_debug()),
            None => Ok(()),
        }
    }

    pub(super) fn describe_debug_route(&mut self, turn: &mut Turn<'_>) {
        if let Some(route) = self.debug.route.take() {
            self.note_debug_file(turn, &route.words);
        }
    }

    fn note_debug_file(&mut self, turn: &mut Turn<'_>, words: &str) {
        self.debug.diagnostics += &format!("Debug file: {words}\n");
        self.say(turn, format!("player: debug file {words}"));
    }

    /// rav1g's answer for a debug file, which nothing else can give an HDR picture. True: the film must not play.
    pub(super) fn debug_file_refuses(&mut self, turn: &Turn<'_>, film: u64) -> bool {
        let Some(media) = self.mount(film).filter(|media| media.is_rav1g_route) else {
            return false;
        };
        if !self.is_debug_file() {
            return false;
        }
        let maps_range = media.route.console_tone_map;
        let is_rav1g = turn.world.film(film).is_rav1g;
        let used = if is_rav1g {
            "rav1g"
        } else {
            "dav1d; rav1g declined (see Bale rav1g log)"
        };
        self.debug.diagnostics += &format!("Debug file: AV1 open used {used}\n");
        if is_rav1g || !maps_range {
            return false;
        }
        let reason = "rav1g declined; dav1d cannot provide this HDR stage";
        self.debug.refused = Some(reason.to_owned());
        true
    }

    /// The error of a debug file: only fixed words and numbers.
    pub(super) fn debug_file_failed(
        &mut self,
        turn: &mut Turn<'_>,
        reason: &str,
        hresult: i32,
    ) -> Box<dyn Flow> {
        let rav1g = turn.world.rav1g_trouble().unwrap_or_default();
        let message = format!("Debug file: {reason}; hr=0x{hresult:08X}{rav1g}");
        self.say(turn, format!("player: {message}"));
        self.debug.failure = Some((CONFLICT, format!("{message}\n")));
        ShowError::of(message)
    }

    /// Why a debug file's own flow failed, in words.
    pub(super) fn debug_reason(&mut self, trouble: &Trouble) -> Option<String> {
        let refused = self.debug.refused.take()?;
        trouble.is_debug_refusal().then_some(refused)
    }

    pub(super) fn begin_debug_attempt(&mut self, turn: &Turn<'_>) {
        self.debug.switches = turn.world.debug();
        self.debug.refused = None;
        self.debug.route = None;
    }
}

/// What a debug file is gets read from the file itself, by the reader that then plays it.
pub struct ProbeFile {
    film: u64,
    step: ProbeStep,
}

enum ProbeStep {
    Begin,
    Opened,
    Asked,
}

impl ProbeFile {
    pub fn of(film: u64) -> Box<Self> {
        let step = ProbeStep::Begin;
        Box::new(Self { film, step })
    }
}

impl Flow for ProbeFile {
    fn who(&self) -> Who {
        Who::Starting
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match std::mem::replace(&mut self.step, ProbeStep::Asked) {
            ProbeStep::Begin => {
                self.step = ProbeStep::Opened;
                let place = flows.request.place.unwrap_or(0.0);
                let start = flows.film_start(place);
                if let Some(media) = flows.mount_mut(self.film) {
                    media.is_reading = true;
                }
                (turn.world).order(Order::Film(self.film, FilmOrder::Read(start)));
                let opened = Wait::new(Until::ReaderOpened(self.film));
                return Next::Wait(opened.while_mount(self.film));
            }
            ProbeStep::Opened => {
                let opened = flows.mount(self.film).and_then(|media| media.reader_opened);
                return match opened {
                    Some(Ok(_)) => {
                        let probed = flows.ask(turn, Question::Probe(self.film));
                        Next::Wait(Wait::answer(probed).while_mount(self.film))
                    }
                    Some(Err(why)) => Next::End(Err(Trouble::of_film(why.failure))),
                    None => Next::End(Err(Trouble::cancelled())),
                };
            }
            ProbeStep::Asked => {}
        }
        let probed = match input {
            Input::Answer(Answer::Probed(Ok(probed))) => probed,
            Input::Answer(Answer::Probed(Err(reason))) => {
                flows.debug.refused = Some(reason);
                return Next::End(flows.debug_refusal());
            }
            Input::Answer(Answer::Failed(trouble)) => return Next::End(Err(trouble)),
            _ => return Next::End(Err(Trouble::cancelled())),
        };
        let ProbedFile { title, plan, words } = *probed;
        flows.title = title.clone();
        if let Some(play) = flows.attempt.as_mut().and_then(|a| a.play.as_mut()) {
            play.plan = plan;
        }
        turn.world.take_debug_title(title);
        flows.tell_plan(turn);
        flows.take_debug_stream(self.film);
        flows.note_debug_file(turn, &words);
        Next::DONE
    }
}
