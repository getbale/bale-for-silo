//! The order of the server's answers makes no difference. A viewer visits a random series on two pages at once: on the late
//! one the answers come in any order and with the viewer's next steps between them, on the prompt one each comes at once. Both
//! end the same.
//!
//! The viewer goes by what the late page shows, and does nothing whose meaning depends on time itself. Two examples: a tab
//! may already be the shown one on the prompt page, where Select on it does nothing; and Mark Watched says something else
//! before the page knows what has been watched than after.

mod show;

use std::num::NonZero;
use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::catalog::Page;
use crate::catalog::title_json::{DrawOptions, Place, SectionKind, TitleJson};
use crate::title_page::TitlePage;
use crate::title_page::events::Extent;
use crate::title_page::focus::{CardSpot, Spot};
use show::{Change, Show, place_of};

static OPTIONS: LazyLock<DrawOptions> =
    LazyLock::new(|| serde_json::from_value(super::driven::options()).unwrap());

/// SplitMix64: a run is told by its seed.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    fn one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }

    fn pick<'a, T>(&mut self, from: &'a [T]) -> Option<&'a T> {
        (!from.is_empty()).then(|| &from[self.below(from.len())])
    }
}

/// What the server has been asked and hasn't said yet.
enum Pending {
    /// With the answer it had when it was asked; None: the read fails.
    Read(u64, Option<(Value, Option<Page>)>),
    /// A write of the page's, and what it changes; None: the server refuses it.
    Write(u64, Option<Change>),
    /// The card menu's.
    CardWrite(String, Option<Change>),
    /// The choice of a track, and whether the server takes it. They reach it in one line.
    Save(u64, bool),
}

/// What the view shows: its buttons, and each row's cards.
#[derive(Default)]
struct Screen {
    buttons: Vec<&'static str>,
    rows: Vec<(SectionKind, Vec<String>)>,
}

impl Screen {
    fn of(drawing: &TitleJson) -> Self {
        let kinds = ["play", "restart", "trailer", "watchlist", "more"];
        let buttons = kinds.into_iter();
        let rows = drawing.sections.iter().map(|row| {
            let ids = (0..row.stops()).map(|column| row.card_id(column).to_owned());
            (row.kind, ids.collect())
        });
        Self {
            buttons: buttons
                .filter(|kind| drawing.action(kind).is_some())
                .collect(),
            rows: rows.collect(),
        }
    }
}

/// One of the two pages, with its server and its view.
struct Visit {
    page: TitlePage,
    show: Show,
    pending: Vec<Pending>,
    /// Whether the server takes the write the viewer is about to make.
    takes_write: bool,
    /// None while the viewer is away.
    screen: Option<Screen>,
    at: Option<Spot>,
    /// Every event and step, for when the run fails.
    log: Vec<String>,
}

impl Visit {
    fn new(show: Show) -> Self {
        Self {
            page: TitlePage::default(),
            show,
            pending: Vec::new(),
            takes_write: true,
            screen: Some(Screen::default()),
            at: None,
            log: Vec::new(),
        }
    }

    fn tell(&mut self, event: Value) {
        self.step(&event, None);
    }

    fn step(&mut self, event: &Value, answer: Option<&Page>) {
        let event = event.to_string();
        let steps = self.page.step_json(event.as_bytes(), answer).unwrap();
        self.log.push(event);
        let steps: Vec<Value> = serde_json::from_slice(&steps).unwrap();
        for step in steps {
            self.log.push(format!("    {step}"));
            let ask = step["ask"].as_u64().unwrap_or_default();
            match step["step"].as_str().unwrap() {
                "read" => {
                    let answer = self.show.answer(&step);
                    self.pending.push(Pending::Read(ask, answer));
                }
                "write" => {
                    let change = self.takes_write.then(|| change_of(&step));
                    self.pending.push(Pending::Write(ask, change));
                }
                "save" => self.pending.push(Pending::Save(ask, self.takes_write)),
                "draw" if step["what"] == "all" => self.draw(Extent::All),
                "draw" => self.draw(Extent::Top),
                "state" => self.at = None,
                _ => {}
            }
        }
    }

