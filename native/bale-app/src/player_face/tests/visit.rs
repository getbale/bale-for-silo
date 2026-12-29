//! A visit to the player: the face, a pretended drawing, and a host that does what it is asked.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bale_core::api::{Api, ApiError, Stop};
use bale_core::buffering::Pill;
use bale_core::calendar_calls::clock::Region;
use bale_core::catalog::address::Address;
use bale_core::catalog::title::Title;
use bale_core::playback_stats::rows::ShelfArgs;
use bale_core::test_http::{Reply, TestServer};
use bale_core::viewer_settings::ViewerSettings;
use serde_json::{Value, json};
use ui::player_content::{Button, Event};

use super::screen::Screen;
use crate::player_face::calls::{Answer, Call};
use crate::player_face::facts::{Facts, Media};
use crate::player_face::request::{NextPlay, Picture, Request, Step, Timer};
use crate::player_face::{Console, Now, Opened, PlayerFace, Playing, Press};

pub const ENTER: i32 = 13;
pub const SPACE: i32 = 32;
pub const LEFT: i32 = 37;
pub const UP: i32 = 38;
pub const RIGHT: i32 = 39;
pub const DOWN: i32 = 40;
pub const MEDIA_PLAY_PAUSE: i32 = 179;
/// "Navigation accept".
pub const REMOTE_SELECT: i32 = 142;
pub const PAD_A: i32 = 195;
pub const PAD_MENU: i32 = 207;
pub const NEXT_CHAPTER: i32 = 199;
pub const PREVIOUS_CHAPTER: i32 = 200;
pub const LEFT_TRIGGER: i32 = 201;
pub const RIGHT_TRIGGER: i32 = 202;

pub const SERVER: &str = "https://s.example";

pub struct Visit {
    pub face: PlayerFace,
    pub facts: Facts,
    /// The layer has the keyboard's focus: keys that the page has no use for go to it.
    has_host_focus: bool,
    pub screen: Screen,
    pub settings: ViewerSettings,
    /// What the face asked for, in words: see [`word`].
    asked: Vec<String>,
    pub next_play: Option<NextPlay>,
    pub calls: Vec<Call>,
    pub pictures: Vec<(Picture, String)>,
    pub timers: Vec<(Timer, Duration)>,
    /// The playback's figures, as the host reads them.
    pub figures: Option<ShelfArgs>,
}

pub fn title(answer: &Value) -> Arc<Title> {
    Arc::new(Title::read(answer.to_string().as_bytes(), SERVER).unwrap())
}

pub fn opened(answer: &Value) -> Opened {
    Opened {
        title: title(answer),
        library: Some("9".to_owned()),
        file: None,
        override_position: None,
        keeps_place: false,
        episode_number_end: None,
        is_debug_url: false,
    }
}

/// A film with two audio tracks, two subtitles and three chapters.
pub fn film() -> Value {
    json!({ "content_id": "film", "type": "movie", "title": "Night Drive", "year": 2026,
        "versions": [{ "file_id": "42", "resolution": "1080p",
            "audio_tracks": [
                { "language": "eng", "codec": "aac", "channels": 2, "default": true },
                { "language": "jpn", "codec": "ac3", "channels": 6 }],
            "subtitle_tracks": [
                { "index": 3, "language": "eng", "codec": "subrip" },
                { "index": 4, "language": "fre", "codec": "subrip" }],
            "chapters": [
                { "start_seconds": 0, "title": "Opening", "thumbnail_url": "/c/1.jpg" },
                { "start_seconds": 300, "title": " " },
                { "start_seconds": 600, "title": "The end", "thumbnail_url": "/c/3.jpg" }] }] })
}

/// The fourth of a season, with a recap, an intro and credits.
pub fn episode() -> Value {
    json!({ "content_id": "e1-4", "type": "episode", "title": "Its own name", "series_title": "The Show",
        "series_id": "show", "season_number": 1, "episode_number": 4,
        "versions": [{ "file_id": "42",
            "audio_tracks": [{ "language": "eng", "codec": "aac", "channels": 2, "default": true }],
            "recap": { "start": 0, "end": 25 }, "intro": { "start": 30, "end": 90 },
            "credits": { "start": 900, "end": 960 } }] })
}

