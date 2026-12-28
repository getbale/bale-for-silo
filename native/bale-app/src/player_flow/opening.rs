//! Opens a film for the plan of the attempt: the room, the last film's close and HDMI first, then the reader, and then
//! everything after it. What happens to the film once it has its picture is in film_news.rs.

use bale_core::display::requires_hdr10;
use bale_core::film_opening::StreamKind;
use bale_core::film_order::Failure;
use bale_core::tone_map::requires_tone_map;

use super::attempt::OpenFailure;
use super::debug::{Hang, ProbeFile};
use super::errors::Trouble;
use super::order::{Answer, FilmOrder, FilmParts, Order, Question};
use super::pipeline::{Ended, Flow, Input, Next, Until, Wait, Who};
use super::reanchoring::RemountRefusedRange;
use super::recovering::{Failed, Recover};
use super::world::{Opens, SubtitleAnswer, SubtitleCall};
use super::{PlayerFlow, Turn, timeline};
use crate::player_host::DisplayWish;

/// Decoders of the films before are gone by then, or won't be: a close that hangs must not keep the player.
pub const CLOSE_TIME: i64 = 5_000;

const NO_STREAM: &str = "The playback plan has no playable stream.";

/// Mounts the attempt's plan. It fails with what came before the engine: the caller has its own answer to that. What the
/// engine refuses is taken up as a failure of the film.
pub struct OpenFilm {
    /// The player's second.
    start: f64,
    is_paused: bool,
    /// The server refused this film's range before, and was asked for its place.
    range_refused: bool,
    film: u64,
    step: Step,
}

enum Step {
    Begin,
    HasRoom,
    LastFilmClosed,
    Probed,
    HdrEnabled,
    DisplayReady,
    Hangs,
    ReaderOpened,
    FilmOpened,
}

impl OpenFilm {
    pub fn at(start: f64, is_paused: bool) -> Box<Self> {
        Box::new(Self {
            start,
            is_paused,
            range_refused: false,
            film: 0,
            step: Step::Begin,
        })
    }

    pub fn after_refused_range(is_paused: bool) -> Box<Self> {
        let mut film = Self::at(0.0, is_paused);
        film.range_refused = true;
        film
    }
}

impl Flow for OpenFilm {
    fn who(&self) -> Who {
        Who::Starting
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        let next = self.take_step(flows, turn, input);
        if let Next::End(_) | Next::Become(_) = next
            && let Some(media) = flows.mount_mut(self.film)
        {
            media.is_mounting = false;
        }
        next
    }
}

