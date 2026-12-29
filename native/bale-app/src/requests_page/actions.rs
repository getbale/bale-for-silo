//! What the viewer does with a card: open it, take a request back, take a failed one off the list.

use bale_core::api::ApiError;
use bale_core::request_calls::{OfferedAction, Outcome, RequestArguments};

use super::{Call, RequestsPage};
use crate::host::{Button, Request, ToastKind};
use crate::request_texts::{self, CANCEL, REMOVE, REMOVED};

#[cfg(any(test, feature = "debug-probes"))]
const NOTHING_SENT: &str = "Sample page: nothing was sent";
const REMOVE_REQUEST: &str = "Remove request";

/// The question on screen. A failed request is removed after a second one.
pub enum Question {
    Cancel {
        request: String,
    },
    Remove {
        request: String,
        /// The request's.
        title: String,
    },
    ConfirmRemove {
        request: String,
    },
}

impl Question {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Cancel { .. } => "cancel",
            Self::Remove { .. } => "remove",
            Self::ConfirmRemove { .. } => "confirm-remove",
        }
    }
}

/// A removal that was sent.
pub struct Removal {
    request: String,
    result: request_texts::Result,
}

impl RequestsPage {
    /// A title of the library opens its own page, any other its request page.
    pub(super) fn open_card(&mut self) {
        if self.is_leaving || self.question.is_some() {
            return;
        }
        #[cfg(any(test, feature = "debug-probes"))]
        if self.is_sample {
            self.say(NOTHING_SENT);
            return;
        }
        let Some(card) = self.focused_card() else {
            return;
        };
        let request = match card.library() {
            Some(library) => Request::Title {
                content_id: library.to_owned(),
                kind: None,
                library: None,
            },
            None if card.has_request_page() => Request::RequestTitle {
                media_type: card.id.media_type.clone(),
                tmdb_id: card.id.tmdb_id,
            },
            None => {
                self.say("Request details for this media type are not available on TV yet");
                return;
            }
        };
        self.is_leaving = true;
        self.ask(request);
    }

    /// Asks before a request that waits is cancelled, or a failed one removed (TvRequestItem.actions).
    pub(super) fn offer(&mut self) {
        let card = self.focused_card();
        let Some((card, offer)) = card.and_then(|card| Some((card, self.list.offer(card)?))) else {
            return;
        };
        let title = card.title.clone();
        let (question, confirm) = match offer.action {
            OfferedAction::Cancel => (Question::Cancel { request: offer.id }, "Cancel Request"),
            OfferedAction::Remove => {
                let title = title.clone();
                let request = offer.id;
                (Question::Remove { request, title }, REMOVE_REQUEST)
            }
        };
        self.put(question, title, offer.status, confirm, "Close");
    }

    /// The safe button comes first and has focus, so that a stray Select changes nothing.
    fn put(
        &mut self,
        question: Question,
        title: String,
        text: String,
        confirm: &'static str,
        other: &'static str,
    ) {
        self.question = Some(question);
        self.ask(Request::Question {
            title,
            text,
            scrolls: false,
            confirm,
            alternative: None,
            other,
            first: Button::Other,
        });
    }

    pub(super) fn on_confirmed(&mut self) {
        match self.question.take() {
            Some(Question::Cancel { request }) => self.send(request, Call::Cancel),
            Some(Question::Remove { request, title }) => {
                let text = format!(
                    "Your failed request for \"{title}\" will be deleted. You can request the title again later."
                );
                self.put(
                    Question::ConfirmRemove { request },
                    "Remove this request?".to_owned(),
                    text,
                    REMOVE_REQUEST,
                    "Keep request",
                );
            }
            Some(Question::ConfirmRemove { request }) => self.send(request, Call::Remove),
            None => {}
        }
    }

    /// Sends a change once, unless it became impossible since it was offered.
    fn send(&mut self, id: String, change: fn(RequestArguments) -> Call) {
        #[cfg(any(test, feature = "debug-probes"))]
        if self.is_sample {
            self.say(NOTHING_SENT);
            return;
        }
        if self.list.offer_for(&id).is_some() {
            let viewer = self.viewer;
            self.call(change(RequestArguments { viewer, id }));
        }
    }

    /// Says how it ended, and reads the list again, which settles what the server didn't confirm.
    pub(super) fn on_cancelled(&mut self, answer: Result<Outcome, ApiError>) {
        let Some(result) = request_texts::result(&CANCEL, answer) else {
            return;
        };
        if let Some(toast) = request_texts::toast(result) {
            self.ask(toast);
        }
        self.keep_focus();
        self.read();
    }

    /// Reads the list again first: a removal that nobody confirmed is one when the request isn't on it
    /// (MyRequestsViewModel.removeFailed).
    pub(super) fn on_removed(&mut self, request: String, answer: Result<Outcome, ApiError>) {
        let Some(result) = request_texts::result(&REMOVE, answer) else {
            return;
        };
        self.keep_focus();
        self.read();
        self.removal = Some(Removal { request, result });
    }

    /// The list may leave focus on nothing. A viewer who went to the top bar meanwhile stays there.
    fn keep_focus(&mut self) {
        self.wants_focus |= self.has_host_focus;
    }

    pub(super) fn say_removal(&mut self) {
        let Some(Removal {
            request,
            mut result,
        }) = self.removal.take()
        else {
            return;
        };
        if result.is_unconfirmed && !self.list.lists(&request) {
            result.is_done = true;
            result.message = Some(REMOVED.to_owned());
        }
        if let Some(toast) = request_texts::toast(result) {
            self.ask(toast);
        }
    }

    fn say(&mut self, text: &str) {
        self.ask(Request::Toast {
            text: text.to_owned(),
            kind: ToastKind::Info,
        });
    }
}
