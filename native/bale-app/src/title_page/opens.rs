//! What the page's buttons and cards open: the player, or another page.

use std::sync::Arc;

use bale_core::api::ApiError;
use bale_core::catalog::card::Card;
use bale_core::catalog::collections::CollectionTarget;
use bale_core::catalog::title::credits::CastMember;
use bale_core::catalog::title::trailers::{Trailer, TrailerLaunch};
use bale_core::catalog::title::{Flag, Title};
use bale_core::catalog::title_json::SectionKind;
use bale_core::dotnet::is_blank;
use bale_core::title_choice::Launch;
use bale_core::title_page;
use ui::detail_event::Subject;

use super::focus::card_of;
use super::{Answer, Call, TitlePage};
use crate::failure_text::COULDNT_OPEN;
use crate::grid_page::source::Source;
use crate::host::{Play, Request, ToastKind};

const LOAD_FAILED: &str = "Couldn't load playback details. Try again.";
/// shell_trailer_noApp (YoutubeTrailerLauncher.kt).
const NO_TRAILER_APP: &str = "No app is available to open this trailer";

/// A press that starts the player.
#[derive(Clone, Debug)]
pub struct Start {
    pub id: String,
    /// The last episode its file plays, which its own title doesn't say.
    pub episode_number_end: Option<i64>,
    /// In seconds; None: where it resumes.
    pub position: Option<f64>,
    /// `position` is the debug server's: nothing before it is played again.
    pub is_exact: bool,
}

/// What a card opens.
enum Opens {
    Play(Start),
    Unfold(String),
    Trailer(Option<Launchable>),
    Person { id: Option<String>, name: String },
    Page(Request),
}

/// [`TrailerLaunch`], kept.
enum Launchable {
    Extra {
        content_id: String,
        file: Option<String>,
    },
    Link(String),
}

impl TitlePage {
    // ---- The buttons

    pub(super) fn press(&mut self, kind: &str) {
        match kind {
            "play" => self.play_target(None, false),
            "restart" => self.play_target(Some(0.0), false),
            "trailer" => {
                if let Some(trailer) = self.title.hero_trailer().map(launchable) {
                    self.play_trailer(trailer);
                }
            }
            "watchlist" => self.tell(title_page::Event::Toggle {
                flag: Flag::Watchlist,
            }),
            "more" if self.menu.is_none() => self.show_more(None),
            // "Audiobooks coming soon" does nothing.
            _ => {}
        }
    }

    pub(super) fn play_target(&mut self, position: Option<f64>, is_exact: bool) {
        if let Some(target) = self.title.play_target() {
            let start = Start {
                id: target.id.to_owned(),
                episode_number_end: target.episode_number_end,
                position,
                is_exact,
            };
            self.play(start);
        }
    }

    /// The whole text behind the synopsis (PM-Movie-2).
    pub(super) fn open_reader(&mut self) {
        let Some(content) = self.title.reader() else {
            return;
        };
        let request = Request::Reader {
            title: content.title.to_owned(),
            facts: content.facts,
            tagline: content.tagline.map(str::to_owned),
            text: content.synopsis.to_owned(),
        };
        self.ask(request);
    }

    // ---- The cards

    /// An episode and a trailer play; another title opens its own page, a collection its grid, a person theirs; a run of
    /// missing episodes unfolds in its row.
    pub(super) fn open_card(&mut self, subject: &Subject) {
        let Some((row, item)) = card_of(subject) else {
            return;
        };
        match self.opened_by(row, item) {
            Some(Opens::Play(start)) => self.play(start),
            Some(Opens::Unfold(item)) => self.tell(title_page::Event::Unfold { item }),
            Some(Opens::Trailer(trailer)) => self.play_trailer(trailer),
            Some(Opens::Person { id, name }) => self.open_person(id, name),
            Some(Opens::Page(request)) => self.ask(request),
            None => {}
        }
    }

    fn opened_by(&self, row: SectionKind, item: &str) -> Option<Opens> {
        use title_page::CardFacts;
        Some(match self.title.card(row, item)? {
            CardFacts::Episode(episode) => Opens::Play(Start {
                id: episode.content_id.clone(),
                episode_number_end: episode.episode_number_end,
                position: None,
                is_exact: false,
            }),
            CardFacts::MissingRun(run) => Opens::Unfold(run),
            CardFacts::Trailer(trailer) => Opens::Trailer(launchable(trailer)),
            CardFacts::Person(CastMember {
                person_id, name, ..
            }) => Opens::Person {
                id: person_id.clone().filter(|id| !is_blank(Some(id))),
                name: name.clone(),
            },
            CardFacts::Explore {
                title,
                collection,
                library_type,
            } => Opens::Page(open_collection(collection, title, library_type)),
            CardFacts::Title { card, library_type } => match &card.collection {
                Some(collection) => {
                    Opens::Page(open_collection(collection, &card.title, library_type))
                }
                // A list may name the page's own title.
                None if card.content_id == self.shown_id() => return None,
                None => Opens::Page(open_title(card, row)),
            },
        })
    }

    // ---- The player

