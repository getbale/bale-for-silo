//! What the viewer does on the page: request the title, take that back, be told when it is there, open another one.

use bale_core::api::ApiError;
use bale_core::request_calls::{CreateArguments, FollowArguments, Outcome, RequestArguments};
use bale_core::request_detail::ActionKind;
use ui::detail_event::{About, Subject};

use super::{Answer, Call, Place, RequestTitlePage};
use crate::host::Request;
use crate::request_texts::{self, CANCEL, FOLLOW, SUBMIT, UNFOLLOW};

/// The changes on their way, one of each kind, by their tickets.
#[derive(Default)]
pub struct Changes {
    pub submitting: Option<u64>,
    pub cancelling: Option<u64>,
    pub following: Option<u64>,
}

/// Whether the answer with this ticket is the one waited for, which ends the wait.
fn ends(waiting: &mut Option<u64>, ticket: u64) -> bool {
    waiting.take_if(|waiting| *waiting == ticket).is_some()
}

fn written(answer: Result<Answer, ApiError>) -> Result<Outcome, ApiError> {
    match answer? {
        Answer::Written(outcome) => Ok(outcome),
        _ => Err(ApiError::Unreadable),
    }
}

impl RequestTitlePage {
    // ---- The buttons. Each press is the confirmation: nothing is asked first (PM-Req-3).

    /// Request, Request Again or Open in Library.
    pub(super) fn press_primary(&mut self) {
        let Some(title) = self.title.as_ref() else {
            return;
        };
        if self.changes.submitting.is_some() {
            return;
        }
        if let Some(library) = &self.drawn.library {
            self.ask(open_library(library.clone()));
            return;
        }
        if !title.is_enabled() {
            return;
        }
        let request = title.new_request();
        self.alert.clear();
        let Some(title) = request else {
            // Requested meanwhile, from another page: this one shows that now.
            self.show();
            return;
        };
        let ticket = self.tickets.issue();
        self.changes.submitting = Some(ticket);
        self.show();
        let viewer = self.start.viewer;
        let arguments = CreateArguments { viewer, title };
        self.call(Call::Create { ticket, arguments });
    }

    pub(super) fn press_cancel(&mut self) {
        let Some(id) = self.drawn.cancel.clone() else {
            return;
        };
        if self.changes.cancelling.is_some() {
            return;
        }
        let ticket = self.tickets.issue();
        self.changes.cancelling = Some(ticket);
        self.alert.clear();
        self.show();
        let viewer = self.start.viewer;
        let arguments = RequestArguments { viewer, id };
        self.call(Call::Cancel { ticket, arguments });
    }

    pub(super) fn press_follow(&mut self) {
        let mut kinds = self.drawn.actions.iter().map(|action| action.kind);
        let is_on = kinds.find_map(|kind| match kind {
            ActionKind::Follow { on } => Some(on),
            _ => None,
        });
        let Some(is_on) = is_on.filter(|_| self.changes.following.is_none()) else {
            return;
        };
        let ticket = self.tickets.issue();
        self.changes.following = Some(ticket);
        self.alert.clear();
        self.show();
        let arguments = FollowArguments {
            viewer: self.start.viewer,
            media_type: self.start.media_type.clone(),
            id: self.start.tmdb_id,
            on: !is_on,
        };
        self.call(Call::Follow { ticket, arguments });
    }

    // ---- Their answers. One from another visit is nobody's.

    pub(super) fn on_requested(&mut self, ticket: u64, answer: Result<Answer, ApiError>) {
        if ends(&mut self.changes.submitting, ticket) {
            self.end_change(request_texts::result(&SUBMIT, written(answer)));
        }
    }

    pub(super) fn on_cancelled(&mut self, ticket: u64, answer: Result<Answer, ApiError>) {
        if ends(&mut self.changes.cancelling, ticket) {
            self.end_change(request_texts::result(&CANCEL, written(answer)));
        }
    }

    /// The server may have done it: then the title is read again, which settles what nobody confirmed.
    fn end_change(&mut self, result: Option<request_texts::Result>) {
        let Some(result) = result else {
            return;
        };
        let is_read = result.is_done || result.is_unconfirmed;
        self.say(result);
        if is_read {
            self.read();
        }
    }

    /// The answer counts for the title as it is by now: it may have been read again meanwhile.
    pub(super) fn on_followed(&mut self, ticket: u64, on: bool, answer: Result<Answer, ApiError>) {
        if !ends(&mut self.changes.following, ticket) {
            return;
        }
        let outcome = answer.and_then(|answer| match answer {
            Answer::Followed(followed) => {
                if followed.outcome == Outcome::Done {
                    let title = self.title.as_ref();
                    self.title = title.map(|title| title.with_follow(followed.request));
                }
                Ok(followed.outcome)
            }
            _ => Err(ApiError::Unreadable),
        });
        let texts = if on { &FOLLOW } else { &UNFOLLOW };
        if let Some(result) = request_texts::result(texts, outcome) {
            self.say(result);
        }
    }

    /// Why a change failed stays on the details line; what a done one says is a toast (ui-components B.3 item 6).
    fn say(&mut self, result: request_texts::Result) {
        self.alert.clear();
        if !result.is_done {
            self.alert = result.message.unwrap_or_default();
            self.show();
            return;
        }
        self.show();
        if let Some(toast) = request_texts::toast(result) {
            self.ask(toast);
        }
    }

    // ---- What opens

    /// A title of the library opens its own page, any other its request page (PM-Req-4).
    pub(super) fn open_card(&mut self, subject: &Subject) {
        let About::Card { item: Some(id), .. } = &subject.about else {
            return;
        };
        let title = self.title.as_ref();
        let card = title.and_then(|title| {
            let mut cards = title.recommendations().iter();
            cards.find(|card| card.key == *id)
        });
        let Some(card) = card else {
            return;
        };
        let request = match card.library() {
            Some(library) => open_library(library.to_owned()),
            None => Request::RequestTitle {
                media_type: card.id.media_type.clone(),
                tmdb_id: card.id.tmdb_id,
            },
        };
        self.place = Place::Card(id.clone());
        self.ask(request);
    }

    /// The whole text behind the synopsis (PM-Movie-2).
    pub(super) fn open_reader(&mut self) {
        let Some(content) = self.title.as_ref().and_then(|title| title.reader()) else {
            return;
        };
        let request = Request::Reader {
            title: content.title.to_owned(),
            facts: content.facts,
            tagline: None,
            text: content.synopsis.to_owned(),
        };
        self.ask(request);
    }
}

fn open_library(content_id: String) -> Request {
    Request::Title {
        content_id,
        kind: None,
        library: None,
    }
}
