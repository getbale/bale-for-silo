use bale_core::playback_closed_captions::ClosedCaptionsState;

use super::screen::Screen;
use super::visit::{self, ENTER, RIGHT, SERVER, film, opened, plan, word};
use crate::player_face::facts::Facts;
use crate::player_face::guarded::GuardedFace;
use crate::player_face::request::Step;
use crate::player_face::{Console, PlayerFace, Playing, Press};

struct Guarded {
    face: GuardedFace,
    facts: Facts,
    screen: Screen,
}

/// What the host did after a panic.
const AFTER: [&str; 7] = [
    "log controls failed",
    "subtitles hidden false",
    "subtitles covered false 0",
    "host takes focus false",
    "host shown false",
    "focus page",
    "toast This couldn't open",
];

fn words(steps: &[Step]) -> Vec<String> {
    let asked = steps.iter().filter_map(|step| match step {
        Step::Ask(request) => Some(word(request)),
        _ => None,
    });
    asked.collect()
}

fn down(key: i32) -> Press {
    Press {
        key,
        is_down: true,
        is_first: true,
        has_modifier: false,
    }
}

impl Guarded {
    fn plays() -> Self {
        let console = Console {
            server: SERVER.to_owned(),
            ..Console::default()
        };
        let face = PlayerFace::new(opened(&film()), console, visit::settings(&[]));
        let mut guarded = Self {
            face: GuardedFace::new(face),
            facts: visit::playing(),
            screen: Screen::default(),
        };
        let now = (guarded.facts, &mut guarded.screen as _);
        guarded.face.begin_attempt(1, now);
        guarded.take_plan(Some(0));
        let now = (guarded.facts, &mut guarded.screen as _);
        guarded.face.film_began(now);
        guarded.tracks(ClosedCaptionsState::new());
        guarded
    }

    fn take_plan(&mut self, subtitle: Option<i32>) {
        let playing = Playing::new(serde_json::from_value(plan()).unwrap(), (None, subtitle));
        self.face.take_plan(Some("42".to_owned()), playing);
    }

    fn tracks(&mut self, captions: ClosedCaptionsState) {
        let now = (self.facts, &mut self.screen as _);
        self.face.tracks(captions, now);
    }

    fn key(&mut self, key: i32) -> (bool, Vec<String>) {
        let (is_taken, steps) = self.face.key(down(key), (self.facts, &mut self.screen));
        (is_taken, words(&steps))
    }

    fn back(&mut self) -> Vec<String> {
        words(&self.face.back((self.facts, &mut self.screen)))
    }

    fn tick(&mut self) -> (bool, Vec<Step>) {
        let now = (self.facts, &mut self.screen as _);
        self.face.enter(now, false, PlayerFace::tick)
    }

    /// The value under the subtitles' button.
    fn subtitles(&self) -> &str {
        let content = self.screen.content.as_ref().unwrap();
        let mut buttons = content.buttons.iter();
        &buttons
            .find(|button| button.glyph == "subtitles")
            .unwrap()
            .value
    }
}

#[test]
fn a_panic_costs_the_controls_until_the_next_key() {
    let mut player = Guarded::plays();
    player.screen.panics = true;
    let (is_taken, asked) = player.key(ENTER);
    assert!(is_taken);
    assert_eq!(asked, AFTER);
    // Whatever happens now does nothing, so that it doesn't fail again and again.
    let (outranks, steps) = player.tick();
    assert!(!outranks && steps.is_empty());
    assert!(player.face.awake().is_none());

    player.screen.panics = false;
    let (is_taken, asked) = player.key(ENTER);
    assert!(is_taken && player.screen.are_controls_shown);
    assert!(asked.contains(&"focus host".to_owned()));
    assert!(player.face.awake().is_some());
}

#[test]
fn a_release_or_a_repeat_doesnt_try_again() {
    let mut player = Guarded::plays();
    player.screen.panics = true;
    player.key(ENTER);
    let release = Press {
        is_down: false,
        ..down(RIGHT)
    };
    let repeat = Press {
        is_first: false,
        ..down(RIGHT)
    };
    for press in [release, repeat] {
        let (is_taken, steps) = player.face.key(press, (player.facts, &mut player.screen));
        assert!(!is_taken && steps.is_empty());
    }
}

#[test]
fn back_always_leaves() {
    // While it sleeps.
    let mut player = Guarded::plays();
    player.screen.panics = true;
    player.key(ENTER);
    assert_eq!(player.back(), ["leave"]);

    // And when Back itself is what fails.
    let mut player = Guarded::plays();
    player.key(ENTER);
    player.screen.panics = true;
    let asked = player.back();
    assert_eq!(asked[..7], AFTER);
    assert_eq!(asked[7..], ["leave"]);
}

#[test]
fn the_films_end_leaves_too() {
    let mut player = Guarded::plays();
    player.screen.panics = true;
    player.key(ENTER);
    let steps = (player.face).film_ends((player.facts, &mut player.screen));
    assert_eq!(words(&steps), ["leave"]);
}

#[test]
fn a_new_face_knows_what_the_host_has_told() {
    let mut player = Guarded::plays();
    player.screen.panics = true;
    player.key(ENTER);
    player.screen.panics = false;
    player.key(ENTER);
    assert_eq!(player.subtitles(), "English");

    // Also what it was told while it slept.
    player.screen.panics = true;
    player.back();
    let now = (player.facts, &mut player.screen as _);
    player.face.begin_attempt(2, now);
    player.take_plan(None);
    let mut captions = ClosedCaptionsState::new();
    captions.found = 1;
    captions.channel = 1;
    captions.is_selected = true;
    player.tracks(captions);
    player.screen.panics = false;
    player.key(ENTER);
    assert_eq!(player.subtitles(), "CC");
}

#[test]
fn the_start_screen_stays_away_when_the_film_began_during_the_sleep() {
    let mut player = Guarded::plays();
    player.screen.panics = true;
    player.key(ENTER);
    let now = (player.facts, &mut player.screen as _);
    player.face.film_began(now);
    player.screen.panics = false;
    player.facts.flags |= Facts::WAITS | Facts::STARTING;
    player.face.wake();
    player.tick();
    assert!(player.screen.overlay.iter().flatten().next().is_none());
}

#[test]
fn a_sleeping_face_still_says_where_the_page_goes_on() {
    let mut player = Guarded::plays();
    player.screen.panics = true;
    player.key(ENTER);
    let steps = (player.face).record_return((player.facts, &mut player.screen));
    assert_eq!(words(&steps), ["return none"]);
    let steps = (player.face).shut_down((player.facts, &mut player.screen));
    assert!(words(&steps).iter().all(|asked| !asked.contains("toast")));
}
