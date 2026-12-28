//! Who uses the memory for films. What an idle player leaves behind goes back to the system only while no other one is there:
//! the next episode's may have opened before the one before has ended.

use std::collections::HashSet;

/// By the player's number.
#[derive(Debug, Default)]
pub struct Resources {
    players: HashSet<u64>,
}

impl Resources {
    pub fn take(&mut self, player: u64) {
        self.players.insert(player);
    }

    pub fn end(&mut self, player: u64) {
        self.players.remove(&player);
    }

    pub fn is_idle(&self) -> bool {
        self.players.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_players_end_leaves_the_next_ones_alone() {
        let mut resources = Resources::default();
        assert!(resources.is_idle());
        resources.take(1);
        resources.take(2);
        resources.end(1);
        assert!(!resources.is_idle());
        // Its end may come twice, and so may what it takes.
        resources.end(1);
        resources.take(2);
        assert!(!resources.is_idle());
        resources.end(2);
        assert!(resources.is_idle());
    }
}
