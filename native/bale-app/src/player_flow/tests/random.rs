//! Anything at any time. The pretended world checks what must always hold as each order comes (one film open, one session
//! attached, nothing begins after the end), and the bench looks at the end that nothing was left behind.

use bale_core::buffering::Mode;
use bale_core::film_order::Failure;
use bale_core::player_session::ended::ServerEnd;
use serde_json::json;

use super::bench::{Bench, Says, kind_of};
use super::plans::{self, Delivery, unavailable};
use super::pretended::Due;
use crate::player_face::facts::Media;
use crate::player_face::request::{NextPlay, PillAnswer, Request};
use crate::player_flow::debug::{Command, Hang};
use crate::player_flow::errors::{SessionOver, Trouble};
use crate::player_flow::films::{AudioPick, Button, FilmNews, ForwardReads, Reads};
use crate::player_flow::order::{Answer, Event, Leave};
use crate::player_flow::playback_control::Control;

const VISITS: u64 = 300;
const STEPS: u32 = 100;

/// Every kind of answer, so that each comes only when it is drawn.
const KINDS: [&str; 25] = [
    "settled",
    "memory",
    "prepare",
    "claims",
    "probe",
    "start",
    "plan",
    "attach",
    "post",
    "watch",
    "watch ends",
    "abandon",
    "stop",
    "summary",
    "save",
    "look",
    "hdr",
    "match",
    "restore",
    "read",
    "open",
    "film seek",
    "film audio",
    "close",
    "any",
];

/// The same numbers every time (xorshift).
struct Dice(u64);

impl Dice {
    fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % end
    }

    fn one_in(&mut self, times: u64) -> bool {
        self.below(times) == 0
    }

    fn of<T: Clone>(&mut self, all: &[T]) -> T {
        let at = self.below(all.len() as u64);
        all[usize::try_from(at).unwrap()].clone()
    }

    fn trouble(&mut self) -> Trouble {
        let plain = Trouble::new("IOException", 5);
        match self.below(5) {
            0 => Trouble {
                is_network: true,
                can_pass: true,
                ..plain
            },
            1 => Trouble::cancelled(),
            2 => Trouble {
                session: Some(SessionOver::Lost),
                ..plain
            },
            3 => Trouble {
                session: Some(SessionOver::Ended(ServerEnd::Administrator)),
                ..plain
            },
            _ => plain,
        }
    }

    fn media(&mut self) -> Media {
        self.of(&[
            Media::Playing,
            Media::Playing,
            Media::Paused,
            Media::Buffering,
            Media::Opening,
            Media::None,
        ])
    }

    fn reads(&mut self) -> Reads {
        let forward = ForwardReads {
            is_complete: self.one_in(2),
            has_broken: self.one_in(3),
            has_no_media: self.one_in(8),
            ..ForwardReads::default()
        };
        Reads {
            has_given_up: self.one_in(8),
            forward: self.one_in(2).then_some(forward),
            downloaded: Some(self.below(100_000_000).cast_signed()),
        }
    }

    /// The server or the film says something else than usual.
    fn surprise(&mut self, bench: &mut Bench, due: &Due) {
        let kind = kind_of(due);
        let failure = self.of(&[
            Failure::Cancelled,
            Failure::RangeRefused,
            Failure::EmptyTail,
            Failure::PacketsRefused,
            Failure::Unplayable("no"),
            Failure::Audio {
                decoder_unsupported: true,
            },
            Failure::Engine { hresult: 5 },
        ]);
        match kind {
            "read" | "open" => bench.refuses(kind, failure, self.one_in(2)),
            "film seek" => bench.says(kind, Says::News(FilmNews::SeekRefused(5))),
            "film audio" => {
                let pick = self.of(&[
                    AudioPick::Plays { is_fed: true },
                    AudioPick::Reopens { from: Some(0) },
                    AudioPick::Failed { is_decoder: true },
                ]);
                bench.says(kind, Says::News(FilmNews::Audio(pick)));
            }
            "start" if self.one_in(2) => bench.says(kind, Says::Decides(unavailable("No."))),
            "plan" => match self.below(5) {
                0 => bench.says(kind, Says::Decides(unavailable("No."))),
                1 => bench.says(kind, Says::OtherRoute),
                2 => bench.says(kind, Says::OtherSession),
                3 => bench.says(kind, Says::Changes("video")),
                _ => bench.fails(kind, self.trouble()),
            },
            "hdr" | "memory" => bench.says(kind, Says::Answer(Answer::Is(false))),
            "watch" | "watch ends" | "close" => {}
            _ => bench.fails(kind, self.trouble()),
        }
    }

    fn answer_something(&mut self, bench: &mut Bench) {
        let is_watch = |due: &Due| kind_of(due) == "watch";
        let due: Vec<usize> = (bench.world.due.iter().enumerate())
            .filter(|(_, due)| !is_watch(due))
            .map(|(at, _)| at)
            .collect();
        if due.is_empty() {
            return;
        }
        let at = self.of(&due);
        let due = bench.world.due.remove(at);
        if self.one_in(6) {
            self.surprise(bench, &due);
        }
        bench.answer(due);
    }

    fn request(&mut self) -> Request {
        let place = self.below(3_700) as f64;
        let track = i32::try_from(self.below(3)).unwrap();
        match self.below(14) {
            0..=3 => Request::SeekTo(place),
            4 => Request::Toggle("remote"),
            5 | 6 => Request::PickAudio(track),
            7 => Request::PickSubtitle(track - 1),
            8 => Request::AnswerPill(self.of(&[
                PillAnswer::Primary,
                PillAnswer::Keep,
                PillAnswer::Back,
            ])),
            9 => Request::Retry,
            10 => Request::EndAt(plans::LENGTH),
            11 | 12 => Request::BeginStart,
            _ => Request::DropStart,
        }
    }

    fn command(&mut self) -> Command {
        match self.below(6) {
            0 => Command::Control(Control::Play),
            1 => Command::Control(Control::Pause),
            2 => Command::Seek {
                seconds: self.below(4_000) as f64,
                pauses: self.one_in(2),
            },
            3 => Command::PickAudio(1),
            4 => Command::Fail,
            _ => Command::Stall(8_000),
        }
    }

    fn news(&mut self) -> FilmNews {
        self.of(&[
            FilmNews::Broke,
            FilmNews::WrongPicture,
            FilmNews::Ended,
            FilmNews::PictureSize,
            FilmNews::Button(Button::Pause),
            FilmNews::Button(Button::Play),
        ])
    }

    fn goes_away(&mut self, bench: &mut Bench) {
        match self.below(6) {
            0 => bench.send(Event::Back),
            1 => bench.send(Event::Suspend(Leave::Suspended)),
            2 => bench.send(Event::Suspend(Leave::Background(7))),
            3 => bench.send(Event::Resume {
                is_in_background: false,
            }),
            4 => bench.send(Event::LeaveScreen),
            _ => bench.ask(Request::PlayNext(Box::new(NextPlay {
                title: plans::title(None),
                launch: plans::launch(),
                episode_number_end: None,
                played: None,
            }))),
        }
    }

    fn step(&mut self, bench: &mut Bench) {
        match self.below(100) {
            0..=54 => self.answer_something(bench),
            55..=69 => bench.pass(self.of(&[0, 50, 100, 1_000, 4_000])),
            70..=71 => bench.pass(self.of(&[15_000, 46_000, 130_000])),
            72..=81 => bench.ask(self.request()),
            82..=85 => {
                bench.debug(self.command());
            }
            86..=88 if !bench.world.films.is_empty() => bench.hear(self.news()),
            89..=92 if !bench.world.films.is_empty() => {
                bench.film().now.media = self.media();
                bench.film().reads = self.reads();
                bench.hear(FilmNews::Runs);
            }
            93 if bench.is_due("watch") => {
                let end = self.one_in(2).then_some(ServerEnd::Administrator);
                bench.end_session(end);
            }
            94 => bench.is_offline = !bench.is_offline,
            95 => bench.world.hang = Some(self.of(&[Hang::Open, Hang::Ready])),
            96 => bench.world.seek_hangs = true,
            97 if self.one_in(2) => bench.world.network_changes += 1,
            97 => bench.send(Event::ServerBack),
            98 if self.one_in(3) => self.goes_away(bench),
            _ => {}
        }
    }

    fn bench(&mut self) -> Bench {
        let mut bench = Bench::of(plans::title(Some(500.0)), plans::request());
        bench.offer.delivery = self.of(&[Delivery::Original, Delivery::Remux, Delivery::Hls]);
        bench.offer.can_reanchor = !self.one_in(5);
        bench.offer.plan =
            json!({ "available_qualities": [{ "label": "720p", "bitrate_kbps": 4_000 }] });
        if self.one_in(4) {
            bench.offer.plan["source"] = json!({ "dynamic_range": "hdr10" });
            bench.world.asked.has_hdr_output = true;
        }
        bench.world.mode = self.of(&[Mode::Ask, Mode::Always, Mode::Never]);
        bench.world.obeys = !self.one_in(5);
        bench.world.switches_audio = self.one_in(2);
        bench.world.subtitle_fails = self.one_in(5);
        bench.world.opens.is_rav1g = self.one_in(4);
        bench.world.controls_take = self.one_in(4);
        bench.world.switches.matches_frame_rate = self.one_in(8);
        bench
    }
}