/// A plan that plays the file 42 with its first audio track and without subtitles.
pub fn plan() -> Value {
    json!({ "delivery": "original_http", "source": { "media_file_id": "42", "video_codec": "h264",
        "audio_codec": "aac", "audio_channels": 2, "height": 1080, "duration_seconds": 1000 },
        "selected_tracks": { "audio": { "index": 0 } } })
}

/// Some figures of a playback, in the host's words.
pub fn figures() -> ShelfArgs {
    let stats = json!({ "play_method": "Direct play", "container": "mkv", "notes": [], "buffering_count": 0,
        "buffering_seconds": 0.0, "delivery": "Original HTTP", "video_codec": "h264", "audio_codec": "aac",
        "resolution": "1920×1080", "frame_rate": 24.0, "playback_rate": null, "phase": "Playing", "source": "mkv", "stalls": 0,
        "dropped_frames": 0, "backend_display_name": "Engine", "backend_route": "ffmpeg" });
    serde_json::from_value(json!({ "stats": stats, "display": null })).unwrap()
}

/// Where a film's end is told as "8:15 PM".
pub fn region() -> Region {
    Region {
        pattern: "h:mm tt".to_owned(),
        separator: ":".to_owned(),
        am: "AM".to_owned(),
        pm: "PM".to_owned(),
    }
}

/// The viewer's settings as a server has them.
pub fn settings(values: &[(&str, Value)]) -> ViewerSettings {
    let settings = ViewerSettings::default();
    change_settings(&settings, values);
    settings
}

pub fn change_settings(settings: &ViewerSettings, values: &[(&str, Value)]) {
    let row = |(key, value): &(&str, Value)| json!({ "key": format!("playback.{key}"), "value": value, "scope": "profile" });
    let items: Vec<Value> = values.iter().map(row).collect();
    let body = json!({ "items": items, "revision": 1 }).to_string();
    let server = TestServer::start(move |_| Reply::Full {
        status: 200,
        headers: Vec::new(),
        body: body.clone().into_bytes(),
    });
    let stop = Stop::default();
    let api = Api {
        server: &server.base,
        headers: &[],
        stop: &stop,
    };
    settings.read_playback(api, settings.viewer()).unwrap();
}

/// A film that plays its hundredth second of a thousand.
pub fn playing() -> Facts {
    Facts {
        now_ms: 100_000,
        position: 100.0,
        duration: 1000.0,
        skip_target: f64::NAN,
        rate: 1.0,
        // 20:00.
        day_seconds: 72_000.0,
        media: Media::Playing,
        flags: Facts::ACTIVE
            | Facts::HAS_ATTEMPT
            | Facts::CAN_SEEK
            | Facts::STARTED
            | Facts::IS_SHOWN
            | Facts::RUNNING
            | Facts::ANIMATIONS,
    }
}

/// A request in short words, so that a test can name a whole list of them.
pub fn word(request: &Request) -> String {
    match request {
        Request::Log(line) => format!("log {}", line.trim_start_matches("player: ")),
        Request::SeekTo(target) => format!("seek {target}"),
        Request::EndAt(target) => format!("end at {target}"),
        Request::Toggle(way) => format!("toggle {way}"),
        Request::PickAudio(index) => format!("audio {index}"),
        Request::PickSubtitle(index) => format!("subtitle {index}"),
        Request::AnswerPill(answer) => format!("pill {answer:?}"),
        Request::Retry => "retry".to_owned(),
        Request::Leave => "leave".to_owned(),
        Request::RecordReturn(None) => "return none".to_owned(),
        Request::RecordReturn(Some(played)) => format!(
            "return {} {} season {:?} finished {:?}",
            played.series_id, played.episode_id, played.season, played.finished
        ),
        Request::BeginStart => "begin start".to_owned(),
        Request::DropStart => "drop start".to_owned(),
        Request::ReadFigures => "read figures".to_owned(),
        Request::PlayNext(_) => "play next".to_owned(),
        Request::GiveUp => "give up".to_owned(),
        Request::CoverSubtitles {
            is_covered,
            milliseconds,
        } => format!("subtitles covered {is_covered} {milliseconds}"),
        Request::HideSubtitles(is_hidden) => format!("subtitles hidden {is_hidden}"),
        Request::ShowHost(is_shown) => format!("host shown {is_shown}"),
        Request::LetHostFocus(takes) => format!("host takes focus {takes}"),
        Request::FocusHost => "focus host".to_owned(),
        Request::FocusPage => "focus page".to_owned(),
        Request::Announce(name) => format!("say {name}"),
        Request::Toast(text) => format!("toast {text}"),
        Request::ShowVersionNotice(text) => format!("notice {text}"),
        Request::HideVersionNotice => "no notice".to_owned(),
    }
}