impl OpenFilm {
    fn take_step(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            Step::Begin => {
                self.step = Step::HasRoom;
                Next::Wait(Wait::new(Until::Room))
            }
            Step::HasRoom => {
                if flows.is_attempt_over() {
                    return Next::End(Err(Trouble::stopped()));
                }
                let plan = flows.attempt.as_ref().and_then(|a| a.plan());
                let plan = plan.map(timeline::describe).unwrap_or_default();
                flows.say(turn, format!("player: {plan}"));
                self.step = Step::LastFilmClosed;
                Next::Wait(Wait::new(Until::Closed).within(turn, CLOSE_TIME))
            }
            Step::LastFilmClosed => {
                flows.note_slow_close(turn, &input, "mount");
                if flows.is_debug_file() {
                    self.step = Step::Probed;
                    return self.probe(flows, turn);
                }
                self.prepare_display(flows, turn)
            }
            Step::Probed => match input {
                Input::Done(Ok(())) => self.prepare_display(flows, turn),
                Input::Done(Err(trouble)) => Next::End(Err(trouble)),
                _ => Next::End(Err(Trouble::cancelled())),
            },
            Step::HdrEnabled if !matches!(input, Input::Answer(Answer::Is(true))) => {
                if flows.is_attempt_over() {
                    return Next::End(Err(Trouble::stopped()));
                }
                Next::Become(Recover::from(Failed {
                    hdr_output: true,
                    ..Failed::default()
                }))
            }
            Step::HdrEnabled | Step::DisplayReady => self.make_film(flows, turn),
            Step::Hangs => Next::End(Err(Trouble::cancelled())),
            Step::ReaderOpened => self.hear_reader(flows, turn, input),
            Step::FilmOpened => {
                if let Input::Cancelled = input {
                    return Next::End(Err(Trouble::cancelled()));
                }
                let opened = flows.mount(self.film).and_then(|media| media.film_opened);
                match opened {
                    Some(Err(failure)) => self.failed(flows, turn, failure),
                    _ => Next::End(flows.debug_refusal()),
                }
            }
        }
    }

    fn probe(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        self.film = flows.new_film(turn);
        flows.begin_mount(turn, self.film, self.is_paused, None);
        Next::Call(ProbeFile::of(self.film))
    }

    /// Originals that the console maps itself keep HDMI as it is.
    fn prepare_display(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        let Some(play) = flows.attempt.as_ref().and_then(|a| a.play.as_ref()) else {
            return Next::End(Err(Trouble::stopped()));
        };
        let versions = flows.title.versions();
        let is_mapped = requires_tone_map(&play.plan, !play.asked.has_hdr_output, versions, true);
        let needs_hdr = !is_mapped && requires_hdr10(&play.plan);
        let wish = DisplayWish::of(&play.plan);
        let switches = flows.debug.switches;
        if switches.pretends_hdr {
            turn.world.order(Order::LogPretendedHdr);
            return self.make_film(flows, turn);
        }
        self.step = if needs_hdr {
            Step::HdrEnabled
        } else {
            Step::DisplayReady
        };
        let question = match (needs_hdr, switches.matches_frame_rate) {
            (_, true) => Question::MatchDisplay(wish),
            (true, false) => Question::EnableHdr,
            (false, false) => Question::RestoreDisplay,
        };
        Next::Wait(Wait::answer(flows.ask(turn, question)))
    }

    fn make_film(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        // Back or the suspension may have come during the HDMI handshake.
        if flows.is_attempt_over() {
            return Next::End(Err(Trouble::stopped()));
        }
        // What a seek left on the screen isn't this film's.
        flows.subtitles(turn, SubtitleCall::Clear);
        if self.film == 0 {
            let Some(film) = flows.next_mount(turn, self.start, self.is_paused) else {
                return Next::End(Err(Trouble::invalid(NO_STREAM)));
            };
            self.film = film;
        }
        let opens = flows.ask_opening(turn, self.film, self.start, self.is_paused);
        if let Err(refused) = flows.check_debug_route() {
            return Next::End(Err(refused));
        }
        if let Some(refused) = opens.refused {
            return Next::End(Err(Trouble::invalid(refused)));
        }
        flows.show_what_opens(turn, self.film);
        if (flows.mount(self.film)).is_some_and(|m| m.hangs == Some(Hang::Open)) {
            flows.say(turn, "player: debug start-budget hang: open waits");
            self.step = Step::Hangs;
            return Next::Wait(Wait::new(Until::Time).while_mount(self.film));
        }
        self.read(flows, turn)
    }

    fn read(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        let start = flows.film_start(self.start);
        if let Some(media) = flows.mount_mut(self.film)
            && !std::mem::replace(&mut media.is_reading, true)
        {
            (turn.world).order(Order::Film(self.film, FilmOrder::Read(start)));
        }
        self.step = Step::ReaderOpened;
        Next::Wait(Wait::new(Until::ReaderOpened(self.film)).while_mount(self.film))
    }

    fn hear_reader(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        if let Input::Cancelled = input {
            return Next::End(Err(Trouble::cancelled()));
        }
        let opened = flows.mount(self.film).and_then(|media| media.reader_opened);
        let starts_at = match opened {
            Some(Ok(starts_at)) => starts_at,
            Some(Err(failure)) => return self.failed(flows, turn, failure),
            None => return Next::End(Err(Trouble::cancelled())),
        };
        if flows.is_mount_over(self.film) {
            return Next::End(Err(Trouble::stopped()));
        }
        let parts = flows.film_parts(turn, self.film, starts_at);
        (turn.world).order(Order::Film(self.film, FilmOrder::Open(parts)));
        self.step = Step::FilmOpened;
        Next::Wait(Wait::new(Until::FilmOpened(self.film)).while_mount(self.film))
    }

    fn failed(&self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, why: OpenFailure) -> Next {
        if flows.is_mount_over(self.film) {
            // Another film took this one's place while it opened: nothing of it counts any more.
            let is_replaced = !flows.is_attempt_over() && flows.mount(self.film).is_none();
            let ended = if is_replaced {
                Ok(())
            } else {
                Err(Trouble::stopped())
            };
            return Next::End(ended);
        }
        let can_reanchor = flows.attempt.as_ref().is_some_and(|a| a.can_reanchor());
        if why.failure == Failure::RangeRefused && !self.range_refused && can_reanchor {
            let (film, is_paused) = (self.film, self.is_paused);
            return Next::Become(RemountRefusedRange::of(film, is_paused, why));
        }
        if why.failure == Failure::PacketsRefused && super::is_debug_build() {
            let trouble = Trouble::of_film(why.failure);
            flows.say_trouble(turn, "FFmpeg open of the packet source", &trouble);
            turn.world.order(Order::RefusePackets);
            flows.close_mount(turn);
            let mut again = Self::at(self.start, self.is_paused);
            again.range_refused = self.range_refused;
            return Next::Become(again);
        }
        Next::End(flows.film_did_not_open(turn, self.film, why))
    }
}

