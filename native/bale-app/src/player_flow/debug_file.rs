//! A file that the debug server plays by its address, without a server.

use std::sync::Arc;

use bale_core::catalog::title::Title;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::player_session::attempt::Asked;

use super::attempt::Play;
use super::error_screen::ShowError;
use super::errors::{EXCEPTION, Trouble};
use super::opening::OpenFilm;
use super::order::{Answer, FilmOrder, Order, Question};
use super::pipeline::{Flow, Input, Next, Until, Wait, Who};
use super::playback_control::CONFLICT;
use super::recovering::Failed;
use super::request::PlayRequest;
use super::starting::no_failure;
use super::world::Opens;
use super::{PlayerFlow, Turn};

const REFUSAL: &str = "DebugPlayUrlException";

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

impl PlayRequest {
    pub fn is_debug_file(&self) -> bool {
        self.debug_file.is_some()
    }
}

impl Trouble {
    /// A debug file that this console can't play. Its own words are kept beside it.
    fn refused_by_debug() -> Self {
        Self::new(REFUSAL, EXCEPTION)
    }

    fn is_debug_refusal(&self) -> bool {
        self.name == REFUSAL
    }
}

impl PlayerFlow {
    pub(super) fn is_debug_file(&self) -> bool {
        self.debug_file().is_some()
    }

    fn debug_file(&self) -> Option<&Arc<DebugFile>> {
        let request = self.attempt.as_ref().map(|attempt| &attempt.request);
        request.unwrap_or(&self.request).debug_file.as_ref()
    }

    /// The start of such a file, if the attempt plays one.
    pub(super) fn start_debug_file(&self, turn: &mut Turn<'_>) -> Option<Box<dyn Flow>> {
        if !self.is_debug_file() {
            return None;
        }
        self.say(turn, "player: start");
        Some(Box::new(StartDebugFile::default()))
    }

    /// The mount that reads what the file is, and the flow that does it.
    pub(super) fn probe_debug_file(
        &mut self,
        turn: &mut Turn<'_>,
        is_paused: bool,
    ) -> Option<(u64, Box<dyn Flow>)> {
        if !self.is_debug_file() {
            return None;
        }
        let film = self.new_film(turn);
        self.begin_mount(turn, film, is_paused, None);
        let step = ProbeStep::Begin;
        Some((film, Box::new(ProbeFile { film, step })))
    }

    pub(super) fn note_debug_route(&mut self, opens: &Opens) {
        self.debug.route.clone_from(&opens.debug);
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
    fn debug_file_failed(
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
    fn debug_reason(&mut self, trouble: &Trouble) -> Option<String> {
        let refused = self.debug.refused.take()?;
        trouble.is_debug_refusal().then_some(refused)
    }

    /// Its failure is an error at once: nobody could plan it anew.
    pub(super) fn debug_file_broke(
        &mut self,
        turn: &mut Turn<'_>,
        failed: &Failed,
    ) -> Option<Box<dyn Flow>> {
        if !self.is_debug_file() {
            return None;
        }
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        let reason = if failed.hdr_output {
            "HDR display switch failed"
        } else if media.is_some_and(|media| media.start_budget_ran_out) {
            "playback start budget expired"
        } else if media.is_some_and(|media| self.debug.refused_film == Some(media.number)) {
            "the media engine could not open the file"
        } else {
            "player pipeline failed; no server recovery"
        };
        Some(self.debug_file_failed(turn, reason, failed.hresult))
    }

    pub(super) fn note_engine_refusal(&mut self, film: u64) {
        if self.mount(film).is_some() {
            self.debug.refused_film = Some(film);
        }
    }

    /// What a debug file turned out to be, in the mount that read it.
    fn take_debug_stream(&mut self, film: u64) {
        let server = self.server.clone().unwrap_or_default();
        let Some(attempt) = self.attempt.as_mut() else {
            return;
        };
        let duration = match attempt.stream(&server) {
            Some(stream) => stream.duration,
            None => (attempt.plan()).and_then(|plan| plan.source.as_ref()?.duration_seconds),
        };
        let delivery = attempt.plan().and_then(|plan| plan.delivery.clone());
        let timeline = attempt.timeline();
        if let Some(media) = attempt.media.as_mut().filter(|media| media.number == film) {
            (media.duration, media.delivery, media.timeline) = (duration, delivery, timeline);
        }
    }
}

/// What a debug file is gets read from the file itself, by the reader that then plays it.
struct ProbeFile {
    film: u64,
    step: ProbeStep,
}

enum ProbeStep {
    Begin,
    Opened,
    Asked,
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

/// A file that the debug server plays by its address. There is no server that could plan it anew, so that every failure is an
/// error.
#[derive(Default)]
struct StartDebugFile {
    step: DebugStep,
}

#[derive(Default)]
enum DebugStep {
    #[default]
    Begin,
    Claimed,
    Mounted,
}

impl Flow for StartDebugFile {
    fn who(&self) -> Who {
        Who::Starting
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            DebugStep::Begin => {
                self.step = DebugStep::Claimed;
                let request = flows.request.clone();
                Next::Wait(Wait::answer(flows.ask(turn, Question::Claims(request))))
            }
            DebugStep::Claimed => match no_failure(input) {
                Ok(_) if flows.is_attempt_over() => Next::DONE,
                Ok(Some(Answer::Claims {
                    file,
                    without_server: Some(asked),
                })) => {
                    self.step = DebugStep::Mounted;
                    let start = flows.begin_debug_play(turn, file, *asked);
                    Next::Call(OpenFilm::at(start, false))
                }
                Ok(_) => debug_failed(
                    flows,
                    turn,
                    &Trouble::impossible("A debug file has no claims."),
                ),
                Err(trouble) => debug_failed(flows, turn, &trouble),
            },
            DebugStep::Mounted => match no_failure(input) {
                Ok(_) => Next::DONE,
                Err(trouble) => debug_failed(flows, turn, &trouble),
            },
        }
    }
}

fn debug_failed(flows: &mut PlayerFlow, turn: &mut Turn<'_>, trouble: &Trouble) -> Next {
    if flows.is_attempt_over() {
        return Next::DONE;
    }
    if let Some(reason) = flows.debug_reason(trouble) {
        return Next::Become(flows.debug_file_failed(turn, &reason, trouble.hresult));
    }
    flows.say_trouble(turn, "debug file open", trouble);
    let media = flows.attempt.as_ref().and_then(|a| a.media.as_ref());
    let reason = if media.is_some_and(|media| media.start_budget_ran_out) {
        "playback start budget expired"
    } else {
        "file open or playback failed; no server recovery"
    };
    Next::Become(flows.debug_file_failed(turn, reason, trouble.hresult))
}

impl PlayerFlow {
    fn begin_debug_play(&mut self, turn: &mut Turn<'_>, file: String, asked: Asked) -> f64 {
        let Some(debug_file) = self.debug_file().cloned() else {
            return 0.0;
        };
        let place = self.request.place.unwrap_or(0.0);
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.file = Some(file);
            attempt.play = Some(Play {
                number: 0,
                plan: debug_file.plan.clone(),
                asked,
                server_features: Vec::new(),
                plans: 1,
            });
            // Its film can be sought and paused like a session's.
            attempt.is_attached = true;
        }
        self.tell_plan(turn);
        self.set_position(place);
        self.debug.diagnostics = format!(
            "Debug file: [redacted-url]; no Silo session; av1-claim={}; server claim limits are not negotiated\n",
            self.debug.switches.av1_claim
        );
        self.say(
            turn,
            "player: debug file [redacted-url]; no Silo session; probing through the normal range reader",
        );
        place
    }
}
