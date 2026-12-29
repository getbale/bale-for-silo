//! A page and its server, whose answers come when the test says so, and the page as text.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use super::json::{Page, cards_of};
use crate::catalog::address::Resolver;
use crate::catalog::episode_gaps::{EpisodeGap, episode_gaps};
use crate::catalog::episodes::{Episode, Season, episodes, seasons};
use crate::catalog::rows::{Row, posters};
use crate::catalog::title::Title;
use crate::catalog::title_json::{DrawOptions, TitleJson};
use crate::catalog::{SeasonEpisodes, TitleState, wire};
use crate::title_page::TitlePage;

/// What the server answers, by the name of the read ([`name_of`]). A read without an answer fails.
#[derive(Clone, Default)]
pub struct Server(pub BTreeMap<String, Value>);

impl Server {
    /// The series "s" with seasons 1, 2, ... of so many episodes, "1.1", "1.2", ... The first one is watched.
    pub fn series(counts: &[usize]) -> Self {
        let mut server = Self::default();
        let mut listed = Vec::new();
        for (season, &count) in (1..).zip(counts) {
            listed.push(json!({ "season_number": season, "episode_count": count,
                "content_id": format!("season-{season}") }));
            let rows = (1..=count).map(|number| {
                let id = format!("{season}.{number}");
                server.put(&format!("title {id}"), episode_title(&id, season, number));
                json!({ "content_id": id, "episode_number": number, "title": format!("Episode {id}"),
                    "user_data": { "played": (season, number) == (1, 1) } })
            });
            let rows: Vec<Value> = rows.collect();
            server.put(&format!("episodes {season}"), json!({ "items": rows }));
        }
        server.put(
            "title s",
            json!({ "content_id": "s", "type": "series", "title": "Show",
            "overview": "About the show", "play_content_id": "1.2", "play_season_number": 1,
            "ratings": rated("series"), "cast": [{ "person_id": "p", "name": "Someone" }] }),
        );
        server.put("seasons", json!({ "items": listed }));
        server.put("similar", json!([movie_card("m1"), movie_card("m2")]));
        server.put("collections", Value::Null);
        server.put(
            "art",
            json!({ "title_art": true, "episode_images": "show" }),
        );
        // Fails without this, and otherwise has what the other answers say.
        server.put("state", Value::Null);
        server
    }

    pub fn put(&mut self, read: &str, answer: Value) {
        self.0.insert(read.to_owned(), answer);
    }

    /// Changes a part of an answer.
    pub fn set(&mut self, read: &str, field: &str, value: Value) {
        self.0.get_mut(read).unwrap()[field] = value;
    }

    /// This read fails from now on. Gives the answer it had.
    pub fn refuse(&mut self, read: &str) -> Value {
        let answer = self.0.remove(read);
        answer.unwrap_or_else(|| panic!("{read} fails already"))
    }

    /// The viewer has watched these episodes.
    pub fn watch(&mut self, ids: &[&str]) {
        for id in ids {
            let watched = json!({ "played": true });
            self.set(&format!("title {id}"), "user_state", watched.clone());
            self.episode(id)["user_data"] = watched;
        }
    }

    /// An episode in its season's list.
    pub fn episode(&mut self, id: &str) -> &mut Value {
        let season = id.split_once('.').unwrap().0;
        let rows = self.0.get_mut(&format!("episodes {season}")).unwrap();
        let mut rows = rows["items"].as_array_mut().unwrap().iter_mut();
        rows.find(|row| row["content_id"] == id).unwrap()
    }

