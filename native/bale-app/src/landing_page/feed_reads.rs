//! When the rows of a library or of For You are read again, and which answers they take. One read runs at a time. A
//! card's change is on screen before the server has it, so an answer from before it is dropped, and no read starts until
//! it is through.

#[derive(Debug, Default)]
pub struct FeedReads {
    version: u64,
    changes: u32,
    /// The version the read on its way began with.
    reading: Option<u64>,
    is_wanted: bool,
}

impl FeedReads {
    fn is_due(&self) -> bool {
        self.is_wanted && self.reading.is_none() && self.changes == 0
    }

    /// A read may start now. False: it follows once it can.
    pub fn begin(&mut self) -> bool {
        self.is_wanted = self.reading.is_some() || self.changes > 0;
        if self.is_wanted {
            return false;
        }
        self.reading = Some(self.version);
        true
    }

    /// The rows still are what the answer of the read on its way replaces.
    pub fn takes(&self) -> bool {
        self.changes == 0 && self.reading == Some(self.version)
    }

    /// The read is over, however it ended. True: read again now.
    pub fn end(&mut self) -> bool {
        self.is_wanted |= self.reading.take() != Some(self.version);
        self.is_due()
    }

    /// The page left the screen, and its read with it. A change goes on.
    pub fn leave(&mut self) {
        self.reading = None;
    }

    /// A card's change shows, and the server is being told.
    pub fn begin_change(&mut self) {
        self.changes += 1;
        self.version += 1;
    }

    /// The server took the change or refused it. `moves_cards`: it can move other cards, as a watched episode brings up the
    /// next one. True: read again now.
    pub fn end_change(&mut self, moves_cards: bool) -> bool {
        self.changes -= 1;
        self.is_wanted |= moves_cards;
        self.is_due()
    }
}

#[cfg(test)]
mod tests;
