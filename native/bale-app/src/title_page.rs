//! A title's page (ui-pages.md B.1; behavior-spec.md PM-Series, PM-Movie, RT and FR). What it reads, shows and remembers is
//! bale-core's ([`title_page::TitlePage`]); this makes a page of it: visits, focus, menus, and what its buttons and cards
//! open.

mod answers;
mod calls;
mod drawing;
mod focus;
mod more;
mod opens;
mod show;

use std::sync::Arc;
use std::time::Duration;

use bale_core::artwork_settings::{ArtworkSettings, EpisodeImages};
use bale_core::catalog::card::Card;
use bale_core::catalog::title::Title;
use bale_core::catalog::wire::Date;
use bale_core::title_choice::{AudioCapabilities, Viewer};
use bale_core::title_page::{self, CardFacts, Played, Read, Side};
use serde::Deserialize;
use ui::detail_content;
use ui::detail_event::{About, Subject};

use crate::detail_cards::Draw;
use crate::host::{Attach, Look, PlayedSeries, Request, Told};
use crate::page::{self, MenuEpisode, Page, Tickets};

pub use self::calls::{Answer, Call};
use self::more::OpenMenu;

pub type Event = page::Event<detail_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

/// What a page starts with, from the host's JSON.
#[derive(Clone, Debug, Deserialize)]
pub struct Start {
    /// What the page is opened with: an episode's and a season's page shows their series.
    pub id: String,
    /// Its type, when what opened the page knows it.
    pub kind: Option<String>,
    /// The season a series opens on; None: the one of its play target.
    pub season: Option<i64>,
    /// The episode of that season.
    pub episode: Option<String>,
    /// The library it is opened from; None: a list of no one library.
    pub library: Option<String>,
}

pub struct TitlePage {
    start: Start,
    title: title_page::TitlePage,
    was_opened: bool,

    // ---- What decides how it looks
    look: Look,
    scale: f32,
    /// The day it was when the page came on screen, and when the next one begins.
    today: Option<Date>,
    tomorrow: Option<i64>,
    now: i64,
    artwork: ArtworkSettings,

    // ---- What decides the tracks nobody picked
    viewer: Viewer,
    audio: AudioCapabilities,

    // ---- Returns
    /// How often the viewer has changed something so far, and when the page was last on screen.
    changes: u64,
    changes_seen: u64,
    /// The title the page started the player with.
    started: Option<String>,
    /// The last wait for the writes on their way. What a return reads starts after it.
    settling: Option<u64>,
    /// The calls that wait for the end of that.
    held: Vec<(u64, Call)>,

    // ---- Focus
    focused: Option<Subject>,
    /// The card with focus is read ahead when this comes.
    rest: Option<u64>,
    /// The season of the tab with focus is shown when this comes.
    dwell: Option<(u64, i64)>,

    // ---- What opens
    /// Something is on its way to open: until then another press does nothing.
    is_opening: bool,
    /// The titles that the host was last asked to play and to warm the decoder for, and that one's file.
    playing: Option<Arc<Title>>,
    warmed: Option<(Arc<Title>, Option<String>)>,
    menu: Option<OpenMenu>,
    /// The place of "…" in the row of buttons.
    more_button: Option<usize>,
    /// What the host was told the page shows.
    told_id: Option<String>,

    is_open: bool,
    tickets: Tickets,
    steps: Vec<Step>,
    #[cfg(any(test, feature = "debug-probes"))]
    debug: show::Debug,
}

impl TitlePage {
    pub fn new(start: Start) -> Self {
        Self {
            start,
            title: title_page::TitlePage::default(),
            was_opened: false,
            look: Look::default(),
            scale: 1.0,
            today: None,
            tomorrow: None,
            now: 0,
            artwork: UNKNOWN_ARTWORK,
            viewer: Viewer::default(),
            audio: AudioCapabilities::default(),
            changes: 0,
            changes_seen: 0,
            started: None,
            settling: None,
            held: Vec::new(),
            focused: None,
            rest: None,
            dwell: None,
            is_opening: false,
            playing: None,
            warmed: None,
            menu: None,
            more_button: None,
            told_id: None,
            is_open: false,
            tickets: Tickets::default(),
            steps: Vec::new(),
            #[cfg(any(test, feature = "debug-probes"))]
            debug: show::Debug::default(),
        }
    }

    // ---- On and off the screen