    /// The facts and the page of an answer; None when the read fails.
    fn answer(&self, read: &Value) -> Option<(Value, Option<Page>)> {
        let resolver = Resolver::new("https://s");
        let id = || read["id"].as_str().unwrap();
        let page = match read["what"].as_str().unwrap() {
            "title" | "episode" | "tracks" => Page::Title(self.title(id())?),
            "seasons" => Page::Seasons(self.seasons()?),
            "episodes" => {
                let season = read["season"].as_i64().unwrap();
                Page::Episodes(SeasonEpisodes {
                    episodes: self.episodes(season)?,
                    gaps: self.gaps(season),
                })
            }
            "similar" => row_of(self.0.get("similar")?, &resolver),
            "collections" => match self.0.get("collections")? {
                Value::Null => return Some((Value::Null, None)),
                row => {
                    let cards = row_of(&row["cards"], &resolver);
                    return Some((row["facts"].clone(), Some(cards)));
                }
            },
            "art" => return Some((self.0.get("art")?.clone(), None)),
            "state" => Page::State(Box::new(self.state(id(), read)?)),
            what => panic!("there is no read {what}"),
        };
        Some((Value::Null, Some(page)))
    }

    fn bytes(&self, read: &str) -> Option<Vec<u8>> {
        Some(self.0.get(read)?.to_string().into_bytes())
    }

    pub fn title(&self, id: &str) -> Option<Arc<Title>> {
        let answer = self.bytes(&format!("title {id}"))?;
        Some(Arc::new(Title::read(&answer, "https://s").unwrap()))
    }

    fn seasons(&self) -> Option<Vec<Season>> {
        Some(seasons(wire::read(&self.bytes("seasons")?).unwrap()))
    }

    fn episodes(&self, season: i64) -> Option<Vec<Arc<Episode>>> {
        let answer = wire::read(&self.bytes(&format!("episodes {season}"))?).unwrap();
        let rows = episodes(answer, season, &Resolver::new("https://s"));
        Some(rows.into_iter().map(Arc::new).collect())
    }

    /// The season's episodes without a file; none when the test says nothing of them.
    fn gaps(&self, season: i64) -> Vec<Arc<EpisodeGap>> {
        let Some(answer) = self.bytes(&format!("gaps {season}")) else {
            return Vec::new();
        };
        let resolver = Resolver::new("https://s");
        let gaps = episode_gaps(wire::read(&answer).unwrap(), &resolver).into_iter();
        gaps.map(Arc::new).collect()
    }

    /// As `title.state` reads it: one part that fails fails it all.
    fn state(&self, id: &str, read: &Value) -> Option<TitleState> {
        self.0.get("state")?;
        let mut state = TitleState {
            title: self.title(id)?,
            playing: None,
            seasons: Vec::new(),
            episodes: Vec::new(),
        };
        if let Some(playing) = read["playing"].as_str() {
            state.playing = Some(self.title(playing)?);
        }
        if !read["series"].is_null() {
            state.seasons = self.seasons()?;
            for season in read["seasons"].as_array().unwrap() {
                let season = season.as_i64().unwrap();
                state.episodes.push((season, self.episodes(season)?));
            }
        }
        Some(state)
    }
}

fn episode_title(id: &str, season: usize, number: usize) -> Value {
    json!({ "content_id": id, "type": "episode", "title": format!("Episode {id}"), "series_id": "s",
        "series_title": "Show", "season_number": season, "episode_number": number, "ratings": rated(id) })
}

/// One score with this text.
pub fn rated(score: &str) -> Value {
    json!([{ "source": "imdb", "name": "IMDb", "display": score }])
}

pub fn movie_card(id: &str) -> Value {
    json!({ "content_id": id, "type": "movie", "title": format!("Movie {id}") })
}

/// The page of a row of titles.
fn row_of(items: &Value, resolver: &Resolver) -> Page {
    let answer = json!({ "items": items }).to_string();
    let answer: wire::CatalogPage = wire::read(answer.as_bytes()).unwrap();
    let cards = posters(answer.items.unwrap(), resolver);
    let mut rows = vec![Row {
        cards,
        ..Row::default()
    }];
    rows.retain(|row| !row.cards.is_empty());
    cards_of(rows)
}