impl Visit {
    /// The page is there, and nothing was started.
    pub fn of(opened: Opened, settings: ViewerSettings) -> Self {
        let console = Console {
            clock: region(),
            server: SERVER.to_owned(),
            ..Console::default()
        };
        Self {
            face: PlayerFace::new(opened, console, settings.clone()),
            facts: playing(),
            screen: Screen::default(),
            settings,
            asked: Vec::new(),
            next_play: None,
            has_host_focus: false,
            calls: Vec::new(),
            pictures: Vec::new(),
            timers: Vec::new(),
            figures: Some(figures()),
        }
    }

    /// It plays, and what that asked for is over.
    pub fn plays(answer: &Value) -> Self {
        Self::plays_with(opened(answer), &[])
    }

    pub fn plays_with(opened: Opened, values: &[(&str, Value)]) -> Self {
        let mut visit = Self::of(opened, settings(values));
        visit.start(1, &plan());
        visit.with(PlayerFace::film_began);
        visit.take();
        visit.calls.clear();
        visit
    }

    /// Another attempt, for which the server decided on this plan.
    pub fn start(&mut self, attempt: u64, plan: &Value) {
        self.with(|face, now| face.begin_attempt(attempt, now));
        self.take_plan(plan);
    }

    pub fn take_plan(&mut self, plan: &Value) {
        let plan = serde_json::from_value(plan.clone()).unwrap();
        let playing = Playing::new(plan, (None, None));
        self.face.take_plan(Some("42".to_owned()), playing);
    }

    /// One call into the face, and all that follows from it.
    pub fn with(&mut self, call: impl FnOnce(&mut PlayerFace, Now) -> Vec<Step>) {
        self.ask(|face, now| ((), call(face, now)));
    }

    pub fn ask<T>(&mut self, call: impl FnOnce(&mut PlayerFace, Now) -> (T, Vec<Step>)) -> T {
        let (answer, steps) = call(&mut self.face, (self.facts, &mut self.screen));
        self.carry_out(steps);
        // The drawing posts its events.
        while !self.screen.events.is_empty() {
            let event = self.screen.events.remove(0);
            self.drawn(event);
        }
        answer
    }

    pub fn drawn(&mut self, event: Event) {
        self.with(|face, now| face.drawn(event, now));
    }

    fn carry_out(&mut self, steps: Vec<Step>) {
        for step in steps {
            match step {
                Step::Ask(request) => self.host_does(request),
                Step::Call(call) => self.calls.push(call),
                Step::Picture(picture, address) => {
                    self.pictures.push((picture, address.url().to_owned()));
                }
                Step::Wait(timer, time) => self.timers.push((timer, time)),
            }
        }
    }

    fn host_does(&mut self, request: Request) {
        self.asked.push(word(&request));
        match request {
            Request::SeekTo(target) => self.facts.skip_target = target,
            Request::EndAt(target) => {
                self.set(Facts::ENDED, true);
                self.facts.position = target;
                self.facts.media = Media::Paused;
            }
            Request::Toggle(_) => {
                self.facts.media = match self.facts.media {
                    Media::Paused => Media::Playing,
                    _ => Media::Paused,
                };
            }
            Request::Leave => self.set(Facts::LEAVING, true),
            Request::ReadFigures => self.read_figures(),
            Request::PlayNext(next) => self.next_play = Some(*next),
            Request::FocusHost => self.host_focus(true),
            Request::FocusPage => self.host_focus(false),
            Request::ShowVersionNotice(_) => self.set(Facts::NOTICE_SHOWS, true),
            Request::HideVersionNotice => self.set(Facts::NOTICE_SHOWS, false),
            _ => {}
        }
    }