    /// The server says something, or a write of the card menu's ends.
    fn receive(&mut self, at: usize) {
        let failed =
            |ask: u64| json!({ "event": "failed", "ask": ask, "not_found": false, "message": "" });
        let is_save = |pending: &Pending| matches!(pending, Pending::Save(..));
        let first_save = self.pending.iter().position(is_save);
        let at = first_save
            .filter(|_| is_save(&self.pending[at]))
            .unwrap_or(at);
        match self.pending.remove(at) {
            Pending::Read(ask, Some((facts, page))) => {
                let event = json!({ "event": "answer", "ask": ask, "facts": facts });
                self.step(&event, page.as_ref());
            }
            Pending::Write(ask, Some(change)) => {
                self.show.change(&change);
                self.tell(json!({ "event": "answer", "ask": ask }));
            }
            Pending::Save(ask, true) => self.tell(json!({ "event": "answer", "ask": ask })),
            Pending::Read(ask, None) | Pending::Write(ask, None) | Pending::Save(ask, false) => {
                self.tell(failed(ask));
            }
            Pending::CardWrite(id, Some(change)) => {
                self.show.change(&change);
                self.tell(json!({ "event": "card_watched", "id": id }));
            }
            Pending::CardWrite(id, None) => {
                self.tell(json!({ "event": "card_restore", "id": id }));
            }
        }
    }

    fn receive_all(&mut self) {
        while !self.pending.is_empty() {
            self.receive(0);
        }
    }

    /// Focus goes where the drawing says, else it stays on what has it; a new view starts on the first button. Then the
    /// view tells its focus.
    fn draw(&mut self, what: Extent) {
        let Some(before) = &mut self.screen else {
            return;
        };
        let drawing = self.page.drawing(what, &OPTIONS, |drawing| {
            let to = drawing.focus.map(|to| match to {
                Place::Action { action } => Spot::Action(drawing.action_kind(action).to_owned()),
                Place::Card { section, column } => {
                    let row = &drawing.sections[section];
                    card(row.kind, row.card_id(column))
                }
            });
            (Screen::of(&drawing), to)
        });
        let Some((mut screen, to)) = drawing else {
            return;
        };
        if what == Extent::Top {
            screen.rows = std::mem::take(&mut before.rows);
        }
        let first = || Spot::Action(screen.buttons[0].to_owned());
        self.at = Some(to.or(self.at.take()).unwrap_or_else(first));
        self.screen = Some(screen);
        if let Some(Spot::Card(CardSpot { row, item, .. })) = &self.at {
            assert!(self.column_of(*row, item).is_some(), "{item} is lost");
        }
        let told = self.log.len();
        self.tell_focus();
        // The page has said where focus goes, or it's where it was. No row goes away here.
        let news = &self.log[told + 1..];
        assert!(news.is_empty(), "the view's own word brings {news:?}");
    }

    fn tell_focus(&mut self) {
        let event = match self.at.as_ref().unwrap() {
            Spot::Card(CardSpot { row, item, .. }) => {
                let column = self.column_of(*row, item).unwrap_or_default();
                json!({ "event": "focus", "row": row, "item": item, "column": column })
            }
            Spot::Action(kind) => json!({ "event": "focus", "action": kind }),
            Spot::Tab(number) => json!({ "event": "focus", "tab": number }),
            Spot::Synopsis => json!({ "event": "focus", "synopsis": true }),
        };
        self.tell(event);
    }

    fn cards(&self, kind: SectionKind) -> &[String] {
        let rows = self.screen.as_ref().map_or(&[][..], |screen| &screen.rows);
        let row = rows.iter().find(|(row, _)| *row == kind);
        row.map_or(&[], |(_, ids)| ids)
    }

    fn column_of(&self, row: SectionKind, item: &str) -> Option<usize> {
        self.cards(row).iter().position(|id| id == item)
    }

