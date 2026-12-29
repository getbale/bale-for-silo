//! The page's events, steps and questions as JSON, the form these tests are written in.

use std::sync::Arc;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::super::events::{Answer, Event, Extent, Read, Side};
use super::super::{CardFacts, CardSpot, Played, Spot, TitlePage};
use crate::artwork_settings::{ArtworkSettings, EpisodeImages};
use crate::catalog::collections::CollectionTarget;
use crate::catalog::episodes::Season;
use crate::catalog::landing::Landing;
use crate::catalog::rows::Row;
use crate::catalog::title::{Flag, Title};
use crate::catalog::title_json::{DrawOptions, SectionKind};
use crate::catalog::{SeasonEpisodes, TitleState, answer, argument};
use crate::formatting::options::SelectorKind;
use crate::title_choice::{Pick, Viewer};

/// What a read brought.
pub enum Page {
    Title(Arc<Title>),
    Seasons(Vec<Season>),
    Episodes(SeasonEpisodes),
    Cards(Landing),
    State(Box<TitleState>),
}

/// The cards of a row of other titles.
pub fn cards_of(rows: Vec<Row>) -> Page {
    Page::Cards(Landing::of_rows(rows))
}

/// An [`Event`]. A tab is its season's number.
#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum EventJson {
    Open {
        id: String,
        kind: Option<String>,
        season: Option<i64>,
        episode: Option<String>,
    },
    Answer {
        ask: u32,
        /// What the answer brings besides its page.
        #[serde(default)]
        facts: Value,
    },
    Failed {
        ask: u32,
        not_found: bool,
        #[serde(default)]
        can_pass: bool,
        message: String,
    },
    Focus(FocusMoved),
    Key,
    Rested {
        tab: i64,
    },
    Chosen {
        tab: i64,
    },
    Edge {
        side: SideName,
    },
    Unfold {
        item: String,
    },
    Info,
    Toggle {
        flag: Flag,
    },
    ToggleSeason,
    Viewer(Box<Viewer>),
    /// With a page when that was just read for a file of it.
    Pick(Pick),
    Saved {
        audio: bool,
        subtitle: bool,
    },
    CardFlags {
        id: String,
        watchlist: bool,
        favorite: bool,
        played: bool,
        clear_progress: bool,
    },
    CardRestore {
        id: String,
    },
    CardWatched {
        id: String,
    },
    Alert {
        text: String,
    },
    ServerBack,
    Left,
    Back {
        changed: bool,
        played: Option<Played>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum SideName {
    Left,
    Right,
}

/// On a card, a button, a tab or the synopsis; on none of them while the page shows its error.
#[derive(Deserialize)]
struct FocusMoved {
    row: Option<SectionKind>,
    #[serde(default)]
    item: String,
    #[serde(default)]
    column: usize,
    #[serde(default)]
    slot: usize,
    action: Option<String>,
    tab: Option<i64>,
    #[serde(default)]
    synopsis: bool,
}

impl From<FocusMoved> for Option<Spot> {
    fn from(moved: FocusMoved) -> Self {
        let FocusMoved {
            row,
            item,
            column,
            slot,
            action,
            tab,
            synopsis,
        } = moved;
        let card = row.map(|row| {
            Spot::Card(CardSpot {
                row,
                item,
                column,
                slot,
            })
        });
        card.or(action.map(Spot::Action))
            .or(tab.map(Spot::Tab))
            .or(synopsis.then_some(Spot::Synopsis))
    }
}

/// The answer of the read `art`.
#[derive(Deserialize)]
struct ArtFacts {
    title_art: bool,
    episode_images: EpisodeImages,
}

#[derive(Deserialize)]
struct CardName {
    row: SectionKind,
    item: String,
}

#[derive(Deserialize)]
struct PictureKeys {
    keys: Vec<String>,
}

#[derive(Deserialize)]
struct Selector {
    kind: SelectorKind,
}

/// `{}` comes with a question that needs nothing.
#[derive(Deserialize)]
struct Empty {}

impl TitlePage {
    /// [`step`](Self::step), the event and the steps as JSON. `page`: what a read brought.
    pub fn step_json(&mut self, event: &[u8], page: Option<&Page>) -> Result<Vec<u8>, String> {
        let event = self.event(argument("title page event", event)?, page)?;
        serde_json::to_vec(&self.step(event))
            .map_err(|_| "a title page's steps are no JSON".to_owned())
    }

    fn event(&self, event: EventJson, page: Option<&Page>) -> Result<Event, String> {
        Ok(match event {
            EventJson::Open {
                id,
                kind,
                season,
                episode,
            } => Event::Open {
                id,
                kind,
                season,
                episode,
            },
            EventJson::Answer { ask, facts } => Event::Answer {
                ask,
                answer: match self.reads.read_of(ask) {
                    Some(read) => answer_of(read, facts, page)?,
                    None => Answer::Done,
                },
            },
            EventJson::Failed {
                ask,
                not_found,
                can_pass,
                message,
            } => Event::Failed {
                ask,
                not_found,
                can_pass,
                message,
            },
            EventJson::Focus(moved) => Event::Focus(moved.into()),
            EventJson::Key => Event::Key,
            EventJson::Rested { tab } => Event::Rested { tab },
            EventJson::Chosen { tab } => Event::Chosen { tab },
            EventJson::Edge { side } => Event::Edge {
                side: match side {
                    SideName::Left => Side::Left,
                    SideName::Right => Side::Right,
                },
            },
            EventJson::Unfold { item } => Event::Unfold { item },
            EventJson::Info => Event::Info,
            EventJson::Toggle { flag } => Event::Toggle { flag },
            EventJson::ToggleSeason => Event::ToggleSeason,
            EventJson::Viewer(viewer) => Event::Viewer(viewer),
            EventJson::Pick(Pick::Version { file: Some(file) })
                if let Some(Page::Title(title)) = page =>
            {
                let title = title.clone();
                Event::PickFile { title, file }
            }
            EventJson::Pick(pick) => Event::Pick(pick),
            EventJson::Saved { audio, subtitle } => Event::Saved { audio, subtitle },
            EventJson::CardFlags {
                id,
                watchlist,
                favorite,
                played,
                clear_progress,
            } => Event::CardFlags {
                id,
                watchlist,
                favorite,
                played,
                clear_progress,
            },
            EventJson::CardRestore { id } => Event::CardRestore { id },
            EventJson::CardWatched { id } => Event::CardWatched { id },
            EventJson::Alert { text } => Event::Alert { text },
            EventJson::ServerBack => Event::ServerBack,
            EventJson::Left => Event::Left,
            EventJson::Back { changed, played } => Event::Back { changed, played },
        })
    }

    /// Answers the question `name` with JSON; null when the page has no title yet. A drawing uses up what is for one drawing
    /// only.
    pub fn call(&mut self, name: &str, input: &[u8]) -> Result<Vec<u8>, String> {
        match name {
            "draw" => self.draw(Extent::All, &argument(name, input)?),
            "top" => self.draw(Extent::Top, &argument(name, input)?),
            "ids" => answer(name, input, |_: Empty| self.ids()),
            "play" => answer(name, input, |_: Empty| self.play_target()),
            "card" => self.card_json(&argument(name, input)?),
            "pictures" => answer(name, input, |asked: PictureKeys| {
                let addresses = self.pictures(&asked.keys).into_iter();
                let urls = addresses.map(|address| Some(address?.url()));
                urls.collect::<Vec<_>>()
            }),
            "more" => answer(name, input, |_: Empty| self.more()),
            "menu" => answer(name, input, |of: Selector| self.menu(of.kind)),
            "av1_file" => answer(name, input, |_: Empty| self.av1_file()),
            "reader" => answer(name, input, |_: Empty| self.reader()),
            "trailer" => answer(name, input, |_: Empty| self.hero_trailer()),
            "debug" => answer(name, input, |_: Empty| self.progress()),
            _ => Err(format!("unknown question {name}")),
        }
    }

    /// The whole page, or the hero and the buttons alone; null before its title is here.
    fn draw(&mut self, what: Extent, options: &DrawOptions) -> Result<Vec<u8>, String> {
        let json = self.drawing(what, options, |drawing| serde_json::to_vec(&drawing));
        json.unwrap_or_else(|| Ok(b"null".to_vec()))
            .map_err(|_| "a title page's drawing is no JSON".to_owned())
    }

    fn card_json(&self, CardName { row, item }: &CardName) -> Result<Vec<u8>, String> {
        let json = match self.card(*row, item) {
            None => serde_json::to_vec(&()),
            Some(CardFacts::Episode(episode)) => serde_json::to_vec(&Named::Episode(episode)),
            Some(CardFacts::MissingRun(id)) => serde_json::to_vec(&Named::MissingRun(id)),
            Some(CardFacts::Person(person)) => serde_json::to_vec(&Named::Person(person)),
            Some(CardFacts::Trailer(trailer)) => serde_json::to_vec(&Named::Trailer(trailer)),
            Some(CardFacts::Title { card, library_type }) => {
                serde_json::to_vec(&json!({ "card": card.facts(), "library_type": library_type }))
            }
            Some(CardFacts::Explore {
                title,
                collection,
                library_type,
            }) => {
                let card = explore_card(title, collection);
                serde_json::to_vec(&json!({ "card": card, "library_type": library_type }))
            }
        };
        json.map_err(|_| "a title page's card is no JSON".to_owned())
    }
}

/// A card's facts under the name of what it is.
#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum Named<T> {
    Episode(T),
    MissingRun(T),
    Person(T),
    Trailer(T),
}

