//! What Home has besides rows: its own rule for reading them, the server's events, and the art settings.

use bale_core::api::ApiError;
use bale_core::artwork_settings::{ArtworkSettings, EpisodeImages};
use bale_core::catalog::landing::Av1Title;
use bale_core::landing_calls::HomeArguments;
use bale_core::page_calls::Widths;
use ui::landing_content::State;

use super::calls::{Answer, Call};
use super::home_reads::{HomeReads, Read};
use super::{Feed, LandingPage, Shown, Step};
use crate::failure_text::failure_text;
use crate::host::Request;
use crate::landing_cards::Draw;

/// Home rests once its rows have been shown, and no button was pressed, for this long.
const REST_MS: u64 = 2000;

/// The page's only timer: the wait before a read is made again.
const RETRY: u8 = 0;

pub(super) struct Home {
    reads: HomeReads,
    /// What is known of the settings its cards' art follows.
    artwork: ArtworkSettings,
    /// The last read that was asked for before this visit. The host's settings may be newer than what it read of them.
    last_visits: u64,
    /// What an empty Home says after a read that failed, until one has an answer or the viewer asks for another.
    failure: Option<String>,
}

impl Default for Home {
    fn default() -> Self {
        Self {
            reads: HomeReads::default(),
            artwork: ArtworkSettings {
                title_art: None,
                episode_images: EpisodeImages::Unknown,
            },
            last_visits: 0,
            failure: None,
        }
    }
}

impl LandingPage {
    pub(super) fn is_home(&self) -> bool {
        matches!(self.feed, Feed::Home { .. })
    }

    /// What Home had is there at once. The first read may still be on its way from an earlier visit.
    pub(super) fn open_home(&mut self, artwork: Option<ArtworkSettings>) {
        if let Some(artwork) = artwork {
            self.home.artwork = artwork.or(self.home.artwork);
        }
        self.home.last_visits = self.home.reads.last_ticket();
        if !self.has_rows() && self.home.reads.is_loading() {
            self.show_loading();
        } else {
            self.show_home();
        }
        if let Feed::Home {
            profile: Some(profile),
        } = &self.feed
        {
            self.steps.push(Step::Follow(profile.clone()));
        }
        let read = self.home.reads.show();
        self.read_home(read);
        if self.shown == Shown::Loading {
            self.begin_home();
        }
    }

    pub(super) fn close_home(&mut self) {
        self.home.reads.hide();
    }

    /// The first read, or Refresh and Retry. Nothing while another read runs: its answer is on its way. Retry doesn't
    /// wait for that of a quiet one.
    pub(super) fn begin_home(&mut self) {
        let reads = &mut self.home.reads;
        let read = match self.home.failure {
            Some(_) => reads.begin_anew(),
            None => reads.begin(),
        };
        let Some(read) = read else {
            return;
        };
        self.home.failure = None;
        if !self.has_rows() {
            self.show_loading();
        }
        self.read_home(Some(read));
    }

    /// Something changed on the server.
    pub(super) fn on_outdated(&mut self) {
        let read = self.home.reads.want();
        self.read_home(read);
    }

    pub(super) fn on_time_up(&mut self, ticket: u64) {
        let read = self.home.reads.retry(ticket);
        self.read_home(read);
    }

    pub(super) fn retry_home(&mut self) {
        let read = self.home.reads.server_back();
        self.read_home(read);
    }

    fn read_home(&mut self, read: Option<Read>) {
        let Some(read) = read else {
            return;
        };
        let home = HomeArguments {
            widths: Widths::TV,
            known: self.home.artwork,
            shown: self.shown_digest(),
        };
        self.call(Call::Home { read, home });
    }

    /// Also while Home is away: the rows are kept for its return.
    pub(super) fn on_home_rows(&mut self, read: Read, answer: Result<Answer, ApiError>) {
        let answer = match answer {
            Ok(Answer::Rows(answer)) => Ok(answer),
            Ok(_) => Err(ApiError::Unreadable),
            Err(error) => Err(error),
        };
        if !self.home.reads.end(read.ticket, answer.as_ref().err()) {
            return;
        }
        let mut changes_screen = true;
        match answer {
            Ok(answer) => {
                self.home.failure = None;
                if let Some(artwork) = answer.facts.artwork {
                    self.home.artwork = artwork.or(self.home.artwork);
                    if self.is_open && read.ticket > self.home.last_visits {
                        self.ask(Request::KeepArtwork { artwork });
                    }
                }
                self.take(answer);
            }
            // Rows that are there stay, without a word, and so does the error (ST-2).
            Err(error) => {
                let is_blank = !self.has_rows();
                changes_screen = is_blank && self.home.failure.is_none();
                if changes_screen {
                    let failure = failure_text(&error, "Failed to load home sections");
                    self.home.failure = Some(failure);
                }
            }
        }
        if !self.is_open {
            return;
        }
        if changes_screen {
            self.show_home();
        }
        if let Some(wait) = self.home.reads.wait() {
            self.steps.push(Step::Wait {
                timer: RETRY,
                ticket: wait.ticket,
                after: wait.after,
            });
        }
        let next = self.home.reads.next();
        self.read_home(next);
    }

    pub(super) fn prepare_at_rest(&mut self, av1: Option<Av1Title>) {
        self.ask(Request::PrepareAtRest {
            after_ms: REST_MS,
            av1,
        });
    }

    fn show_loading(&mut self) {
        self.shown = Shown::Loading;
        self.draw(Draw::State(State::Loading));
    }

    /// Its rows, that it has none, or why.
    fn show_home(&mut self) {
        match self.home.failure.clone() {
            Some(failure) if !self.has_rows() => self.show_error(failure),
            _ => self.show(false),
        }
    }
}