    /// Nothing is on its way that says what has been watched, and Play has its episode.
    fn knows_what_is_watched(&self) -> bool {
        let writes =
            |pending: &Pending| matches!(pending, Pending::Write(..) | Pending::CardWrite(..));
        let page = &self.page;
        let plays = page.series_id().is_none()
            || page.play_episode().is_some() && !page.seasons.is_loading();
        page.title().is_some()
            && plays
            && page.outdated.is_none()
            && page.player_return.is_none()
            && !self.pending.iter().any(writes)
    }

    /// The title whose files Play starts.
    fn plays(&self) -> Option<&str> {
        self.page.playable().map(|title| title.content_id.as_str())
    }

    fn ask(&mut self, question: &str, input: &Value) -> Value {
        let answer = self.page.call(question, input.to_string().as_bytes());
        serde_json::from_slice(&answer.unwrap()).unwrap()
    }
}

fn card(row: SectionKind, item: &str) -> Spot {
    Spot::Card(CardSpot {
        row,
        item: item.to_owned(),
        column: 0,
        slot: 0,
    })
}

fn change_of(write: &Value) -> Change {
    let on = write["on"].as_bool().unwrap();
    let season = write["id"].as_str().unwrap().strip_prefix("season-");
    match (write["flag"].as_str().unwrap(), season) {
        ("watchlist", _) => Change::Watchlist(on),
        ("favorite", _) => Change::Favorite(on),
        (_, Some(season)) => Change::SeasonWatched(season.parse().unwrap(), on),
        _ => Change::Watched(on),
    }
}

/// The viewer and both pages.
struct Run {
    seed: u64,
    random: Random,
    late: Visit,
    prompt: Visit,
    /// Writes are taken, and other viewers change things too.
    changes: bool,
    has_lost_one: bool,
    /// How many rows of a selector the viewer has chosen.
    picks: usize,
}

impl Run {
    fn new(seed: u64) -> Self {
        let mut random = Random(seed);
        let changes = random.one_in(2);
        let show = Show::new(&mut random, changes);
        Self {
            seed,
            late: Visit::new(show.clone()),
            prompt: Visit::new(show),
            random,
            changes,
            has_lost_one: false,
            picks: 0,
        }
    }

    fn tell(&mut self, event: Value) {
        self.late.tell(event.clone());
        self.prompt.tell(event);
        self.prompt.receive_all();
    }

    fn move_to(&mut self, at: Spot) {
        self.tell(json!({ "event": "key" }));
        for visit in [&mut self.late, &mut self.prompt] {
            visit.at = Some(at.clone());
            visit.tell_focus();
        }
        self.prompt.receive_all();
    }

    fn open(&mut self) {
        let (id, kind) = match self.random.below(6) {
            0 => {
                let ids = self.late.show.ids();
                let id = self.random.pick(&ids).cloned();
                (id.unwrap_or_else(|| "1.1".to_owned()), "episode")
            }
            1 => {
                let numbers = self.late.show.numbers();
                let season = self.random.pick(&numbers).unwrap();
                (format!("season-{season}"), "season")
            }
            _ => ("s".to_owned(), "series"),
        };
        self.tell(json!({ "event": "open", "id": id, "kind": kind }));
    }

    /// Gives how many picks there were.
    fn play(mut self) -> usize {
        self.open();
        let mut acts = 3 + self.random.below(10);
        loop {
            let waiting = self.late.pending.len();
            if waiting > 0 && (acts == 0 || !self.random.one_in(3)) {
                self.late.receive(self.random.below(waiting));
            } else if acts > 0 {
                acts -= 1;
                self.act();
            } else {
                break;
            }
        }
        self.compare();
        self.picks
    }

