//! What Windows says of the network, and whether the console has one. The player asks for that all the time, on any thread, so
//! it is read once and with each change.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use bale_core::connection_speed::Network;

use super::Console;

/// Windows' `NetworkConnectivityLevel::LocalAccess`, the lowest that reaches anything. A server on the same network needs no
/// more, and the higher ones are the internet.
const LOCAL_ACCESS: i32 = 1;

#[derive(Default)]
pub struct Reach {
    is_followed: OnceLock<()>,
    is_offline: AtomicBool,
    changes: AtomicU32,
}

impl Console {
    /// From the first call on it is known whether the console has a network, and `changed` hears of every other one, on any
    /// thread.
    pub fn follow_network(&'static self, changed: impl Fn() + Send + Sync + 'static) {
        if self.reach.is_followed.set(()).is_err() {
            return;
        }
        self.read_reach();
        let changed = move || {
            self.reach.changes.fetch_add(1, Ordering::Relaxed);
            self.read_reach();
            changed();
        };
        if let Err(code) = self.system.watch_network(Box::new(changed)) {
            self.log(&format!("the network isn't followed: 0x{code:08X}"));
        }
    }

    /// A console that can't say what it is connected to isn't known to be offline.
    fn read_reach(&self) {
        let levels = self.system.connectivity();
        let has_none = |levels: Vec<i32>| !levels.into_iter().any(|level| level >= LOCAL_ACCESS);
        let is_offline = levels.is_ok_and(has_none);
        self.reach.is_offline.store(is_offline, Ordering::Relaxed);
    }

    /// The console has no network, as of the last change. It holds a start that waits for the server: an outage never ends a
    /// film by itself.
    pub fn is_offline(&self) -> bool {
        self.reach.is_offline.load(Ordering::Relaxed)
    }

    /// How often the network was another one since it is followed. What a film measured across a change belongs to none of them.
    pub fn network_changes(&self) -> u32 {
        self.reach.changes.load(Ordering::Relaxed)
    }

    /// The connection to the internet, for a test of its speed. One that Windows says nothing of isn't metered.
    pub fn network(&self) -> Network {
        let link = self.system.link().ok().flatten();
        link.map(Network::from).unwrap_or_default()
    }
}
