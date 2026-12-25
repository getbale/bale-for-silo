//! The servers that have HTTP/3, kept from one start of the app to the next: otherwise the first film after each start
//! would open over HTTP/2.
//!
//! The file names hosts the viewer uses. It lies in the app's private folder, goes with the sign-ins ([`forget`]), and
//! nothing of it is ever logged.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use huitzil_transport_http::Http3Server;
use serde::{Deserialize, Serialize};

use super::client;

/// Far more than the engine keeps.
const MOST_BYTES: u64 = 64 * 1024;

#[derive(Default)]
struct Store {
    path: Option<PathBuf>,
    /// What the file holds, to write only news.
    written: Vec<u8>,
}

static STORE: Mutex<Store> = Mutex::new(Store {
    path: None,
    written: Vec::new(),
});

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `Http3Server` as the file has it. Times are seconds since 1970.
#[derive(Serialize, Deserialize)]
struct Entry {
    host: String,
    port: u16,
    http3_port: u16,
    until: u64,
    persist: bool,
    handshake_us: u64,
    tcp_speed: Option<u64>,
    slower_films: u8,
    rests_until: Option<u64>,
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn time(seconds: u64) -> Option<SystemTime> {
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

impl From<Http3Server> for Entry {
    fn from(server: Http3Server) -> Self {
        Entry {
            host: server.host,
            port: server.port,
            http3_port: server.http3_port,
            until: seconds(server.until),
            persist: server.persist,
            handshake_us: server.handshake.as_micros().min(u128::from(u64::MAX)) as u64,
            tcp_speed: server.tcp_speed,
            slower_films: server.slower_films,
            rests_until: server.rests_until.map(seconds),
        }
    }
}

impl Entry {
    /// None for a time no clock has.
    fn server(self) -> Option<Http3Server> {
        Some(Http3Server {
            host: self.host,
            port: self.port,
            http3_port: self.http3_port,
            until: time(self.until)?,
            persist: self.persist,
            handshake: Duration::from_micros(self.handshake_us),
            tcp_speed: self.tcp_speed,
            slower_films: self.slower_films,
            rests_until: self.rests_until.and_then(time),
        })
    }
}

fn encode(servers: Vec<Http3Server>) -> Vec<u8> {
    let entries: Vec<Entry> = servers.into_iter().map(Entry::from).collect();
    serde_json::to_vec(&entries).unwrap_or_default()
}

/// A damaged file, or one of another version, knows no server.
fn decode(bytes: &[u8]) -> Vec<Http3Server> {
    let entries: Vec<Entry> = serde_json::from_slice(bytes).unwrap_or_default();
    entries.into_iter().filter_map(Entry::server).collect()
}

fn read(path: &Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Ok(file) = fs::File::open(path) {
        let _ = file.take(MOST_BYTES).read_to_end(&mut bytes);
    }
    bytes
}

/// Names the file, and tells the client of the films what it holds. Once, when the app starts.
pub fn open(path: PathBuf) {
    let mut store = store();
    store.written = read(&path);
    store.path = Some(path);
    let servers = decode(&store.written);
    if !servers.is_empty()
        && let Ok(client) = client::shared()
    {
        client.restore_http3_servers(servers);
    }
}

/// Writes what the client knows now, if that is news. A failure loses only the head start.
pub fn save() {
    let mut store = store();
    let (Some(path), Some(client)) = (store.path.clone(), client::existing()) else {
        return;
    };
    let bytes = encode(client.http3_servers());
    if bytes == store.written {
        return;
    }
    // Whole or not at all: the app can end at any time.
    let part = path.with_extension("part");
    if fs::write(&part, &bytes)
        .and_then(|()| fs::rename(&part, &path))
        .is_ok()
    {
        store.written = bytes;
    }
}

/// [`save`] on its own thread, for a caller who must not wait for the disk.
pub fn save_soon() {
    if store().path.is_some() {
        let _ = std::thread::Builder::new()
            .name("bale-film-servers".into())
            .spawn(save);
    }
}

/// Deletes the list, here and in the client: the viewer signed out.
pub fn forget() {
    let mut store = store();
    client::forget();
    store.written.clear();
    if let Some(path) = &store.path {
        let _ = fs::remove_file(path.with_extension("part"));
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests;
