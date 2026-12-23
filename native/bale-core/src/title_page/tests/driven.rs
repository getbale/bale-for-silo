//! A page and its server, whose answers come when the test says so, and the page as text.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::catalog::address::Resolver;
use crate::catalog::episodes::{episodes, seasons};
use crate::catalog::rows::{Row, posters};
use crate::catalog::title::Title;
use crate::catalog::title_json::TitleJson;
use crate::catalog::{Page, wire};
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
        server
    }

    pub fn put(&mut self, read: &str, answer: Value) {
        self.0.insert(read.to_owned(), answer);
    }

    /// Changes a part of an answer.
    pub fn set(&mut self, read: &str, field: &str, value: Value) {
        self.0.get_mut(read).unwrap()[field] = value;
    }

    pub fn refuse(&mut self, read: &str) {
        assert!(self.0.remove(read).is_some(), "{read} fails already");
    }

    /// The facts and the page of an answer; None when the read fails.
    fn answer(&self, read: &Value) -> Option<(Value, Option<Page>)> {
        let resolver = Resolver::new("https://s");
        let answer = self.0.get(&name_of(read).replace("episode ", "title "))?;
        let bytes = answer.to_string().into_bytes();
        let page = match read["what"].as_str().unwrap() {
            "title" | "episode" => {
                let title = Title::read(&bytes, "https://s").unwrap();
                Page::Title(Arc::new(title))
            }
            "seasons" => Page::Seasons(seasons(wire::read(&bytes).unwrap())),
            "episodes" => {
                let season = read["season"].as_i64().unwrap();
                let rows = episodes(wire::read(&bytes).unwrap(), season, &resolver);
                Page::Episodes(rows.into_iter().map(Arc::new).collect())
            }
            "similar" => row_of(answer, &resolver),
            "collections" if answer.is_null() => return Some((Value::Null, None)),
            "collections" => {
                let cards = row_of(&answer["cards"], &resolver);
                return Some((answer["facts"].clone(), Some(cards)));
            }
            _ => return Some((answer.clone(), None)),
        };
        Some((Value::Null, Some(page)))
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
    Page::of_rows(rows)
}

/// "title s", "episode 1.2" for the own title of what Play plays, "episodes 1" for a season's; else what is read.
fn name_of(read: &Value) -> String {
    let what = read["what"].as_str().unwrap();
    match what {
        "title" | "episode" => format!("{what} {}", read["id"].as_str().unwrap()),
        "episodes" => format!("{what} {}", read["season"]),
        _ => what.to_owned(),
    }
}

pub fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

pub fn options() -> Value {
    json!({ "poster_width": 130, "raster_scale": 2, "playback": "English 5.1", "same_clock": true })
}

pub struct Driven {
    pub page: TitlePage,
    pub server: Server,
    /// The reads the page waits for, each with its number.
    pub asked: Vec<(u32, Value)>,
    /// What the last event drew: "all", "top" or nothing.
    pub drew: String,
    /// The last event's other steps.
    pub steps: Vec<Value>,
    /// What is on screen. A drawing of the top leaves the sections as they are.
    pub screen: Value,
}

impl Driven {
    pub fn new(server: Server) -> Self {
        Self {
            page: TitlePage::default(),
            server,
            asked: Vec::new(),
            drew: String::new(),
            steps: Vec::new(),
            screen: Value::Null,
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
                "message": "It failed." })),
        }
    }

    pub fn answer_all(&mut self) {
        while !self.asked.is_empty() {
            self.answer_at(0);
        }
    }

    fn step(&mut self, event: &Value, answer: Option<&Page>) {
        let before = self.shown();
        let steps = self.page.step(event.to_string().as_bytes(), answer);
        let steps: Vec<Value> = serde_json::from_slice(&steps.unwrap()).unwrap();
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
                "draw" => step["what"].as_str().unwrap().clone_into(&mut self.drew),
                _ => self.steps.push(step),
            }
        }
        self.check_drawn(&before, event);
        match self.drew.as_str() {
            "all" => self.screen = self.ask("draw", options()),
            "top" => {
                let mut top = self.ask("top", options());
                top["sections"] = self.screen["sections"].take();
                self.screen = top;
            }
            _ => {}
        }
    }

    /// The page as it would be drawn now, but for its focus: the hero with its buttons, and the sections.
    fn shown(&self) -> [Value; 2] {
        let Some(top) = self.page.top() else {
            return [Value::Null, Value::Null];
        };
        let options = serde_json::from_value(options()).unwrap();
        let drawing = TitleJson::all(top, self.page.sections(), &options);
        let mut drawing = serde_json::to_value(&drawing).unwrap();
        let sections = drawing["sections"].take();
        drawing["line"] = serde_json::to_value(self.page.line()).unwrap();
        [drawing, sections]
    }

    /// What has changed is drawn. Only focus may leave a row for the next drawing: a full one would end the slide it
    /// started, and `bale_ui` selects the season's tab itself.
    fn check_drawn(&self, before: &[Value; 2], event: &Value) {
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
        self.event(
            json!({ "event": "focus", "row": row, "item": item, "column": column, "slot": slot }),
        );
    }

    pub fn on_episode(&mut self, id: &str) {
        self.on_card("episodes", id, 2);
    }

    pub fn on_button(&mut self, kind: &str) {
        assert!(self.buttons().contains(&kind.to_owned()));
        self.event(json!({ "event": "focus", "action": kind }));
    }

    pub fn on_tab(&mut self, season: i64) {
        self.event(json!({ "event": "focus", "tab": season }));
    }

    /// Focus moves to a season's tab and rests on it.
    pub fn rest_on_tab(&mut self, season: i64) {
        self.on_tab(season);
        self.event(json!({ "event": "rested", "tab": season }));
    }

    pub fn choose(&mut self, season: i64) {
        self.event(json!({ "event": "chosen", "tab": season }));
    }

    fn section(&self, kind: &str) -> Option<&Value> {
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

    /// Where the last drawing puts focus: "related m1", "play"; empty when it stays where it is.
    pub fn focus(&self) -> String {
        let focus = &self.screen["focus"];
        if focus.is_null() {
            return String::new();
        }
        let at = |name: &str| focus[name].as_u64().map(|at| at as usize);
        if let Some(action) = at("action") {
            return self.buttons().swap_remove(action);
        }
        let section = &self.screen["sections"][at("section").unwrap()];
        let card = &section["cards"][at("column").unwrap()];
        format!("{} {}", text(&section["kind"]), text(&card["id"]))
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}