/// "title s", "episode 1.2" for the own title of what Play plays, "tracks 1.2" for one whose tracks were chosen, "episodes 1"
/// for a season's; else what is read.
fn name_of(read: &Value) -> String {
    let what = read["what"].as_str().unwrap();
    match what {
        "title" | "episode" | "tracks" => format!("{what} {}", read["id"].as_str().unwrap()),
        "episodes" => format!("{what} {}", read["season"]),
        _ => what.to_owned(),
    }
}

pub fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// The viewer's date.
pub const TODAY: &str = "2026-12-25";

pub fn options() -> Value {
    json!({ "poster_width": 130, "raster_scale": 2, "today": TODAY })
}

pub struct Driven {
    pub page: TitlePage,
    pub server: Server,
    /// The reads the page waits for, each with its number.
    pub asked: Vec<(u32, Value)>,
    /// Those it no longer waits for, whose answers may still come.
    pub dropped: Vec<(u32, Value)>,
    /// The write the page waits for.
    pub write: Option<(u32, Value)>,
    /// The choices of a track that the server hasn't answered, the oldest first. The page waits for the last one at most.
    pub saves: Vec<(u32, Value)>,
    /// What the last event drew: "all", "top" or nothing.
    pub drew: String,
    /// The last event's other steps.
    pub steps: Vec<Value>,
    /// What is on screen. A drawing of the top leaves the sections as they are.
    pub screen: Value,
    /// What has focus, as the view tells it; null while it shows no page.
    at: Value,
    /// While the viewer is away there is no view, and nothing is drawn.
    is_away: bool,
    /// What fails gets no answer, rather than a refusal.
    pub is_silent: bool,
}

impl Driven {
    pub fn new(server: Server) -> Self {
        Self {
            page: TitlePage::default(),
            server,
            asked: Vec::new(),
            dropped: Vec::new(),
            write: None,
            saves: Vec::new(),
            drew: String::new(),
            steps: Vec::new(),
            screen: Value::Null,
            at: Value::Null,
            is_away: false,
            is_silent: false,
        }
    }

    /// The page after everything it asked for has been answered.
    pub fn opened(server: Server, id: &str, kind: &str) -> Self {
        let mut page = Self::new(server);
        page.open(id, kind);
        page.answer_all();
        page
    }

    pub fn event(&mut self, event: Value) {
        self.step(&event, None);
    }

    pub fn open(&mut self, id: &str, kind: &str) {
        self.event(json!({ "event": "open", "id": id, "kind": kind }));
    }

    /// The names of the reads the page waits for, in the order it asked for them.
    pub fn asked(&self) -> Vec<String> {
        self.asked.iter().map(|(_, read)| name_of(read)).collect()
    }

    /// The server's answer to this read has come, or it failed.
    pub fn answer(&mut self, read: &str) {
        let is_it = |(_, asked): &(u32, Value)| name_of(asked) == read;
        let at = self.asked.iter().position(is_it);
        self.answer_at(at.unwrap_or_else(|| panic!("{read} isn't asked, but {:?}", self.asked())));
    }

    pub fn answer_at(&mut self, at: usize) {
        let (ask, read) = self.asked.remove(at);
        match self.server.answer(&read) {
            Some((facts, page)) => {
                let event = json!({ "event": "answer", "ask": ask, "facts": facts });
                self.step(&event, page.as_ref());
            }
            None => self.event(json!({ "event": "failed", "ask": ask, "not_found": false,
                "can_pass": self.is_silent, "message": "It failed." })),
        }
    }

    /// The server takes the write, or refuses it.
    pub fn end_write(&mut self, is_taken: bool) {
        let (ask, _) = self.write.take().expect("the page writes something");
        self.end(ask, is_taken);
    }

    /// Likewise the choice of a track in this place.
    pub fn end_save(&mut self, at: usize, is_taken: bool) {
        let (ask, _) = self.saves.remove(at);
        self.end(ask, is_taken);
    }

    fn end(&mut self, ask: u32, is_taken: bool) {
        self.event(if is_taken {
            json!({ "event": "answer", "ask": ask })
        } else {
            json!({ "event": "failed", "ask": ask, "not_found": false, "message": "It failed." })
        });
    }

