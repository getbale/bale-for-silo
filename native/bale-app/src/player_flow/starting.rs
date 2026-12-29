//! One attempt from the viewer's wish to its first mount. The server is asked while the player still fades in; only a mount
//! has to wait for that.

use bale_core::playback_stats::labels::trimmed_number;

use super::adoption::{self, check_playable};
use super::attempt::{Attempt, Play};
use super::beside::Beside;
use super::closing::{AttachSession, StopAttempt};
use super::error_screen::ShowError;
use super::errors::Trouble;
use super::opening::OpenFilm;
use super::order::{Answer, Order, Question, StartQuestion, Started};
use super::pipeline::{Flow, Input, Next, Wait, Who};
use super::recovering::{Failed, Recover};
use super::timeline::{self, Timeline};
use super::world::{ControlsNews, SubtitleCall};
use super::{PlayerFlow, Turn};

const NO_VIEWER: &str = "Failed to start playback: No active playback viewer.";
const TRY_AGAIN: &str = "Failed to start playback: Please try again.";

impl PlayerFlow {
    pub(super) fn start(&mut self, turn: &mut Turn<'_>) {
        if std::mem::replace(&mut self.is_starting, true) {
            return;
        }
        self.tell(turn, ControlsNews::WaitChanged);
        self.begin_head_start(turn);
        self.enter(turn, Box::new(Start::default()));
    }

    /// The viewer tries again: exactly where it failed, without a step back. A start that failed before its first picture is
    /// made again as it was.
    pub(super) fn retry(&mut self, turn: &mut Turn<'_>) {
        self.lost = None;
        self.start_where_it_failed(turn, false);
    }

    pub(super) fn start_where_it_failed(&mut self, turn: &mut Turn<'_>, starts_paused: bool) {
        self.request.starts_paused = starts_paused;
        if self.has_played {
            self.request.place = (self.position > 0.0).then_some(self.position);
            self.request.keeps_place = true;
        }
        // A session that is lost later may be renewed again.
        self.renewals.reset();
        self.start(turn);
    }

    /// The first question goes out before anything else is known, unless the page before asked it already.
    fn begin_head_start(&mut self, turn: &mut Turn<'_>) {
        if !self.is_here() || self.request.debug_file.is_some() || self.server.is_none() {
            return;
        }
        // A retry asks anew.
        let number = self.request.head_start.take().unwrap_or_else(|| {
            let number = self.next_number();
            turn.world.order(Order::BeginHeadStart(number));
            number
        });
        self.head_start = Some(number);
    }

    /// Every way out of a start ends here, so that nothing is asked for it afterwards.
    pub(super) fn end_head_start(&mut self, turn: &mut Turn<'_>) {
        if let Some(number) = self.head_start.take() {
            turn.world.order(Order::CallOff(number));
        }
    }

    fn take_leases(&mut self, turn: &mut Turn<'_>) {
        if !std::mem::replace(&mut self.has_resources, true) {
            turn.world.order(Order::TakeResources);
        }
    }

    /// Nothing of the attempt before is left on the screen.
    fn clear_page(&mut self, turn: &mut Turn<'_>) {
        self.make_room(turn);
        if std::mem::replace(&mut self.has_error, false) {
            turn.world.order(Order::HideError);
        }
        self.error_text.clear();
        turn.world.order(Order::ClearPageName);
        (self.delivery, self.duration, self.position) = (None, None, 0.0);
        self.has_played = false;
        self.debug.failure = None;
        turn.world.order(Order::ForgetFigures);
        self.begin_loading(turn);
        self.set_display_active(turn, true);
        if !std::mem::replace(&mut self.is_media_told, true) {
            turn.world.order(Order::MediaStarts);
        }
    }

    fn begin_attempt(&mut self, turn: &mut Turn<'_>) {
        self.attempts += 1;
        let number = self.attempts;
        self.attempt = Some(Attempt::new(number, self.request.clone()));
        self.is_kept_paused = self.request.starts_paused;
        turn.world.order(Order::BeginAttempt);
        self.begin_debug_attempt(turn);
        self.subtitles(turn, SubtitleCall::BeginPlay);
        self.tell(turn, ControlsNews::BeginAttempt(number));
        // What an earlier attempt was lowered to belonged to it.
        self.begin_quality_attempt(turn);
        // Settings or another device may have changed the look: it is read beside the plan, so that text rarely waits for it.
        self.ask_beside(turn, Question::ReadAppearance, Beside::Look(number));
    }

