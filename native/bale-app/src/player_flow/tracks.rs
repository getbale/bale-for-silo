//! Another audio track or subtitle while the film plays: by the film itself where it carries the track, else by another plan of
//! the server's for the same session and place. A change that is refused leaves the film as it is.

use bale_core::player_session::attempt::NewPlan;
use bale_core::player_subtitles::captions::Pick;
use bale_core::track_preferences::PlayerTrackKind;

use super::beside::Beside;
use super::build::Asker;
use super::errors::Trouble;
use super::films::AudioPick;
use super::opening::OpenFilm;
use super::order::{FilmOrder, NewPlanAnswer, Number, Order, Question};
use super::pipeline::{Ended, Flow, Input, Next, Until, Wait, Who};
use super::reanchoring::OpenedReplacement;
use super::renewing::Loss;
use super::starting::no_failure;
use super::tracks_mount::MountTracks;
use super::world::{ControlsNews, SubtitleAnswer, SubtitleCall};
use super::{PlayerFlow, Turn, timeline};
use crate::player_face::facts::Media;

pub const OPERATION: &str = "track_change";
const ANSWERS_WITHIN: i64 = 15_000;

const OFF: i32 = -1;

pub fn word(kind: PlayerTrackKind) -> &'static str {
    match kind {
        PlayerTrackKind::Audio => "audio",
        PlayerTrackKind::Subtitle => "subtitle",
    }
}

/// What follows a change, whatever became of it.
#[derive(Clone, Copy, Debug)]
enum Then {
    /// The controls hear that the pick is over.
    Picked,
    /// The server's subtitle went off to make room for closed captions.
    Captions(Option<Asker>),
    /// The debug server hears what became of it.
    ReplySubtitle(Asker),
    #[cfg(any(test, feature = "debug-probes"))]
    ReplyAudio(Asker),
}

#[derive(Clone, Copy, Debug)]
struct Wish {
    audio: Option<i32>,
    subtitle: Option<i32>,
    /// It is the viewer's own choice, which the server remembers for the title.
    is_remembered: bool,
}

impl PlayerFlow {
    pub(super) fn pick_audio(&mut self, turn: &mut Turn<'_>, audio: i32) {
        self.change_tracks(turn, Wish::audio(audio), Then::Picked);
    }

    /// Off, one of the server's, or closed captions. `reply`: the debug server asks.
    pub(super) fn pick_subtitle(&mut self, turn: &mut Turn<'_>, row: i32, reply: Option<Asker>) {
        let then = reply.map_or(Then::Picked, Then::ReplySubtitle);
        let SubtitleAnswer::Picks(pick) = self.subtitles(turn, SubtitleCall::Pick(row)) else {
            return self.pick_ended(turn, then);
        };
        match pick {
            Pick::Nothing => self.pick_ended(turn, then),
            Pick::AskServer => self.change_tracks(turn, Wish::subtitle(row, true), then),
            Pick::AskServerCaptionsOff => {
                self.show_tracks(turn);
                self.change_tracks(turn, Wish::subtitle(row, true), then);
            }
            Pick::CaptionsOn => {
                self.show_tracks(turn);
                self.pick_ended(turn, then);
            }
            // A step of the pick, not the viewer's own Off.
            Pick::TurnOffServers => {
                self.change_tracks(turn, Wish::subtitle(OFF, false), Then::Captions(reply));
            }
        }
    }

    #[cfg(any(test, feature = "debug-probes"))]
    pub(super) fn debug_change_audio(&mut self, turn: &mut Turn<'_>, asker: Asker, audio: i32) {
        self.change_tracks(turn, Wish::audio(audio), Then::ReplyAudio(asker));
    }

    /// A change never waits: the viewer can pick again.
    fn change_tracks(&mut self, turn: &mut Turn<'_>, wish: Wish, then: Then) {
        if self.pipeline.is_busy() {
            self.say(turn, "player: track change busy");
            return self.change_ended(turn, self.attempt_number(), then);
        }
        let flow = ChangeTracks::new(wish, then);
        self.enter(turn, Box::new(flow));
    }

    fn change_ended(&mut self, turn: &mut Turn<'_>, attempt: Option<u64>, then: Then) {
        if let Then::Captions(_) = then {
            if self.attempt_number() == attempt {
                self.subtitles(turn, SubtitleCall::SettlePick);
            }
            self.show_tracks(turn);
        }
        self.pick_ended(turn, then);
    }

    fn pick_ended(&mut self, turn: &mut Turn<'_>, then: Then) {
        match then {
            Then::Picked | Then::Captions(None) => {
                self.tell(turn, ControlsNews::PickEnded);
            }
            Then::ReplySubtitle(asker) | Then::Captions(Some(asker)) => {
                self.reply_captions(turn, asker);
            }
            #[cfg(any(test, feature = "debug-probes"))]
            Then::ReplyAudio(asker) => self.reply_audio(asker),
        }
    }