    fn act(&mut self) {
        match self.random.below(24) {
            0..=3 => self.move_to_card(&[SectionKind::Episodes]),
            4 => self.move_to_card(&[
                SectionKind::Related,
                SectionKind::Collections,
                SectionKind::Cast,
                SectionKind::Details,
            ]),
            5 => {
                let buttons = &self.late.screen.as_ref().unwrap().buttons;
                if let Some(&button) = self.random.pick(buttons) {
                    self.move_to(Spot::Action(button.to_owned()));
                }
            }
            6 if self.late.page.title().is_some() => self.move_to(Spot::Synopsis),
            7..=9 => self.pick_season(),
            10 => {
                let side = if self.random.one_in(2) {
                    "left"
                } else {
                    "right"
                };
                self.tell(json!({ "event": "edge", "side": side }));
            }
            11 if self.late.page.episode_in_hero && self.late.knows_what_is_watched() => {
                self.move_to(Spot::Action("more".to_owned()));
                self.tell(json!({ "event": "info" }));
            }
            12 => self.toggle(),
            13 => self.mark_card(),
            14..=16 => {
                self.leave_and_return();
                // The viewer often leaves again before the page has read what the return asks for.
                if self.random.one_in(2) {
                    self.leave_and_return();
                }
            }
            17..=20 => self.pick_a_file_or_track(),
            21 => self.change_what_auto_goes_by(),
            // The badges look different now.
            22 => {
                self.late.draw(Extent::All);
                self.prompt.draw(Extent::All);
            }
            _ => self.unfold(),
        }
    }

    /// Select on a run of missing episodes.
    fn unfold(&mut self) {
        let is_run = |id: &&String| id.starts_with("missing:");
        let mut runs = self.late.cards(SectionKind::Episodes).iter();
        let run = runs.rfind(is_run).cloned();
        let run = run.filter(|id| {
            let on_both = self.prompt.column_of(SectionKind::Episodes, id);
            on_both.is_some()
        });
        if let Some(run) = run {
            self.move_to(card(SectionKind::Episodes, &run));
            self.tell(json!({ "event": "unfold", "item": run }));
        }
    }

    fn move_to_card(&mut self, rows: &[SectionKind]) {
        if let Some((row, item)) = self.any_card(rows) {
            self.move_to(card(row, &item));
        }
    }

    /// A card that is on both screens.
    fn any_card(&mut self, rows: &[SectionKind]) -> Option<(SectionKind, String)> {
        let row = *self.random.pick(rows)?;
        let item = self.random.pick(self.late.cards(row))?;
        self.prompt.column_of(row, item)?;
        Some((row, item.clone()))
    }

    fn pick_season(&mut self) {
        let rows = self.late.page.seasons.rows();
        let Some(number) = self.random.pick(rows).map(|row| row.season.number) else {
            return;
        };
        let [is_shown, is_shown_promptly] = [&self.late, &self.prompt].map(|visit| {
            let seasons = &visit.page.seasons;
            let shown = seasons.shown().map(|at| &seasons.rows()[at]);
            shown.is_some_and(|row| row.season.number == number)
        });
        // What the pick does depends on whether the page is there already, and knows that a season is empty.
        let page = &self.late.page;
        let is_on_its_way = is_shown && page.seasons.is_loading();
        let mut row = page.seasons.rows().iter();
        let row = row.find(|row| row.season.number == number);
        let cards = row.and_then(|row| row.episodes.get());
        let has_cards = cards.is_some_and(|cards| !cards.is_empty());
        let is_news =
            self.late.show.has_none(number) && (has_cards || page.player_return.is_some());
        if is_shown != is_shown_promptly || is_on_its_way || is_news {
            return;
        }
        self.move_to(Spot::Tab(number));
        let event = if self.random.one_in(3) {
            "chosen"
        } else {
            "rested"
        };
        self.tell(json!({ "event": event, "tab": number }));
    }

    /// A row of one of the selectors, once both pages know what Play plays.
    fn pick_a_file_or_track(&mut self) {
        if self.late.plays().is_none() || self.late.plays() != self.prompt.plays() {
            return;
        }
        let kinds = ["audio", "subtitles", "edition", "version"];
        let kind = json!({ "kind": self.random.pick(&kinds) });
        let menu = self.late.ask("menu", &kind);
        assert_eq!(menu, self.prompt.ask("menu", &kind));
        let rows = menu.as_array().map_or(&[][..], Vec::as_slice);
        let Some(row) = self.random.pick(rows) else {
            return;
        };
        let mut event = kind;
        event["event"] = json!("pick");
        for (name, of_row) in [
            ("file", "file_id"),
            ("edition", "edition_id"),
            ("track", "track_index"),
        ] {
            event[name] = row[of_row].clone();
        }
        let is_taken = !self.random.one_in(4);
        (self.late.takes_write, self.prompt.takes_write) = (is_taken, is_taken);
        self.tell(event);
        self.picks += 1;
    }