/// Whoever has the pipeline waits for something that will come: an answer, or a time.
fn assert_something_comes(bench: &Bench) {
    let Some(who) = bench.flow.pipeline.who() else {
        return;
    };
    let comes = bench.world.due.iter().any(|due| kind_of(due) != "watch");
    // The start budget ends that one, with the clock.
    let media = bench.flow.attempt.as_ref().and_then(|a| a.media.as_ref());
    let hangs = media.is_some_and(|media| bench.flow.hangs(media.number, Hang::Open));
    assert!(
        comes || hangs || bench.flow.next_wake().is_some(),
        "{who:?} waits for nothing: {:#?}",
        bench.world.trace
    );
}

fn visit(seed: u64) {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut bench = dice.bench();
    if dice.one_in(4) {
        // From its start on. The others have a picture first.
        KINDS.iter().for_each(|kind| _ = bench.hold(kind));
        bench.send(Event::Loaded);
    } else {
        bench.send(Event::Loaded);
        if !bench.world.films.is_empty() {
            bench.film().now.media = Media::Playing;
        }
        bench.pass(1_000);
        KINDS.iter().for_each(|kind| _ = bench.hold(kind));
    }
    for _ in 0..STEPS {
        dice.step(&mut bench);
        assert_something_comes(&bench);
    }
    bench.world.obeys = true;
}

#[test]
fn whatever_happens_nothing_is_left_behind() {
    for seed in 1..=VISITS {
        let visit = std::panic::catch_unwind(|| visit(seed));
        assert!(visit.is_ok(), "seed {seed}");
    }
}