    pub fn answer_all(&mut self) {
        while !self.asked.is_empty() {
            self.answer_at(0);
        }
    }

    /// The page takes the event, and the view tells its focus after each drawing.
    fn step(&mut self, event: &Value, answer: Option<&Page>) {
        self.take(event, answer);
        if self.steps.iter().any(|step| step["step"] == "state") {
            self.at = Value::Null;
        }
        if !self.drew.is_empty() && !self.is_away {
            let (drew, steps) = (self.drew.clone(), self.steps.clone());
            self.keep_focus();
            (self.drew, self.steps) = (drew, steps);
        }
    }

    /// As `bale_ui` does with a drawing: focus goes where that says, else it stays on what has it, wherever that is now. A
    /// new view starts on the first button. Then it tells the page.
    fn keep_focus(&mut self) {
        let to = &self.screen["focus"];
        if let Some(action) = to["action"].as_u64() {
            self.at = json!({ "action": self.buttons()[action as usize] });
        } else if let Some(section) = to["section"].as_u64() {
            let row = &self.screen["sections"][section as usize];
            let card = &row["cards"][to["column"].as_u64().unwrap() as usize];
            self.at = json!({ "row": row["kind"], "item": text(&card["id"]), "column": to["column"],
                "slot": row["remember_slot"].as_u64().unwrap_or_default() });
        } else if self.at.is_null() {
            self.at = json!({ "action": self.buttons()[0] });
        } else if let Some(row) = self.at["row"].as_str() {
            let ids = self.cards(row);
            let column = ids.iter().position(|id| self.at["item"] == *id);
            assert!(column.is_some() || row == "details", "{} is lost", self.at);
            self.at["column"] = json!(column.unwrap_or_default());
        } else if let Some(kind) = self.at["action"].as_str() {
            assert!(self.buttons().contains(&kind.to_owned()), "{kind} is lost");
        }
        let mut told = self.at.clone();
        told["event"] = json!("focus");
        self.take(&told, None);
    }

    fn take(&mut self, event: &Value, answer: Option<&Page>) {
        let before = self.shown();
        let steps = self.page.step_json(event.to_string().as_bytes(), answer);
        let steps: Vec<Value> = serde_json::from_slice(&steps.unwrap()).unwrap();
        let reads = &self.page.reads;
        let dropped = self.asked.extract_if(.., |(ask, _)| !reads.waits_for(*ask));
        self.dropped.extend(dropped);
        self.drew = String::new();
        self.steps.clear();
        for step in steps {
            assert_eq!(self.drew, "", "a drawing is the last step");
            match step["step"].as_str().unwrap() {
                "read" => {
                    let read = name_of(&step);
                    assert!(!self.asked().contains(&read), "{read} is under way");
                    let ask = step["ask"].as_u64().unwrap() as u32;
                    self.asked.push((ask, step));
                }
                "write" => {
                    let ask = step["ask"].as_u64().unwrap() as u32;
                    assert!(self.write.replace((ask, step)).is_none());
                }
                "save" => {
                    let ask = step["ask"].as_u64().unwrap() as u32;
                    self.saves.push((ask, step));
                }
                "draw" => step["what"].as_str().unwrap().clone_into(&mut self.drew),
                _ => self.steps.push(step),
            }
        }
        self.check_drawn(&before, event);
        if self.page.title().is_none() {
            // The answer to "draw" and "top" is null, and nothing changes on screen.
            self.drew.clear();
        }
        match self.drew.as_str() {
            "all" if !self.is_away => self.draw(),
            "top" if !self.is_away => {
                let mut top = self.ask("top", options());
                top["sections"] = self.screen["sections"].take();
                self.screen = top;
            }
            _ => {}
        }
    }