    /// Another language or subtitle mode in Settings, or another display.
    fn change_what_auto_goes_by(&mut self) {
        let languages = ["en", "ja", "fr"];
        let modes = ["off", "always", "auto"];
        let subtitles = json!({ "preferred_language": self.random.pick(&languages),
            "mode": self.random.pick(&modes), "show_forced": false });
        let auto = json!({ "audio_language": self.random.pick(&languages), "subtitles": subtitles,
            "audio": { "decode_codecs": ["eac3"] } });
        let hd = json!({ "display_max_height": 1080, "video_decode": [] });
        let hd = self.random.one_in(2).then_some(hd);
        self.tell(json!({ "event": "viewer", "match": hd, "auto": auto }));
    }

    fn will_be_taken(&mut self) -> bool {
        self.changes && !self.random.one_in(4)
    }

    fn toggle(&mut self) {
        let is_writing = |pending: &Pending| matches!(pending, Pending::Write(..));
        if self.late.page.title().is_none() || self.late.pending.iter().any(is_writing) {
            return;
        }
        let event = match self.random.below(4) {
            0 if self.late.knows_what_is_watched() => {
                json!({ "event": "toggle", "flag": "watched" })
            }
            1 if self.late.knows_what_is_watched() => json!({ "event": "toggle_season" }),
            2 => json!({ "event": "toggle", "flag": "favorite" }),
            _ => json!({ "event": "toggle", "flag": "watchlist" }),
        };
        let is_taken = self.will_be_taken();
        (self.late.takes_write, self.prompt.takes_write) = (is_taken, is_taken);
        self.tell(event);
    }

    /// The card menu's Mark Watched and Mark Unwatched.
    fn mark_card(&mut self) {
        if !self.late.knows_what_is_watched() {
            return;
        }
        let rows = [
            SectionKind::Episodes,
            SectionKind::Episodes,
            SectionKind::Related,
        ];
        let Some((row, id)) = self.any_card(&rows) else {
            return;
        };
        // An episode that isn't here has no menu.
        let is_here = |id: &String| self.late.show.ids().contains(id);
        if row == SectionKind::Episodes && !is_here(&id) {
            return;
        }
        let on = self.random.one_in(2);
        let is_taken = self.will_be_taken();
        let change = (row == SectionKind::Episodes && is_taken)
            .then(|| Change::EpisodeWatched(id.clone(), on));
        for visit in [&mut self.late, &mut self.prompt] {
            visit.tell(
                json!({ "event": "card_flags", "id": id, "watchlist": false, "favorite": false,
                "played": on, "clear_progress": true }),
            );
            visit
                .pending
                .push(Pending::CardWrite(id.clone(), change.clone()));
        }
        self.prompt.receive_all();
    }

    fn leave_and_return(&mut self) {
        if self.late.page.title().is_none() {
            return;
        }
        let may_change = self.changes && self.late.knows_what_is_watched();
        let change = may_change.then(|| self.any_change()).flatten();
        let played = self.any_playback();
        for visit in [&mut self.late, &mut self.prompt] {
            visit.tell(json!({ "event": "left" }));
            (visit.screen, visit.at) = (None, None);
        }
        for _ in 0..self.random.below(4) {
            if !self.late.pending.is_empty() {
                let at = self.random.below(self.late.pending.len());
                self.late.receive(at);
            }
        }
        for visit in [&mut self.late, &mut self.prompt] {
            if let Some(change) = &change {
                visit.show.change(change);
            }
            visit.screen = Some(Screen::default());
        }
        let has_changed = change.is_some() || self.random.one_in(2);
        self.tell(json!({ "event": "back", "changed": has_changed, "played": played }));
    }