    fn open(&mut self, attach: Attach, scale: f32) {
        self.ask(Request::Page {
            title: "Detail".to_owned(),
        });
        if !attach.current {
            return;
        }
        self.look = attach.look;
        self.scale = scale;
        (self.today, self.tomorrow) = (Some(attach.today), attach.tomorrow);
        self.artwork = attach.artwork.unwrap_or(UNKNOWN_ARTWORK);
        let mut played = None;
        let mut audio_language = None;
        if let Some(playback) = attach.playback {
            self.audio = playback.audio;
            audio_language = playback.audio_language;
            // Auto goes by the connected display too: the page has to know it before it says anything of files.
            self.viewer.display_match = playback.display;
            self.tell_viewer();
            // The server has these now, or something newer picked in the player: the page's own picks of them are over.
            if let Some(saved) = playback.saved_tracks
                && self.was_opened
                && saved.owner_id == self.owner_id()
            {
                self.tell(title_page::Event::Saved {
                    audio: saved.audio,
                    subtitle: saved.subtitle,
                });
            }
            played = playback.played;
        }
        // Until here nothing is drawn: what follows draws all of it.
        self.is_open = true;
        if self.was_opened {
            self.come_back(played);
        } else {
            self.was_opened = true;
            self.read_from_the_start();
        }
        self.call(Call::Auto { audio_language });
    }

    /// Also what Retry does.
    fn read_from_the_start(&mut self) {
        let start = self.start.clone();
        self.tell(title_page::Event::Open {
            id: start.id,
            kind: start.kind,
            season: start.season,
            episode: start.episode,
        });
    }

    /// The page is drawn as it was left. When something may have changed the title since, it is read again once the writes
    /// on their way are over.
    fn come_back(&mut self, played: Option<PlayedSeries>) {
        let started = self.started.take();
        let has_changed = started.is_some() || self.changes != self.changes_seen;
        if has_changed {
            let ticket = self.tickets.issue();
            self.settling = Some(ticket);
            self.call(Call::Settle { ticket });
        }
        let series = self.shown_id();
        let played = played.filter(|played| played.series_id == series);
        self.tell(title_page::Event::Back {
            changed: has_changed,
            played: played.map(|played| Played {
                episode_id: played.episode_id,
                season: played.season,
                finished: played.finished,
                started,
            }),
        });
    }

    /// The title's page stays as it is. What it asked for still counts, but nothing it still waits for opens anything now.
    fn close(&mut self) {
        if !std::mem::take(&mut self.is_open) {
            return;
        }
        self.changes_seen = self.changes;
        self.held
            .retain(|(_, call)| page::Call::outlives_the_visit(call));
        self.focused = None;
        (self.rest, self.dwell) = (None, None);
        self.is_opening = false;
        self.menu = None;
        // A request that was still on its way to the host has got lost.
        (self.told_id, self.warmed) = (None, None);
        self.tell(title_page::Event::Left);
    }

    /// The title's id once it is known, before that the one the page was opened with.
    fn shown_id(&self) -> &str {
        self.title.ids().map_or(&*self.start.id, |ids| ids.title)
    }

    fn owner_id(&self) -> String {
        let ids = self.title.ids();
        ids.map_or_else(|| self.start.id.clone(), |ids| ids.owner)
    }

    // ---- The title's own steps

    fn tell(&mut self, event: title_page::Event) {
        for step in self.title.step(event) {
            use title_page::Step;
            match step {
                Step::Read { ask, read } => {
                    // The choice of a track is in its own answer already.
                    let waits = !matches!(read, Read::Tracks { .. });
                    let library = self.start.library.clone();
                    let call = Call::Read { ask, read, library };
                    if waits {
                        self.call_when_settled(call);
                    } else {
                        self.call(call);
                    }
                }
                Step::Write { ask, write } => self.call(Call::Write { ask, write }),
                Step::Save { ask, write } => self.call(Call::Save { ask, write }),
                Step::State { loading, error } => self.show_state(loading, error),
                Step::Draw { what } => self.show(what),
            }
        }
    }

    fn tell_viewer(&mut self) {
        let viewer = Box::new(self.viewer.clone());
        self.tell(title_page::Event::Viewer(viewer));
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: detail_content::Event) {
        use detail_content::Event;
        match event {
            Event::Focus(subject) => self.on_focus(subject),
            Event::Action { kind, .. } => self.press(kind),
            Event::Card(subject) => self.open_card(&subject),
            Event::Synopsis => self.open_reader(),
            Event::WantPictures(keys) => {
                let addresses = self.title.pictures(&keys).into_iter();
                let addresses: Vec<_> = addresses.map(Option::<&_>::cloned).collect();
                let pictures = keys.into_iter().zip(addresses).collect();
                self.steps.push(Step::Pictures(pictures));
            }
            // Retry.
            Event::Button => self.read_from_the_start(),
            Event::Tab(subject) => {
                self.dwell = None;
                if let About::Tab(tab) = subject.about {
                    self.tell(title_page::Event::Chosen { tab });
                }
            }
            Event::Edge(direction) => self.tell(title_page::Event::Edge {
                side: if direction < 0 {
                    Side::Left
                } else {
                    Side::Right
                },
            }),
        }
    }