    pub(super) fn look_was_read(&mut self, turn: &mut Turn<'_>, attempt: u64, answer: &Answer) {
        if let Answer::Failed(trouble) = answer {
            self.say_trouble(turn, "subtitle appearance read", trouble);
        }
        if let Some(current) = self.attempt.as_mut().filter(|a| a.number == attempt) {
            current.is_look_read = true;
            self.subtitles(turn, SubtitleCall::Style);
        }
    }

    /// The server lets it play. From here on there is a session, which has to be stopped.
    fn admit(&mut self, turn: &mut Turn<'_>, started: Started, place: Option<f64>) {
        let asked_place = self.attempt.as_ref().and_then(|a| a.request.place);
        let server_features = adoption::features(&started.decision);
        let (Some(plan), Some((number, asked))) = (started.decision.playback_plan, started.play)
        else {
            return;
        };
        let timeline = Timeline::of(&plan);
        let (_, source) = timeline.start_of(place, asked_place);
        let position = timeline::mount_source_start(&plan, source);
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.play = Some(Play {
                number,
                plan,
                asked,
                server_features,
                plans: 1,
            });
        }
        self.tell_plan(turn);
        self.set_position(position);
        if super::is_debug_build() {
            let request = place.map(trimmed_number).unwrap_or_default();
            let [source, player, offset] = [
                timeline.source_start,
                timeline.player_start,
                timeline.offset,
            ]
            .map(trimmed_number);
            let line = format!(
                "player: start timeline request={request} source={source} player={player} offset={offset}"
            );
            self.say(turn, line);
        }
    }

    /// Where the first mount begins. The film is asked for at once, before there is room for it.
    fn open_first_film(
        &mut self,
        turn: &mut Turn<'_>,
        place: Option<f64>,
    ) -> Result<(f64, bool), Trouble> {
        let stored = self.title.playback_position_seconds;
        let Some(attempt) = self.attempt.as_mut() else {
            return Err(Trouble::stopped());
        };
        let asked = attempt.request.place;
        let starts_paused = attempt.request.starts_paused;
        let (player, _) = attempt.timeline().start_of(place, asked);
        let start = attempt
            .plan()
            .map_or(player, |plan| timeline::mount_player_start(plan, player));
        if timeline::is_rewound(asked, stored, place) {
            attempt.resumes_at = Some(start);
        }
        self.open_film_early(turn, start)?;
        Ok((start, starts_paused))
    }
}

#[derive(Default)]
struct Start {
    place: Option<f64>,
    estimate: Option<i32>,
    prepare_began: i64,
    step: StartStep,
}

#[derive(Default)]
enum StartStep {
    #[default]
    Begin,
    LastStopped,
    Prepared,
    Claimed,
    Asked,
    Attached,
    Mounted,
    /// What was called last ends the start.
    Last,
}

impl Flow for Start {
    fn who(&self) -> Who {
        Who::Starting
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match std::mem::replace(&mut self.step, StartStep::Last) {
            StartStep::Begin => {
                if !flows.is_here() {
                    return Next::DONE;
                }
                flows.take_leases(turn);
                self.step = StartStep::LastStopped;
                Next::Call(Box::new(StopAttempt::default()))
            }
            StartStep::LastStopped => self.begin(flows, turn),
            StartStep::Prepared => {
                let time = turn.ms - self.prepare_began;
                flows.say(turn, format!("player: start | prepare={time}ms"));
                self.claim(flows, turn, input)
            }
            StartStep::Claimed => self.ask(flows, turn, input),
            StartStep::Asked => self.hear(flows, turn, input),
            StartStep::Attached => self.mount(flows, turn, input),
            StartStep::Mounted => self.mounted(flows, turn, input),
            StartStep::Last => Next::DONE,
        }
    }

    fn released(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) {
        flows.end_head_start(turn);
        flows.is_starting = false;
    }
}

impl Start {
    fn begin(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        if !flows.is_here() {
            return Next::DONE;
        }
        flows.clear_page(turn);
        if flows.server.is_none() && flows.request.debug_file.is_none() {
            return Next::Call(ShowError::of(NO_VIEWER));
        }
        flows.begin_attempt(turn);
        if flows.is_debug_file() {
            flows.say(turn, "player: start");
            return Next::Call(Box::new(StartDebugFile::default()));
        }
        self.prepare_began = turn.ms;
        self.step = StartStep::Prepared;
        let question = Question::PrepareStart(flows.head_start);
        Next::Wait(Wait::answer(flows.ask(turn, question)))
    }