    fn any_change(&mut self) -> Option<Change> {
        let ids = self.late.show.ids();
        let id = self.random.pick(&ids)?.clone();
        Some(match self.random.below(4) {
            0 if !self.has_lost_one => {
                self.has_lost_one = true;
                Change::Gone(id)
            }
            1 => Change::PlaySeason(place_of(&id).0),
            _ => Change::EpisodeWatched(id, true),
        })
    }

    /// The player's record: it stopped in the episode it was started with, went on to one it knew, or finished one without
    /// knowing the next. None when the viewer wasn't in the player.
    fn any_playback(&mut self) -> Option<Value> {
        let page = &self.late.page;
        let started = page.play_episode()?.id().to_owned();
        // A page that has read a season before the library lost an episode of it may still go on to that one.
        if self.has_lost_one || page.player_return.is_some() || self.random.one_in(3) {
            return None;
        }
        let ids = self.late.show.ids();
        let id = match self.random.below(3) {
            0 => self.random.pick(&ids)?,
            _ => &started,
        };
        let (season, number) = place_of(id);
        let finished = self.random.one_in(2).then_some(number);
        Some(
            json!({ "episode_id": id, "season": season, "finished": finished, "started": started }),
        )
    }

    fn compare(&mut self) {
        // A failure that is told later than the next action started is one more matter of time.
        self.tell(json!({ "event": "alert", "text": "" }));
        for visit in [&mut self.late, &mut self.prompt] {
            visit.draw(Extent::All);
        }
        assert_eq!(self.late.at, self.prompt.at);
        let options = super::driven::options();
        for question in ["draw", "ids", "play", "more", "reader", "debug"] {
            self.compare_answers(question, &options);
        }
        for kind in ["audio", "subtitles", "edition", "version"] {
            self.compare_answers("menu", &json!({ "kind": kind }));
        }
        let [late, prompt] = [&mut self.late, &mut self.prompt].map(|visit| {
            let title = visit.page.playable().cloned();
            let launch = title.map(|title| visit.page.launch(&title));
            serde_json::to_value(launch).unwrap()
        });
        assert_eq!(late, prompt);
    }

    fn compare_answers(&mut self, question: &str, input: &Value) {
        let input = input.to_string();
        let answers = [&mut self.late, &mut self.prompt]
            .map(|visit| visit.page.call(question, input.as_bytes()).unwrap());
        if answers[0] != answers[1] {
            let [late, prompt] = answers.map(|answer| serde_json::from_slice(&answer).unwrap());
            panic!("{question}{}", difference(&late, &prompt));
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if std::thread::panicking() {
            println!(
                "run {}, the late page:\n{}",
                self.seed,
                self.late.log.join("\n")
            );
        }
    }
}

/// Where two answers differ first.
fn difference(late: &Value, prompt: &Value) -> String {
    let below =
        |key: String, late: &Value, prompt: &Value| format!(".{key}{}", difference(late, prompt));
    match (late, prompt) {
        (Value::Object(a), Value::Object(b)) if a.len() == b.len() => {
            let mut pairs = a.iter().map(|(key, late)| (key, late, &prompt[key]));
            let pair = pairs.find(|(_, late, prompt)| late != prompt);
            pair.map_or_else(String::new, |(key, late, prompt)| {
                below(key.clone(), late, prompt)
            })
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            let at = (0..a.len()).find(|&at| a[at] != b[at]).unwrap();
            below(at.to_string(), &a[at], &b[at])
        }
        _ => format!(": {late}\n  promptly: {prompt}"),
    }
}

#[test]
fn late_answers_in_any_order_end_on_the_same_page() {
    const RUNS: usize = 4000;
    // Other tests run beside this one.
    let threads = std::thread::available_parallelism()
        .map_or(1, NonZero::get)
        .min(4);
    let picks: usize = std::thread::scope(|scope| {
        let play = |first: usize| {
            let seeds = (first..RUNS).step_by(threads);
            seeds
                .map(|seed| Run::new(seed as u64).play())
                .sum::<usize>()
        };
        let running: Vec<_> = (0..threads)
            .map(|first| scope.spawn(move || play(first)))
            .collect();
        running
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .sum()
    });
    // Only once Play's episode has its own title on both pages.
    assert!(picks > 1000, "only {picks} picks");
}
