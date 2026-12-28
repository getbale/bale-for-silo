//! Keeps the login of an open film current, by the rule of every other request: headers that were renewed ahead of time
//! are handed over within a minute, and a token that the server refused is renewed once.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use super::{Login, Media};
use crate::api::Stop;
use crate::auth_client::Refresher;
use crate::film_order::Failure;
use crate::sign_in::{Headers, token};

const CHECK: Duration = Duration::from_secs(60);

/// A reader that asks again and again while its film plays.
pub trait AsksAgain: Send + Sync {
    fn set_headers(&self, headers: Headers);

    /// `refresher` is called with the number of the headers that were refused: how often they were replaced before.
    fn set_refresher(&self, refresher: Refresher);
}

enum Word {
    Refused(u64),
    Over,
}

/// Lives as long as its reader is open.
pub struct HeaderKeeper {
    stop: Arc<Stop>,
    word: Sender<Word>,
}

impl HeaderKeeper {
    /// `headers`: those the reader was opened with.
    pub fn start(
        reader: Arc<dyn AsksAgain>,
        media: Media,
        login: Arc<dyn Login>,
        headers: Headers,
    ) -> Result<Self, Failure> {
        let (word, words) = channel();
        let stop = Arc::new(Stop::default());
        let refused = word.clone();
        reader.set_refresher(Box::new(move |generation| {
            let _ = refused.send(Word::Refused(generation));
        }));
        let kept = Kept {
            reader,
            media,
            login,
            stop: stop.clone(),
            headers,
            generation: 0,
        };
        std::thread::Builder::new()
            .name("bale-film-login".into())
            .spawn(move || kept.keep(&words, CHECK))
            .map_err(|_| Failure::OUT_OF_THREADS)?;
        Ok(HeaderKeeper { stop, word })
    }
}

impl Drop for HeaderKeeper {
    fn drop(&mut self) {
        self.stop.stop();
        let _ = self.word.send(Word::Over);
    }
}

pub(super) struct Kept {
    pub(super) reader: Arc<dyn AsksAgain>,
    pub(super) media: Media,
    pub(super) login: Arc<dyn Login>,
    pub(super) stop: Arc<Stop>,
    pub(super) headers: Headers,
    pub(super) generation: u64,
}

impl Kept {
    fn keep(mut self, words: &Receiver<Word>, check: Duration) {
        while !self.stop.is_stopped() {
            match words.recv_timeout(check) {
                Ok(Word::Refused(generation)) => self.renew(generation),
                Err(RecvTimeoutError::Timeout) => self.check(),
                Ok(Word::Over) | Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// A renewal that fails gives the old headers back: the reader's next try is then refused at once and says so,
    /// instead of waiting for headers that don't come.
    pub(super) fn renew(&mut self, generation: u64) {
        if generation != self.generation {
            return;
        }
        let refused = token(&self.headers);
        let renewed = self.media.headers(&*self.login, &self.stop, refused);
        self.replace(renewed.unwrap_or_else(|_| self.headers.clone()));
    }

    /// An outage or another viewer changes nothing: a refused token still says so.
    pub(super) fn check(&mut self) {
        let now = self.media.headers(&*self.login, &self.stop, None);
        if let Ok(now) = now
            && token(&now) != token(&self.headers)
        {
            self.replace(now);
        }
    }

    fn replace(&mut self, headers: Headers) {
        if self.stop.is_stopped() {
            return;
        }
        self.reader.set_headers(headers.clone());
        self.headers = headers;
        self.generation += 1;
    }
}