    /// Starts the player with a title, on the file and the tracks its page shows. The page's own title will do, except after
    /// a return for which it is still being read again: that one is waited for.
    fn play(&mut self, start: Start) {
        if self.is_opening {
            return;
        }
        self.say("");
        self.is_opening = true;
        self.ask(Request::PreparePlayer);
        match self.title.title_to_start(&start.id).cloned() {
            Some(title) => self.start_player(start, title),
            None => {
                let library = self.start.library.clone();
                self.call_when_settled(Call::Start { start, library });
            }
        }
    }

    pub(super) fn on_title_to_start(&mut self, start: Start, answer: Result<Answer, ApiError>) {
        match answer {
            Ok(Answer::Title(title)) => self.start_player(start, title),
            _ => self.on_play_failed(),
        }
    }

    fn start_player(&mut self, start: Start, title: Arc<Title>) {
        // Bale's player never takes a series or a season.
        if title.plays_episodes() {
            self.on_play_failed();
            return;
        }
        let tracks = self.title.launch(&title);
        let from_the_start = tracks.starts_over.then_some(0.0);
        let library = self.start.library.clone();
        self.started = Some(start.id);
        self.open_player(title, |content_id| Play {
            content_id,
            library,
            start: start.position.or(from_the_start),
            tracks,
            is_exact: start.is_exact,
            episode_number_end: start.episode_number_end,
        });
    }

    fn open_player(&mut self, title: Arc<Title>, play: impl FnOnce(String) -> Play) {
        let play = play(title.content_id.clone());
        self.playing = Some(title);
        self.ask(Request::OpenPlayer(play));
    }

    pub(super) fn on_play_failed(&mut self) {
        self.is_opening = false;
        self.started = None;
        self.say(LOAD_FAILED);
    }

    /// On the details line; empty: nothing.
    fn say(&mut self, text: &str) {
        let text = text.to_owned();
        self.tell(title_page::Event::Alert { text });
    }

    // ---- Trailers

    /// A local extra plays in the player from its start; a YouTube trailer goes to the app that opens such links.
    fn play_trailer(&mut self, trailer: Option<Launchable>) {
        if self.is_opening {
            return;
        }
        self.say("");
        match trailer {
            Some(Launchable::Extra { content_id, file }) => {
                self.is_opening = true;
                self.ask(Request::PreparePlayer);
                self.call(Call::Extra { content_id, file });
            }
            Some(Launchable::Link(url)) => {
                self.is_opening = true;
                self.ask(Request::Link { url });
            }
            None => self.toast(LOAD_FAILED),
        }
    }

    pub(super) fn on_extra(
        &mut self,
        id: String,
        file: Option<String>,
        answer: Result<Answer, ApiError>,
    ) {
        match answer {
            Ok(Answer::Title(title)) if !title.plays_episodes() => {
                let tracks: Launch = title.launch(self.viewer.clone(), file);
                self.started = Some(id);
                self.open_player(title, |content_id| Play {
                    content_id,
                    library: None,
                    tracks,
                    // An explicit start: neither its saved position nor the way back to a scene counts.
                    start: Some(0.0),
                    is_exact: false,
                    episode_number_end: None,
                });
            }
            _ => {
                self.is_opening = false;
                self.toast(LOAD_FAILED);
            }
        }
    }

    pub(super) fn on_link(&mut self, is_opened: bool) {
        self.is_opening = false;
        if !is_opened {
            self.toast(NO_TRAILER_APP);
        }
    }

    fn toast(&mut self, text: &str) {
        let (text, kind) = (text.to_owned(), ToastKind::Info);
        self.ask(Request::Toast { text, kind });
    }

    // ---- People

    /// An older credit has the person only by name.
    fn open_person(&mut self, id: Option<String>, name: String) {
        if self.is_opening {
            return;
        }
        match id {
            Some(person_id) => self.ask(Request::Person { person_id }),
            None => {
                self.is_opening = true;
                self.call(Call::Person { name });
            }
        }
    }

    /// ST-7: a press always has an answer.
    pub(super) fn on_person(&mut self, answer: Result<Answer, ApiError>) {
        self.is_opening = false;
        if let Ok(Answer::Person(Some(person_id))) = answer
            && !is_blank(Some(&person_id))
        {
            self.ask(Request::Person { person_id });
        } else {
            self.toast(COULDNT_OPEN);
        }
    }
}

fn launchable(trailer: &Trailer) -> Option<Launchable> {
    Some(match trailer.source.launch()? {
        TrailerLaunch::Extra {
            content_id,
            file_id,
        } => Launchable::Extra {
            content_id: content_id.to_owned(),
            file: file_id.map(str::to_owned),
        },
        TrailerLaunch::Link(url) => Launchable::Link(url),
    })
}

/// In no library: these rows come from all of them.
fn open_title(card: &Card, row: SectionKind) -> Request {
    let (content_id, kind) = (card.content_id.clone(), Some(card.kind.clone()));
    if row == SectionKind::Related {
        return Request::SimilarTitle { content_id, kind };
    }
    Request::Title {
        content_id,
        kind,
        library: None,
    }
}

fn open_collection(
    collection: &CollectionTarget,
    title: &str,
    library_type: Option<&str>,
) -> Request {
    Request::Grid {
        source: Source::Collection {
            id: collection.id.clone(),
            title: title.to_owned(),
            user_collection: collection.user_collection,
            library_id: collection.library_id.clone(),
            media_scope: None,
            library_type: library_type.map(str::to_owned),
        },
    }
}