    /// The page as it would be drawn now, but for its focus: the hero with its buttons, and the sections.
    fn shown(&mut self) -> [Value; 2] {
        // The details line is remembered with each drawing, and this is none.
        let choice = self.page.picks.choice.clone();
        let said = self.page.said();
        self.page.picks.choice = choice;
        let Some(said) = said else {
            return [Value::Null, Value::Null];
        };
        let options: DrawOptions = serde_json::from_value(options()).unwrap();
        let top = self.page.top(&said, options.today).unwrap();
        let drawing = TitleJson::all(top, self.page.sections(), &options);
        let mut drawing = serde_json::to_value(&drawing).unwrap();
        let sections = drawing["sections"].take();
        [drawing, sections]
    }

    /// What has changed is drawn. Only focus may leave a row for the next drawing: a full one would end the slide it
    /// started, and `bale_ui` selects the season's tab itself.
    fn check_drawn(&mut self, before: &[Value; 2], event: &Value) {
        if self.steps.iter().any(|step| step["step"] == "state") {
            // That takes the page's place.
            return;
        }
        let [top, sections] = self.shown();
        let is_drawn = |what: &str| self.drew == "all" || self.drew == what;
        assert!(
            before[0] == top || is_drawn("top"),
            "{event} changes the top"
        );
        let is_focus = event["event"] == "focus";
        assert!(
            before[1] == sections || is_focus || is_drawn("all"),
            "{event} changes a section"
        );
    }

    fn draw(&mut self) {
        self.screen = self.ask("draw", options());
    }

    /// Draws the whole page, as happens when the badges change.
    pub fn draw_again(&mut self) {
        self.draw();
        self.keep_focus();
    }

    /// The answer to a question.
    pub fn ask(&mut self, question: &str, input: Value) -> Value {
        let answer = self.page.call(question, input.to_string().as_bytes());
        serde_json::from_slice(&answer.unwrap()).unwrap()
    }

    /// Focus is on this card, in this visible slot.
    pub fn on_card(&mut self, row: &str, item: &str, slot: usize) {
        let ids = self.cards(row);
        let column = ids.iter().position(|id| id == item);
        let column = column.unwrap_or_else(|| panic!("{item} isn't in {ids:?}"));
        self.focus_on(json!({ "row": row, "item": item, "column": column, "slot": slot }));
    }

    /// The viewer moves focus, or it was there already.
    pub fn focus_on(&mut self, spot: Value) {
        let mut event = spot.clone();
        event["event"] = json!("focus");
        self.at = spot;
        self.event(event);
    }

    pub fn toggle(&mut self, flag: &str) {
        self.event(json!({ "event": "toggle", "flag": flag }));
    }

    pub fn leave_and_return(&mut self, changed: bool, played: Value) {
        self.leave();
        self.come_back(changed, played);
    }

    pub fn leave(&mut self) {
        self.is_away = true;
        self.event(json!({ "event": "left" }));
    }

    /// The viewer is on the page again, on a new view.
    pub fn come_back(&mut self, changed: bool, played: Value) {
        (self.is_away, self.at) = (false, Value::Null);
        self.event(json!({ "event": "back", "changed": changed, "played": played }));
    }

    pub fn on_episode(&mut self, id: &str) {
        self.on_card("episodes", id, 2);
    }

    pub fn on_button(&mut self, kind: &str) {
        assert!(self.buttons().contains(&kind.to_owned()));
        self.focus_on(json!({ "action": kind }));
    }

    pub fn on_tab(&mut self, season: i64) {
        self.focus_on(json!({ "tab": season }));
    }

    /// Focus moves to a season's tab and rests on it.
    pub fn rest_on_tab(&mut self, season: i64) {
        self.on_tab(season);
        self.event(json!({ "event": "rested", "tab": season }));
    }

    pub fn choose(&mut self, season: i64) {
        self.event(json!({ "event": "chosen", "tab": season }));
    }

    pub fn section(&self, kind: &str) -> Option<&Value> {
        let mut sections = self.screen["sections"].as_array()?.iter();
        sections.find(|section| section["kind"] == kind)
    }

    /// The kinds of the sections on screen.
    pub fn sections(&self) -> Vec<String> {
        let sections = self.screen["sections"].as_array().unwrap().iter();
        sections.map(|section| text(&section["kind"])).collect()
    }