    /// The picks that play now are the viewer's choice from here on. What saves them outlives the player.
    pub(super) fn save_track_picks(&mut self, turn: &mut Turn<'_>) {
        let play = self.attempt.as_ref().and_then(|a| a.play.as_ref());
        let Some(play) = play
            .map(|play| play.number)
            .filter(|_| !self.is_debug_file())
        else {
            return;
        };
        for played in turn.world.played_tracks(play) {
            let Some(write) = played.write else {
                let kind = word(played.kind);
                let line = format!(
                    "player: {kind} pick plays; no series, movie or catalog track to remember it for"
                );
                self.say(turn, line);
                continue;
            };
            turn.world.order(Order::TracksSaved(write.clone()));
            self.ask_beside(
                turn,
                Question::SaveTrack(write),
                Beside::TrackSave(played.kind),
            );
        }
    }

    /// The play says that the film plays this track. The server hears of it afterwards.
    fn switch_audio_in_play(&mut self, turn: &mut Turn<'_>, audio: i32) -> Ended {
        let play = self.attempt.as_mut().and_then(|a| a.play.as_mut());
        let Some(play) = play else {
            return Err(Trouble::impossible("This play has no server."));
        };
        let (plan, asked) = turn.world.switched_audio(play.number, audio)?;
        (play.plan, play.asked) = (plan, asked);
        play.plans += 1;
        self.tell_plan(turn);
        Ok(())
    }

    fn change_subtitle(&mut self, turn: &mut Turn<'_>, film: u64) {
        self.read_position(turn);
        let Some(start) = self.subtitle_start(film) else {
            return;
        };
        if let SubtitleAnswer::Started(started) = self.subtitles(turn, SubtitleCall::Change(start))
            && started.needs_new_plan
        {
            self.ask_for_another_subtitle(turn, film);
        }
    }

    /// The film goes before another one of the same attempt is mounted, and its subtitles with it.
    pub(super) fn close_for_remount(&mut self, turn: &mut Turn<'_>) {
        self.pause(turn);
        self.subtitles(turn, SubtitleCall::DropLayer { keeps_file: false });
        self.close_mount(turn);
    }

    /// Where the film of the plan that was just taken opens: at the seek that waits, or where the change was asked for.
    /// Player seconds.
    pub(super) fn place_remount(&mut self, requested: f64) -> f64 {
        let Some(plan) = self.attempt.as_ref().and_then(|a| a.plan()).cloned() else {
            return 0.0;
        };
        let place = self.take_replan_seek(&plan, requested);
        self.set_position(timeline::mount_source_start(&plan, place));
        timeline::mount_at(&plan, place)
    }

    /// A question for another plan failed because the session is over, and what follows from that goes on.
    pub(super) fn is_session_over(&mut self, turn: &mut Turn<'_>, trouble: &Trouble) -> bool {
        self.attempt_number().is_some_and(|attempt| {
            self.left_for_server_end(turn, attempt, trouble)
                || self.renewed_lost_session(turn, attempt, trouble, Loss::Replan)
        })
    }
}

impl Wish {
    fn audio(track: i32) -> Self {
        Self {
            audio: Some(track),
            subtitle: None,
            is_remembered: true,
        }
    }

    fn subtitle(row: i32, is_remembered: bool) -> Self {
        Self {
            audio: None,
            subtitle: Some(row),
            is_remembered,
        }
    }
}

struct ChangeTracks {
    wish: Wish,
    then: Then,
    attempt: Option<u64>,
    film: u64,
    is_paused: bool,
    position: f64,
    lowered: Option<i32>,
    /// The play's number and the pick's, until a plan plays it or the change comes to nothing.
    pick: Option<(Number, Number)>,
    is_adopted: bool,
    /// The film switched by itself: the server hears of it once the film has settled.
    switched: Option<(u64, i32)>,
    reopens_since: i64,
    step: Step,
}

enum Step {
    Begin,
    AudioPicked,
    Reopened,
    ReopenedUsable,
    Answered,
    Remounted,
}

impl ChangeTracks {
    fn new(wish: Wish, then: Then) -> Self {
        Self {
            wish,
            then,
            attempt: None,
            film: 0,
            is_paused: false,
            position: 0.0,
            lowered: None,
            pick: None,
            is_adopted: false,
            switched: None,
            reopens_since: 0,
            step: Step::Begin,
        }
    }