fn explore_card(title: &str, collection: &CollectionTarget) -> Value {
    let card = crate::catalog::card::Card {
        kind: "collection".to_owned(),
        title: title.to_owned(),
        collection: Some(collection.clone()),
        ..Default::default()
    };
    card.facts()
}

fn answer_of(read: &Read, facts: Value, page: Option<&Page>) -> Result<Answer, String> {
    Ok(match (read, page) {
        (
            Read::Title { .. } | Read::Episode { .. } | Read::Tracks { .. },
            Some(Page::Title(title)),
        ) => Answer::Title(title.clone()),
        (Read::Seasons { .. }, Some(Page::Seasons(seasons))) => Answer::Seasons(seasons.clone()),
        (Read::Episodes { .. }, Some(Page::Episodes(episodes))) => {
            Answer::Episodes(episodes.clone())
        }
        (Read::Similar { .. }, Some(Page::Cards(cards))) => Answer::Similar(cards.clone()),
        (Read::Collections { .. }, Some(Page::Cards(cards))) => {
            Answer::Collections(Some((read_facts(facts)?, cards.clone())))
        }
        (Read::Collections { .. }, None) => Answer::Collections(None),
        (Read::State { .. }, Some(Page::State(state))) => Answer::State(state.clone()),
        (Read::Art, None) => {
            let ArtFacts {
                title_art,
                episode_images,
            } = read_facts(facts)?;
            Answer::Art(ArtworkSettings {
                title_art: Some(title_art),
                episode_images,
            })
        }
        _ => return Err("an answer is of another kind than its read".to_owned()),
    })
}

fn read_facts<T: DeserializeOwned>(facts: Value) -> Result<T, String> {
    // serde_json's message quotes what it got.
    serde_json::from_value(facts)
        .map_err(|_| "an answer's facts are of another shape than its read's".to_owned())
}