    pub fn cards(&self, row: &str) -> Vec<String> {
        let cards = self.section(row).map_or(&Value::Null, |row| &row["cards"]);
        let cards = cards.as_array().into_iter().flatten();
        cards.map(|card| text(&card["id"])).collect()
    }

    pub fn buttons(&self) -> Vec<String> {
        let actions = self.screen["actions"].as_array().unwrap().iter();
        actions.map(|action| text(&action["kind"])).collect()
    }

    /// The label of Play.
    pub fn play(&self) -> String {
        text(&self.screen["actions"][0]["label"])
    }

    /// The failure in the place of the details line.
    pub fn alert(&self) -> String {
        text(&self.screen["hero"]["alert"])
    }

    /// "Directed by A · English 5.1 · Subtitles off · 4K".
    pub fn details(&self) -> String {
        text(&self.screen["hero"]["details"])
    }

    /// The rows of "…", a selector's with its value: "Audio: Auto · English · 5.1".
    pub fn more(&mut self) -> Vec<String> {
        let more = self.ask("more", json!({}));
        let rows = more["rows"].as_array().unwrap().iter();
        let rows = rows.map(|row| {
            let value = row["value"].as_str().map(|value| format!(": {value}"));
            text(&row["label"]) + &value.unwrap_or_default()
        });
        rows.collect()
    }

    pub fn synopsis(&self) -> String {
        text(&self.screen["hero"]["synopsis"])
    }

    /// The hero's scores, one after the other.
    pub fn scores(&self) -> String {
        let scores = self.screen["hero"]["ratings"].as_array().unwrap().iter();
        scores.map(|score| text(&score["text"])).collect()
    }

    /// The episodes as text, "S2: +3 [2.1]@0 2.2 +1": the shown season, the cards with the one the rail rests on in
    /// brackets and the slot it is put in, and the placeholders at the ends. "none" when the section isn't there.
    pub fn rail(&self) -> String {
        let Some(row) = self.section("episodes") else {
            return "none".to_owned();
        };
        if row["loading"] == true {
            return "loading".to_owned();
        }
        let tab = &row["tabs"][row["selected"].as_u64().unwrap() as usize];
        let mut rail = format!("S{}:", tab["number"]);
        let mut add = |part: String| {
            rail.push(' ');
            rail.push_str(&part);
        };
        if let Some(empty) = row["empty"].as_str() {
            assert_eq!(empty, "No episodes available");
            add("empty".to_owned());
        }
        if let Some(before) = row["skeletons_before"].as_u64() {
            add(format!("+{before}"));
        }
        for (at, id) in self.cards("episodes").into_iter().enumerate() {
            if row["remember"] != at {
                add(id);
            } else if let Some(slot) = row["remember_slot"].as_u64() {
                add(format!("[{id}]@{slot}"));
            } else {
                add(format!("[{id}]"));
            }
        }
        if let Some(after) = row["skeletons_after"].as_u64() {
            add(format!("+{after}"));
        }
        rail
    }

    /// The watched episodes in the rail.
    pub fn watched(&self) -> Vec<String> {
        let rail = self.section("episodes").map(|rail| &rail["cards"]);
        let cards = rail.and_then(Value::as_array).into_iter().flatten();
        let watched = cards.filter(|card| card["watched"] == true);
        watched.map(|card| text(&card["id"])).collect()
    }

    /// What has focus: "related m1", "play", "S2" for a tab.
    pub fn focus(&self) -> String {
        if let Some(row) = self.at["row"].as_str() {
            let focus = format!("{row} {}", text(&self.at["item"]));
            return focus.trim_end().to_owned();
        }
        let tab = self.at["tab"].as_i64().map(|tab| format!("S{tab}"));
        tab.unwrap_or_else(|| text(&self.at["action"]))
    }

    /// The last drawing sends focus somewhere.
    pub fn sends_focus(&self) -> bool {
        !self.screen["focus"].is_null()
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}
