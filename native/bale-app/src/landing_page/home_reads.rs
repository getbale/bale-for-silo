//! When Home's rows are read (HomeViewModel.kt, TvHomeScreen.kt). One read runs at a time. The first one and those the
//! viewer asks for go on when Home leaves the screen; the others are quiet: what is on screen stays, and they end with
//! the visit. Any that fails for a reason that can pass is made again a little later, quietly (behavior-spec.md ST-2).

use std::time::Duration;

use bale_core::api::ApiError;

use crate::page::Tickets;

/// HomeViewModel.kt refreshFromRealtime: after 1, 2 and 4 seconds.
const RETRIES: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    pub ticket: u64,
    pub is_quiet: bool,
}

/// A read that is to be made again, [`HomeReads::retry`], once this time is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wait {
    pub ticket: u64,
    pub after: Duration,
}

#[derive(Debug, Default)]
pub struct HomeReads {
    tickets: Tickets,
    /// The read on its way, and how many retries came before it.
    reading: Option<(Read, u32)>,
    /// The wait for a retry, and its number.
    waiting: Option<(Wait, u32)>,
    is_shown: bool,
    was_shown: bool,
    /// A read has ended, whether or not it had an answer.
    has_result: bool,
    /// The last one failed for a reason that can pass.
    has_failed: bool,
    /// Something changed since the last read began.
    is_wanted: bool,
}

impl HomeReads {
    /// Rows may be on their way that aren't there yet: nothing was read, or the viewer waits for a read.
    pub fn is_loading(&self) -> bool {
        !self.has_result || self.reading.is_some_and(|(read, _)| !read.is_quiet)
    }

    /// The first read, or one the viewer asks for. It takes the place of a retry; None while another read runs.
    pub fn begin(&mut self) -> Option<Read> {
        self.reading.is_none().then(|| self.start(false, 0))
    }

    /// As [`Self::begin`], once a read has failed: also in place of a quiet one, which may wait long for its answer.
    pub fn begin_anew(&mut self) -> Option<Read> {
        self.reading.take_if(|(read, _)| read.is_quiet);
        self.begin()
    }

    /// Home is on screen. A return reads again.
    pub fn show(&mut self) -> Option<Read> {
        self.is_wanted |= self.was_shown && self.has_result;
        self.was_shown = true;
        self.is_shown = true;
        self.next()
    }

    /// Home left the screen, and a quiet read or its retry with it: the next visit reads instead.
    pub fn hide(&mut self) {
        self.is_shown = false;
        let quiet = self.reading.take_if(|(read, _)| read.is_quiet);
        self.is_wanted |= quiet.is_some() | self.waiting.take().is_some();
    }

    /// Something changed. However often that is said while a read runs, one follows it.
    pub fn want(&mut self) -> Option<Read> {
        self.is_wanted = true;
        self.next()
    }

    /// The read that is due, if it can start now. A retry that waits covers what changes meanwhile.
    pub fn next(&mut self) -> Option<Read> {
        let can_start = self.is_shown && self.has_result;
        let is_free = self.reading.is_none() && self.waiting.is_none();
        (can_start && is_free && self.is_wanted).then(|| self.start(true, 0))
    }

    /// The time of [`Self::wait`] is over. None: the retry isn't needed any more.
    pub fn retry(&mut self, ticket: u64) -> Option<Read> {
        let (_, number) = self.waiting.take_if(|(wait, _)| wait.ticket == ticket)?;
        Some(self.start(true, number))
    }

    /// The server answers again: a read that failed is made at once, and has all its retries ahead of it.
    pub fn server_back(&mut self) -> Option<Read> {
        if let Some((_, retry)) = &mut self.reading {
            *retry = 0;
            return None;
        }
        (self.is_shown && self.has_failed).then(|| self.start(true, 0))
    }

    fn start(&mut self, is_quiet: bool, retry: u32) -> Read {
        self.waiting = None;
        self.has_failed = false;
        self.is_wanted &= !is_quiet;
        let ticket = self.tickets.issue();
        let read = Read { ticket, is_quiet };
        self.reading = Some((read, retry));
        read
    }

    /// The read with this ticket has ended. False: it isn't the one Home waits for, and its answer counts for nothing.
    pub fn end(&mut self, ticket: u64, error: Option<&ApiError>) -> bool {
        let Some((_, retry)) = self.reading.take_if(|(read, _)| read.ticket == ticket) else {
            return false;
        };
        self.has_result = true;
        self.has_failed = error.is_some_and(ApiError::can_pass);
        if self.has_failed && self.is_shown && retry < RETRIES {
            let wait = Wait {
                ticket: self.tickets.issue(),
                after: Duration::from_secs(1 << retry),
            };
            self.waiting = Some((wait, retry + 1));
        }
        true
    }

    /// The newest ticket there is.
    pub fn last_ticket(&self) -> u64 {
        self.tickets.last()
    }

    /// What the next read waits for.
    pub fn wait(&self) -> Option<Wait> {
        self.waiting.map(|(wait, _)| wait)
    }
}

#[cfg(test)]
mod tests;