    fn begin(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        (flows.is_seeking, flows.is_remounting) = (true, true);
        flows.begin_replan_seeks();
        self.attempt = flows.attempt_number();
        let Some(attempt) = flows.attempt.as_ref() else {
            return Next::DONE;
        };
        let media = attempt.media.as_ref().filter(|media| media.is_sound());
        let film = media.map(|m| m.number).filter(|f| flows.is_current(*f));
        let play = attempt.play.as_ref().filter(|_| !flows.is_debug_file());
        let (Some(film), Some(play)) = (film, play.map(|play| play.number)) else {
            return Next::DONE;
        };
        self.film = film;
        if self.pick_plays_already(turn, play) {
            self.is_adopted = true;
            flows.save_track_picks(turn);
            return Next::DONE;
        }
        if let Some(audio) = self.wish.audio
            && turn.world.switches_audio(play, audio)
        {
            if let Some(media) = flows.mount_mut(film) {
                media.audio = None;
            }
            (turn.world).order(Order::Film(film, FilmOrder::ChooseAudio(audio)));
            self.step = Step::AudioPicked;
            return Next::Wait(Wait::new(Until::AudioPicked(film)).while_mount(film));
        }
        self.ask(flows, turn)
    }

    /// Writes the pick down before anything is switched.
    fn pick_plays_already(&mut self, turn: &mut Turn<'_>, play: Number) -> bool {
        if !self.wish.is_remembered {
            return false;
        }
        let (kind, index) = match (self.wish.audio, self.wish.subtitle) {
            (Some(audio), _) => (PlayerTrackKind::Audio, audio),
            (None, Some(subtitle)) => (PlayerTrackKind::Subtitle, subtitle),
            (None, None) => return false,
        };
        let pick = turn.world.pick_track(play, kind, index);
        self.pick = pick.map(|pick| (play, pick.number));
        pick.is_some_and(|pick| pick.is_playing)
    }

    fn hear_audio(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        // Another film, or none: nothing was switched.
        let media = flows.mount(self.film).filter(|media| !media.has_failed);
        let picked = media.and_then(|media| media.audio);
        let (Some(picked), Some(audio)) = (picked, self.wish.audio) else {
            return Next::DONE;
        };
        if !flows.is_current(self.film) {
            return Next::DONE;
        }
        match picked {
            AudioPick::Plays { is_fed } => {
                // The decoder starts anew: that wait is the switch's, never the line's.
                flows.quality.note_local_switch(turn.ms);
                if let Err(trouble) = flows.switch_audio_in_play(turn, audio) {
                    return self.fail(flows, turn, &trouble);
                }
                let line = format!("player: audio switched locally audio={audio}");
                flows.say(turn, line);
                flows.save_track_picks(turn);
                flows.show_tracks(turn);
                flows.read_debug_figures(turn);
                flows.note_track_outcome(if is_fed { "feed" } else { "local" });
                self.is_adopted = true;
                self.switched = Some((self.film, audio));
                Next::DONE
            }
            AudioPick::Reopens { from } => self.reopen(flows, turn, audio, from),
            AudioPick::Failed { .. } => {
                flows.say(turn, "player: local audio switch unavailable; replanning");
                self.ask(flows, turn)
            }
        }
    }

    /// The system's own switch into Dolby would pause and start again without an end: the same plan is mounted anew, and opens
    /// with the picked track.
    fn reopen(
        &mut self,
        flows: &mut PlayerFlow,
        turn: &mut Turn<'_>,
        audio: i32,
        from: Option<i32>,
    ) -> Next {
        let from = from.map_or_else(|| "-".to_owned(), |from| from.to_string());
        let line =
            format!("player: audio switch into Dolby reopens at position from={from} to={audio}");
        flows.say(turn, line);
        self.reopens_since = turn.ms;
        self.is_paused = turn.world.film(self.film).media == Media::Paused;
        self.position = flows.replan_seek_position(turn);
        flows.close_for_remount(turn);
        if let Err(trouble) = flows.switch_audio_in_play(turn, audio) {
            return self.fail(flows, turn, &trouble);
        }
        flows.save_track_picks(turn);
        flows.note_track_outcome("reopened");
        let start = flows.place_remount(self.position);
        flows.begin_loading(turn);
        self.step = Step::Reopened;
        Next::Call(OpenFilm::at(start, self.is_paused))
    }

    fn reopened(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        if flows.replacement.take().is_some() {
            let time = turn.ms - self.reopens_since;
            flows.say(turn, format!("player: audio reopen opened ms={time}"));
        }
        flows.show_tracks(turn);
        self.is_adopted = true;
        let media = flows.attempt.as_ref().and_then(|a| a.media.as_ref());
        let film = media.map_or(self.film, |media| media.number);
        self.switched = self.wish.audio.map(|audio| (film, audio));
        Next::DONE
    }