    fn claim(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        if let Err(trouble) = no_failure(input) {
            return failed(flows, turn, &trouble);
        }
        if flows.is_attempt_over() {
            return Next::DONE;
        }
        let request = &flows.request;
        let stored = flows.title.playback_position_seconds;
        self.place = timeline::start_place(request.place, stored, request.keeps_place);
        let request = request.clone();
        self.step = StartStep::Claimed;
        Next::Wait(Wait::answer(flows.ask(turn, Question::Claims(request))))
    }

    fn ask(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        let answer = match no_failure(input) {
            Ok(answer) => answer,
            Err(trouble) => return failed(flows, turn, &trouble),
        };
        let place = self.place;
        let head_start = flows.head_start;
        let Some(attempt) = flows.attempt.as_mut().filter(|a| !a.is_cancelled) else {
            return Next::DONE;
        };
        if let Some(Answer::Claims { file, .. }) = answer {
            attempt.file = Some(file);
        }
        let question = StartQuestion { place, head_start };
        self.step = StartStep::Asked;
        let asked = flows.ask(turn, Question::Start(question));
        Next::Wait(Wait::answer(asked).while_attempt())
    }

    fn hear(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        let started = match no_failure(input) {
            Ok(Some(Answer::Started(started))) => started,
            Ok(_) => {
                return failed(
                    flows,
                    turn,
                    &Trouble::impossible("The start has no answer."),
                );
            }
            Err(trouble) => return failed(flows, turn, &trouble),
        };
        flows.note_debug_decision(&started.decision);
        if let Err(message) = check_playable(&started.decision) {
            return Next::Call(ShowError::of(message));
        }
        flows.note_session(started.decision.session_id.clone());
        flows.say(turn, format!("player: admitted | {}", started.times));
        self.estimate = started.estimate_kbps;
        flows.admit(turn, *started, self.place);
        // Even when Back came with the answer, or nothing opens: only an attached session is stopped for certain.
        self.step = StartStep::Attached;
        Next::Call(Box::new(AttachSession::default()))
    }

    fn mount(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        if let Err(trouble) = no_failure(input) {
            return failed(flows, turn, &trouble);
        }
        if flows.is_attempt_over() {
            return Next::DONE;
        }
        flows.adopt_plan(turn, false, self.estimate);
        match flows.open_first_film(turn, self.place) {
            Ok((start, is_paused)) => {
                self.step = StartStep::Mounted;
                Next::Call(OpenFilm::at(start, is_paused))
            }
            Err(trouble) => self.did_not_open(flows, turn, &trouble),
        }
    }

    fn mounted(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match no_failure(input) {
            Ok(_) => Next::DONE,
            Err(trouble) => self.did_not_open(flows, turn, &trouble),
        }
    }

    fn did_not_open(
        &mut self,
        flows: &mut PlayerFlow,
        turn: &mut Turn<'_>,
        trouble: &Trouble,
    ) -> Next {
        self.step = StartStep::Last;
        if flows.is_called_off(trouble) {
            return Next::DONE;
        }
        flows.say_trouble(turn, "open", trouble);
        Next::Call(Recover::from(Failed::plainly(trouble)))
    }
}

/// The attempt never came to a mount. It always has an error screen, unless the viewer left.
fn failed(flows: &mut PlayerFlow, turn: &mut Turn<'_>, trouble: &Trouble) -> Next {
    if flows.is_called_off(trouble) {
        return Next::DONE;
    }
    flows.say_trouble(turn, "start", trouble);
    if !flows.is_here() {
        return Next::DONE;
    }
    let is_unreachable = trouble.is_network || trouble.is_cancelled;
    let message = if is_unreachable {
        adoption::UNREACHABLE
    } else {
        TRY_AGAIN
    };
    Next::Call(ShowError::after(message, trouble))
}

/// The answer that came, or why there is none.
pub fn no_failure(input: Input) -> Result<Option<Answer>, Trouble> {
    match input {
        Input::Answer(Answer::Failed(trouble)) | Input::Done(Err(trouble)) => Err(trouble),
        Input::Answer(answer) => Ok(Some(answer)),
        Input::Cancelled | Input::TimedOut => Err(Trouble::cancelled()),
        Input::Go | Input::Ready | Input::Done(Ok(())) => Ok(None),
    }
}

impl PlayerFlow {
    /// It failed because the attempt is over: nobody has to hear of it.
    pub(super) fn is_called_off(&self, trouble: &Trouble) -> bool {
        trouble.is_cancelled && self.is_attempt_over()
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
    fn begin_debug_play(
        &mut self,
        turn: &mut Turn<'_>,
        file: String,
        asked: bale_core::player_session::attempt::Asked,
    ) -> f64 {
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