    // ---- What the host tells

    fn on_told(&mut self, told: Told) {
        match told {
            // A write of the card menu goes on when the viewer leaves, and the page takes how it ends.
            Told::Flags(flags) => self.tell(title_page::Event::CardFlags {
                id: flags.content_id,
                watchlist: flags.in_watchlist,
                favorite: flags.favorite,
                played: flags.played,
                clear_progress: flags.clear_progress,
            }),
            Told::Restore(restore) => self.tell(title_page::Event::CardRestore {
                id: restore.content_id,
            }),
            Told::CardWatched { content_id } => {
                self.tell(title_page::Event::CardWatched { id: content_id });
            }
            // The next drawing has the new badges.
            Told::Look(look) => self.look = *look,
            _ if !self.is_open => {}
            Told::Display { display } => {
                self.viewer.display_match = display;
                self.tell_viewer();
            }
            Told::MenuChosen { row } => self.choose_row(row),
            Told::MenuBack => self.leave_menu(),
            Told::MenuFailed => self.close_menu(),
            Told::Link { opened } => self.on_link(opened),
            Told::PlayFailed => self.on_play_failed(),
            #[cfg(any(test, feature = "debug-probes"))]
            Told::PickFile { file } => {
                let target = self.title.play_target();
                if let Some(content_id) = target.map(|target| target.id.to_owned()) {
                    let library = self.start.library.clone();
                    self.call(Call::PickFile {
                        content_id,
                        library,
                        file,
                    });
                }
            }
            #[cfg(any(test, feature = "debug-probes"))]
            Told::Play { start } => self.play_target(start, start.is_some()),
            // Left leads nowhere from a selector here, and the rest is for other pages.
            _ => {}
        }
    }

    // ---- Small helpers

    fn call(&mut self, call: Call) {
        self.steps.push(Step::Call(call));
    }

    /// Not before the writes that a return waits for are over.
    fn call_when_settled(&mut self, call: Call) {
        match self.settling {
            Some(ticket) => self.held.push((ticket, call)),
            None => self.call(call),
        }
    }

    /// Nothing hears it while the page is off the screen.
    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }

    fn wait(&mut self, timer: u8, ticket: u64, after: Duration) {
        self.steps.push(Step::Wait {
            timer,
            ticket,
            after,
        });
    }
}

const UNKNOWN_ARTWORK: ArtworkSettings = ArtworkSettings {
    title_art: None,
    episode_images: EpisodeImages::Unknown,
};

impl Page for TitlePage {
    type Drawn = detail_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn clock(&mut self, now: i64) {
        self.now = now;
    }

    fn title_changes(&mut self, changes: u64) {
        self.changes = changes;
    }

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, scale } => self.open(*attach, scale),
            Event::Close => self.close(),
            Event::Answered { call, answer } => self.on_answer(call, answer),
            Event::Told(told) => self.on_told(told),
            _ if !self.is_open => {}
            Event::Drawn { event, .. } => self.on_drawn(event),
            Event::TimeUp { timer, ticket } => self.on_time_up(timer, ticket),
            Event::HostFocus(_) | Event::Field(_) | Event::Outdated => {}
        }
        #[cfg(any(test, feature = "debug-probes"))]
        self.note_progress();
        std::mem::take(&mut self.steps)
    }

    /// FR-10: the viewer moves, so the focus that a return still waits to put back is dropped.
    fn direction_pressed(&mut self) -> Vec<Step> {
        if self.is_open {
            self.tell(title_page::Event::Key);
        }
        std::mem::take(&mut self.steps)
    }

    fn menu_card(&self) -> Option<&Card> {
        match self.focused_card()? {
            CardFacts::Title { card, .. } => Some(card),
            _ => None,
        }
    }

    fn menu_episode(&self) -> Option<MenuEpisode<'_>> {
        match self.focused_card()? {
            CardFacts::Episode(episode) => Some(MenuEpisode {
                episode: &episode.content_id,
                played: episode.played,
            }),
            _ => None,
        }
    }

    /// Nothing more is said of a title that the viewer has left.
    fn speaks_once_left(&self) -> bool {
        false
    }

    fn handed_title(&self, id: &str) -> Option<&Arc<Title>> {
        let warmed = self.warmed.as_ref().map(|(title, _)| title);
        let mut titles = self.playing.iter().chain(warmed);
        titles.find(|title| title.content_id == id)
    }

    fn describe(&self) -> String {
        #[cfg(any(test, feature = "debug-probes"))]
        return self.description();
        #[cfg(not(any(test, feature = "debug-probes")))]
        String::new()
    }
}

#[cfg(test)]
mod tests;