    fn ask(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        self.is_paused = turn.world.film(self.film).media == Media::Paused;
        self.position = flows.replan_seek_position(turn);
        // After a lowering the new plan goes on asking for it.
        let lowered = flows.lowered_step(turn, OPERATION);
        self.lowered = lowered.as_ref().and_then(|l| l.bandwidth_estimate_kbps);
        let wanted = NewPlan::Tracks {
            position: Some(self.position),
            audio: self.wish.audio,
            subtitle: self.wish.subtitle,
        };
        let Some(asked) = flows.ask_new_plan(turn, wanted, lowered) else {
            return Next::DONE;
        };
        self.step = Step::Answered;
        let answer = Wait::answer(asked).while_attempt();
        Next::Wait(answer.within(turn, ANSWERS_WITHIN))
    }

    fn hear(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        let answer = match flows.new_plan(input) {
            Ok(answer) => answer,
            Err(trouble) => return self.fail(flows, turn, &trouble),
        };
        let outcome = answer.decision.outcome.as_deref().unwrap_or_default();
        let or_dash = |index: Option<i32>| index.map_or("-".to_owned(), |index| index.to_string());
        let (audio, subtitle) = (or_dash(self.wish.audio), or_dash(self.wish.subtitle));
        let line =
            format!("player: track change outcome={outcome} audio={audio} subtitle={subtitle}");
        flows.say(turn, line);
        if !flows.is_current(self.film) {
            return Next::DONE;
        }
        if !flows.is_for_this_session(&answer.decision) {
            let line = "player: track change refused; playback continues unchanged";
            flows.say(turn, line);
            return Next::DONE;
        }
        if self.keeps_film(flows, turn, &answer) {
            return self.adopt_in_place(flows, turn, answer);
        }
        self.is_adopted = true;
        flows.note_track_outcome("replanned");
        self.step = Step::Remounted;
        Next::Call(MountTracks::of(
            answer,
            self.lowered,
            self.position,
            self.is_paused,
        ))
    }

    /// Only the subtitle changes, and nothing that the film's opening has to know.
    fn keeps_film(&self, flows: &PlayerFlow, turn: &mut Turn<'_>, answer: &NewPlanAnswer) -> bool {
        if self.wish.audio.is_some() {
            return false;
        }
        if let Some(change) = answer.change {
            let line = format!("player: subtitle answer changes {change}; remounting");
            flows.say(turn, line);
            return false;
        }
        !answer.subtitle_opens_source
    }

    fn adopt_in_place(
        &mut self,
        flows: &mut PlayerFlow,
        turn: &mut Turn<'_>,
        answer: Box<NewPlanAnswer>,
    ) -> Next {
        if let Err(trouble) = flows.take_plan(turn, *answer) {
            return self.fail(flows, turn, &trouble);
        }
        flows.change_subtitle(turn, self.film);
        flows.say(turn, "player: subtitle switched in place");
        flows.save_track_picks(turn);
        flows.show_tracks(turn);
        self.is_adopted = true;
        Next::DONE
    }

    /// Nobody hears of a change that was called off or took too long: the film plays on as it is.
    fn fail(&self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, trouble: &Trouble) -> Next {
        if !trouble.is_cancelled && !flows.is_session_over(turn, trouble) {
            flows.say_trouble(turn, "track change", trouble);
        }
        Next::DONE
    }
}

impl Flow for ChangeTracks {
    fn who(&self) -> Who {
        Who::ChangingTracks
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            Step::Begin => self.begin(flows, turn),
            Step::AudioPicked => self.hear_audio(flows, turn),
            Step::Answered => self.hear(flows, turn, input),
            Step::Reopened | Step::ReopenedUsable | Step::Remounted => match no_failure(input) {
                Err(trouble) => self.fail(flows, turn, &trouble),
                Ok(_) if matches!(self.step, Step::Reopened) => {
                    self.step = Step::ReopenedUsable;
                    Next::Call(Box::new(OpenedReplacement::default()))
                }
                Ok(_) if matches!(self.step, Step::ReopenedUsable) => self.reopened(flows, turn),
                Ok(_) => Next::DONE,
            },
        }
    }

    fn released(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) {
        // A change that came to nothing never makes its pick the viewer's choice.
        if let Some((play, pick)) = self.pick.filter(|_| !self.is_adopted) {
            turn.world.refuse_track(play, pick);
        }
        (flows.is_seeking, flows.is_remounting) = (false, false);
        flows.end_replan_seeks(turn);
        if let (Some((film, audio)), Some(attempt)) = (self.switched, self.attempt) {
            flows.begin_audio_report(turn, attempt, film, audio);
        }
        flows.change_ended(turn, self.attempt, self.then);
    }
}