    fn host_focus(&mut self, has_focus: bool) {
        self.has_host_focus = has_focus;
        self.with(|face, now| face.host_focus(has_focus, now));
    }

    pub fn read_figures(&mut self) {
        let figures = self.figures.take();
        self.with(|face, now| face.figures(figures.as_ref(), now));
        self.figures = figures;
    }

    pub fn set(&mut self, flag: u32, is_on: bool) {
        if is_on {
            self.facts.flags |= flag;
        } else {
            self.facts.flags &= !flag;
        }
    }

    /// A seek that ran came to its end there.
    pub fn arrive(&mut self) {
        self.facts.position = self.facts.heading();
        self.facts.skip_target = f64::NAN;
    }

    /// Some milliseconds later, while the film stands: one tick.
    pub fn wait(&mut self, milliseconds: i64) -> bool {
        self.facts.now_ms += milliseconds;
        self.ask(PlayerFace::tick)
    }

    /// The film goes on for so many seconds, tick by tick.
    pub fn play_on(&mut self, seconds: f64) {
        for _ in 0..(seconds * 10.0).round() as usize {
            self.facts.position += 0.1;
            self.wait(100);
        }
    }

    /// The film is there, and the tick after sees it.
    pub fn at(&mut self, position: f64) {
        self.facts.position = position;
        self.wait(100);
    }

    /// As the page gets a key, and then the drawing when it has the focus. True: one of them took it.
    pub fn key(&mut self, key: i32, is_down: bool, is_first: bool) -> bool {
        let press = Press {
            key,
            is_down,
            is_first,
            has_modifier: false,
        };
        self.press(press)
    }

    pub fn press(&mut self, press: Press) -> bool {
        self.ask(|face, now| face.key(press, now))
            || self.has_host_focus && self.press_in_layer(press, press.key)
    }

    pub fn press_in_layer(&mut self, press: Press, sent: i32) -> bool {
        self.ask(|face, now| face.key_in_layer(press, sent, now))
    }

    /// Down and up again.
    pub fn tap(&mut self, key: i32) -> bool {
        let is_taken = self.key(key, true, true);
        self.key(key, false, false);
        is_taken
    }

    pub fn back(&mut self) {
        self.with(PlayerFace::back);
    }

    pub fn quality_pill(&mut self, pill: Option<Pill>) {
        self.with(|face, now| face.quality_pill_came(pill, now));
    }

    /// What the face asked for since the last time.
    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.asked)
    }

    /// The same without the host's element, its focus and Narrator.
    pub fn take_deeds(&mut self) -> Vec<String> {
        let mut asked = self.take();
        asked.retain(|word| {
            let is_of_host = word.starts_with("host ") || word.starts_with("focus ");
            !is_of_host && !word.starts_with("say ") && !word.starts_with("subtitles ")
        });
        asked
    }

    /// What Narrator says of the focus now.
    pub fn said(&self) -> &str {
        &self.face.announced
    }

    pub fn button(&self, glyph: &str) -> Option<&Button> {
        let content = self.screen.content.as_ref()?;
        content.buttons.iter().find(|button| button.glyph == glyph)
    }

    /// The oldest call gets this answer.
    pub fn answer(&mut self, answer: Result<Answer, ApiError>) -> Call {
        let call = self.calls.remove(0);
        let asked = call.clone();
        self.with(|face, now| face.answered(asked, answer, now));
        call
    }

    /// The oldest picture comes, or can't be read.
    pub fn picture(&mut self, file: Option<&str>) -> String {
        let (picture, url) = self.pictures.remove(0);
        let file = file.map(PathBuf::from);
        self.with(|face, now| face.picture(picture, file, now));
        url
    }

    pub fn time_up(&mut self) -> Duration {
        let (timer, time) = self.timers.remove(0);
        self.with(|face, now| face.waited(timer, now));
        time
    }
}

pub fn address(url: &str) -> Address {
    Address::web(url).unwrap()
}
