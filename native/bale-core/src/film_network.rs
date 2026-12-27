//! Keeps what the film reader knows of the network (`film_reader/known_servers.rs`) in step with the app: which servers have
//! HTTP/3 is read when the app starts, and forgotten connections are dropped when the device joins another network.

/// Which network it was. Windows also reports a change of a link's cost or strength: only another network counts, and not a
/// gap in the same one.
#[cfg(any(test, windows))]
#[derive(Default)]
struct Network {
    /// None until there was one.
    last: Option<String>,
}

#[cfg(any(test, windows))]
impl Network {
    /// `now` is None while there is none, or when Windows can't say. True: it is another one than before.
    fn has_changed(&mut self, now: Option<String>) -> bool {
        let is_other = now.is_some() && now != self.last;
        is_other && std::mem::replace(&mut self.last, now).is_some()
    }
}

/// Once, when the app starts, on a thread of its own: no film opens this early. `hear` runs whenever the network is another
/// one, before the connections are dropped.
#[cfg(windows)]
pub fn start(hear: impl Fn() + Send + 'static) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    let run = move || {
        let stores = crate::app_storage::here();
        // Without a folder every film only finds out anew.
        if let Ok(folder) = &stores.folder {
            let file = folder.join(crate::app_storage::names::FILM_SERVERS_FILE);
            crate::film_reader::known_servers::open(file);
        }
        // An app that hears of no change keeps connections that end by themselves.
        _ = on_windows::watch(hear);
    };
    STARTED.call_once(|| {
        let thread = std::thread::Builder::new().name("bale-film-network".into());
        _ = thread.spawn(run);
    });
}

#[cfg(windows)]
mod on_windows {
    use std::sync::{Mutex, PoisonError};

    use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};
    use windows_core::Result;

    use super::Network;

    pub fn watch(hear: impl Fn() + Send + 'static) -> Result<()> {
        crate::windows_threads::join()?;
        let network = Mutex::new(Network {
            last: current().ok(),
        });
        let changed = move |_: windows_core::Ref<windows_core::IInspectable>| {
            let has_changed = {
                let mut network = network.lock().unwrap_or_else(PoisonError::into_inner);
                network.has_changed(current().ok())
            };
            if has_changed {
                hear();
                crate::film_reader::network_changed();
            }
            Ok(())
        };
        NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(changed))?;
        Ok(())
    }

    fn current() -> Result<String> {
        let adapter = NetworkInformation::GetInternetConnectionProfile()?.NetworkAdapter()?;
        let network = adapter.NetworkItem().and_then(|item| item.NetworkId());
        Ok(format!(
            "{:?}/{:?}",
            adapter.NetworkAdapterId()?,
            network.ok()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_network_counts() {
        let mut network = Network::default();
        let mut changes = |now: Option<&str>| network.has_changed(now.map(str::to_owned));
        // The first one, also when the app started without any.
        assert!(!changes(None));
        assert!(!changes(Some("wire")));
        // Its cost or its strength is another one.
        assert!(!changes(Some("wire")));
        // A gap.
        assert!(!changes(None));
        assert!(!changes(Some("wire")));
        assert!(changes(Some("wireless")));
        assert!(!changes(None));
        assert!(changes(Some("wire")));
    }
}
