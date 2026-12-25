//! Tells the engine early what lies far from a film's head but is needed to open it: chapters and the like, and where a resumed
//! film goes on. The demuxer gets there only after the head and the index, and the player opens it some time after the film; by
//! then all of it is on its way (`resume_ahead.rs`).

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use huitzil_core::{ByteSource, HintPriority, TransportHint};
use huitzil_transport_http::SharedReader;

use crate::resume_ahead::{self, Film};

/// A film that takes longer to open gets no help.
const PATIENCE: Duration = Duration::from_secs(10);
/// How often to look whether bytes have come.
const LOOK: Duration = Duration::from_millis(2);
/// The first bytes of a block that is read for what they say about the rest.
const BLOCK: u64 = 1 << 20;
/// How much of the place comes before anything else. From there on the player's own reads bring the film.
const PLACE: u64 = 1 << 20;

/// Announces what the demuxer goes to behind the film, such as its chapters, and where the film is at `place` unless that is its
/// start, in the background.
pub fn announce(reader: &Arc<SharedReader>, length: u64, place: Duration) {
    let opening = Opening {
        reader: Arc::downgrade(reader),
        length,
        until: Instant::now() + PATIENCE,
    };
    // Without the thread the demuxer finds its own way.
    let _ = std::thread::Builder::new()
        .name("bale-film-place".into())
        .spawn(move || resume_ahead::run(&opening, BLOCK, place));
}

struct Opening {
    reader: Weak<SharedReader>,
    length: u64,
    until: Instant,
}

impl Opening {
    fn hint(&self, hint: TransportHint) {
        if let Some(reader) = self.reader.upgrade() {
            reader.hint(hint);
        }
    }

    /// Waits until the bytes are there; false if they won't come, or too late.
    fn comes(&self, offset: u64, len: u64) -> bool {
        // None once the film is closed.
        let there = || {
            let reader = self.reader.upgrade()?;
            let resident = reader.resident(offset, len);
            (resident || !reader.view(0).aborted()).then_some(resident)
        };
        match there() {
            None => return false,
            Some(true) => return true,
            Some(false) => self.want(offset, offset + len),
        }
        while Instant::now() < self.until {
            std::thread::sleep(LOOK);
            match there() {
                None => return false,
                Some(true) => return true,
                Some(false) => {}
            }
        }
        false
    }
}

impl Film for Opening {
    fn length(&self) -> u64 {
        self.length
    }

    fn read(&self, position: u64, buffer: &mut [u8]) -> usize {
        let left = self.length.saturating_sub(position);
        let wanted = left.min(buffer.len() as u64) as usize;
        if wanted == 0 || !self.comes(position, wanted as u64) {
            return 0;
        }
        // Not `read_at`: the player's reads take their turns there, and one of them may wait for the network.
        self.reader
            .upgrade()
            .map_or(0, |reader| reader.peek(position, &mut buffer[..wanted]))
    }

    fn goes_forward(&self) {}

    fn want(&self, from: u64, to: u64) {
        self.hint(TransportHint::WillRead {
            offset: from,
            len: to.min(self.length).saturating_sub(from),
            priority: HintPriority::Now,
        });
    }

    /// Not the engine's `Landing`: that asks for nothing while the demuxer's read of the index waits.
    fn want_place(&self, from: u64, _: u64) {
        self.want(from, from.saturating_add(PLACE));
    }

    fn read_on(&self) {}
}

#[cfg(test)]
mod tests;