impl PlayerFlow {
    pub(super) fn note_slow_close(&self, turn: &mut Turn<'_>, input: &Input, whose: &str) {
        if let Input::TimedOut = input {
            let line = format!(
                "player: previous mount still closing after {CLOSE_TIME} ms; continuing ({whose})"
            );
            self.say(turn, line);
        }
    }

    /// What the page and the log say of the film that opens now, and its subtitle.
    fn show_what_opens(&mut self, turn: &mut Turn<'_>, film: u64) {
        let Some(media) = self.mount(film) else {
            return;
        };
        let (delivery, duration) = (media.delivery.clone(), media.duration);
        (self.delivery, self.duration) = (delivery, duration);
        self.start_subtitles(turn, film);
        turn.world.order(Order::ForgetFigures);
        // The plan's word for it, never an address or the server's prose.
        let is_word = |word: &&str| {
            (1..80).contains(&word.len())
                && word.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        };
        let delivery = self.delivery.as_deref().filter(is_word);
        let delivery = delivery.unwrap_or("unknown");
        self.say(turn, format!("player: playable delivery={delivery}"));
    }

    fn start_subtitles(&mut self, turn: &mut Turn<'_>, film: u64) {
        // The place where it begins, before it has a clock.
        self.read_position(turn);
        let Some(start) = self.subtitle_start(film) else {
            return;
        };
        if let SubtitleAnswer::Started(started) = self.subtitles(turn, SubtitleCall::Start(start))
            && let Some(media) = self.mount_mut(film)
        {
            let pictures = started.pictures;
            media.pictures = pictures.map(|pictures| (pictures.stream, pictures.token));
        }
    }

    /// What the film's opening needs once its bytes can be read.
    fn film_parts(&mut self, turn: &mut Turn<'_>, film: u64, starts_at: f64) -> FilmParts {
        let Some(media) = self.mount_mut(film) else {
            return FilmParts::default();
        };
        // The clock of an HLS film reads 0 at the start of the segment that holds the place.
        if media.stream == StreamKind::Hls {
            media.timeline = media.timeline.starting_at(starts_at);
        }
        let codec = media.route.video_codec.clone();
        let codec = codec.filter(|_| media.has_source);
        let begins_at = media.timeline.source_for(0.0).unwrap_or(0.0);
        let pictures = media.pictures;
        self.describe_debug_route(turn);
        let mount = film;
        // After the reader, whose place the captions' times count from.
        let captions = self.subtitles(turn, SubtitleCall::OpenCaptions { mount, codec });
        if let Some(media) = self.mount_mut(film) {
            media.has_player = true;
        }
        FilmParts {
            pictures,
            captions: match captions {
                SubtitleAnswer::Token(token) => token,
                _ => 0,
            },
            begins_at,
        }
    }

    fn ask_opening(
        &mut self,
        turn: &mut Turn<'_>,
        film: u64,
        start: f64,
        is_paused: bool,
    ) -> Opens {
        let opens = self
            .opening_question(film, start, is_paused)
            .map(|question| turn.world.ask_opening(question))
            .unwrap_or_default();
        if let Some(media) = self.mount_mut(film) {
            media.route = opens.route.clone();
            media.route_words = opens.route_words;
            media.is_rav1g_route = opens.is_rav1g;
            media.has_source = opens.has_source;
            media.opens_at_start = media.is_forward_only() || opens.opens_at_start;
        }
        self.note_debug_route(opens.debug.clone());
        opens
    }

    /// What the engine refuses is neither the decoder's nor the network's fault: the film has failed like any other. What
    /// came before the engine is the caller's to answer.
    fn film_did_not_open(&mut self, turn: &mut Turn<'_>, film: u64, why: OpenFailure) -> Ended {
        let has_player = self.mount(film).is_some_and(|media| media.has_player);
        let trouble = Trouble::of_film(why.failure);
        match why.failure {
            Failure::EmptyTail => {
                if has_player {
                    let what = "FFmpeg open past the media's end";
                    self.say_trouble(turn, what, &trouble);
                }
                self.film_is_empty(turn, film);
            }
            Failure::Engine { hresult } => {
                self.say(turn, "player: engine could not open this stream");
                if let Some(media) = self.mount_mut(film) {
                    media.engine_refused = true;
                }
                let failed = Failed {
                    hresult,
                    ..Failed::default()
                };
                self.queue_failure(turn, film, failed);
            }
            _ if !why.was_engine => return Err(trouble),
            _ => {
                self.say_trouble(turn, "opened", &trouble);
                self.queue_failure(turn, film, Failed::by(&trouble));
            }
        }
        Ok(())
    }
}
