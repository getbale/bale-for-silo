use crate::http::{self, Pool};
use crate::{hls::split_url, http_redirect};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

const IDLE: Duration = Duration::from_secs(10);
const DAY: Duration = Duration::from_secs(86400);
const MIB: u64 = 1024 * 1024;

type Done = Box<dyn FnOnce(Option<&Path>, u16) + Send>;
type Job = (String, PathBuf);

#[derive(Default)]
struct Host {
    workers: usize,
    busy: usize,
    queue: VecDeque<Job>,
}

#[derive(Default)]
struct State {
    hosts: HashMap<String, Host>,
    pending: HashMap<PathBuf, Vec<Done>>,
    // By address, not by picture: Silo answers 404 for an expired address too, and the page's next one works.
    missing: HashMap<String, (Instant, u16)>,
    touches: HashSet<PathBuf>,
    trim: bool,
    maintaining: bool,
    #[cfg(feature = "debug-probes")]
    stats: Stats,
}

#[cfg(feature = "debug-probes")]
#[derive(Clone, Default, serde::Serialize)]
struct Stats {
    now_ms: u128,
    found: u64,
    not_found: u64,
    joined: u64,
    downloads: VecDeque<Download>,
}

#[derive(Default)]
#[cfg_attr(feature = "debug-probes", derive(Clone, serde::Serialize))]
struct Download {
    #[cfg(feature = "debug-probes")]
    start_ms: u128,
    #[cfg(feature = "debug-probes")]
    end_ms: u128,
    bytes: u64,
    attempts: u32,
    ok: bool,
    status: u16,
}

pub(crate) struct Store {
    folder: PathBuf,
    state: Mutex<State>,
    ready: Condvar,
    // Serialize maintenance with publication and keep live partials out of directory cleanup.
    disk: Mutex<()>,
    connections: Mutex<HashMap<String, Connections>>,
    connection_ready: Condvar,
    retry_base: Duration,
    body_limit: u64,
    missing_ttl: Duration,
    #[cfg(feature = "debug-probes")]
    clock: Instant,
}

pub(crate) fn key(identity: &str, path: &str) -> String {
    let ext = path
        .split(['?', '#'])
        .next()
        .and_then(|path| path.rsplit('/').next())
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| ext)
        .filter(|ext| {
            (1..=4).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        })
        .unwrap_or("img");
    let mut name = String::with_capacity(37);
    for byte in &Sha256::digest(identity.as_bytes())[..16] {
        write!(name, "{byte:02X}").unwrap();
    }
    name.push('.');
    name.push_str(&ext.to_ascii_lowercase());
    name
}

impl Store {
    pub(crate) fn open(folder: PathBuf) -> std::io::Result<Arc<Self>> {
        fs::create_dir_all(&folder)?;
        Ok(Arc::new(Self {
            folder,
            state: Mutex::default(),
            ready: Condvar::new(),
            disk: Mutex::new(()),
            connections: Mutex::default(),
            connection_ready: Condvar::new(),
            retry_base: Duration::from_millis(700),
            body_limit: 32 * MIB,
            // Short, because asking for a missing picture makes the server fetch it again.
            missing_ttl: Duration::from_secs(60),
            #[cfg(feature = "debug-probes")]
            clock: Instant::now(),
        }))
    }

    pub(crate) fn get(
        self: &Arc<Self>,
        url: &str,
        identity: &str,
        done: Done,
        hit: impl FnOnce(&Path) -> bool,
    ) -> i32 {
        let Ok(uri) = url.parse::<ureq::http::Uri>() else {
            return -1;
        };
        let (Some(host), Some((_, _, _, _, path))) = (uri.host(), split_url(url)) else {
            return -1;
        };
        let host = host.to_ascii_lowercase();
        let path = self.folder.join(key(identity, path));
        // Filesystem lookup is outside the scheduler mutex. A worker rechecks on a miss
        // in case it was publishing this file concurrently.
        if let Ok(meta) = fs::metadata(&path)
            && meta.is_file()
        {
            if !hit(&path) {
                return -1;
            }
            #[cfg(feature = "debug-probes")]
            {
                self.state.lock().unwrap().stats.found += 1;
            }
            // Nearly every file was used within the last day; those need no thread.
            if meta.modified().is_ok_and(|modified| age(modified) > DAY) {
                let mut state = self.state.lock().unwrap();
                state.touches.insert(path);
                self.maintain(&mut state);
            }
            return 1;
        }
        let mut state = self.state.lock().unwrap();
        #[cfg(feature = "debug-probes")]
        {
            state.stats.not_found += 1;
        }
        if let Some(&(expires, status)) = state.missing.get(url) {
            if expires > Instant::now() {
                return -i32::from(status);
            }
            state.missing.remove(url);
        }
        if let Some(waiters) = state.pending.get_mut(&path) {
            waiters.push(done);
            #[cfg(feature = "debug-probes")]
            {
                state.stats.joined += 1;
            }
            return 0;
        }
        let lane = state.hosts.entry(host.clone()).or_default();
        if lane.workers < 16 && lane.busy + lane.queue.len() >= lane.workers {
            let store = self.clone();
            let worker_host = host.clone();
            if std::thread::Builder::new()
                .spawn(move || store.worker(&worker_host))
                .is_ok()
            {
                lane.workers += 1;
            } else if lane.workers == 0 {
                state.hosts.remove(&host);
                return -1;
            }
        }
        lane.queue.push_back((url.to_owned(), path.clone()));
        state.pending.insert(path, vec![done]);
        self.ready.notify_all();
        0
    }

    fn worker(&self, host: &str) {
        loop {
            let (url, path) = {
                let state = self.state.lock().unwrap();
                let (mut state, _) = self
                    .ready
                    .wait_timeout_while(state, IDLE, |state| state.hosts[host].queue.is_empty())
                    .unwrap();
                let lane = state.hosts.get_mut(host).unwrap();
                let Some(job) = lane.queue.pop_front() else {
                    lane.workers -= 1;
                    if lane.workers == 0 {
                        state.hosts.remove(host);
                    }
                    return;
                };
                lane.busy += 1;
                job
            };
            let mut download = Download {
                #[cfg(feature = "debug-probes")]
                start_ms: self.clock.elapsed().as_millis(),
                ..Download::default()
            };
            let ok = catch_unwind(AssertUnwindSafe(|| {
                if path.is_file() {
                    touch(&path);
                    true
                } else {
                    self.download(&url, &path, &mut download)
                }
            }))
            .unwrap_or(false);
            let status = download.status;
            let waiters = {
                let mut state = self.state.lock().unwrap();
                if matches!(status, 404 | 410) {
                    let now = Instant::now();
                    state.missing.retain(|_, (expires, _)| *expires > now);
                    state.missing.insert(url, (now + self.missing_ttl, status));
                }
                #[cfg(feature = "debug-probes")]
                if download.attempts > 0 {
                    download.end_ms = self.clock.elapsed().as_millis();
                    if state.stats.downloads.len() == 500 {
                        state.stats.downloads.pop_front();
                    }
                    state.stats.downloads.push_back(download);
                }
                state.pending.remove(&path).unwrap()
            };
            for done in waiters {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    done(ok.then_some(path.as_path()), status)
                }));
            }
            self.state.lock().unwrap().hosts.get_mut(host).unwrap().busy -= 1;
        }
    }

    fn download(&self, url: &str, path: &Path, download: &mut Download) -> bool {
        let mut part_name = path.as_os_str().to_owned();
        part_name.push(".part");
        let part = Partial(PathBuf::from(part_name));
        let deadline = Instant::now() + Duration::from_secs(30);
        for attempt in 1..=3 {
            download.attempts = attempt;
            download.status = 0;
            match self.attempt(url, &part.0, deadline) {
                Ok(bytes) => {
                    download.bytes = bytes;
                    let _disk = self.disk.lock().unwrap();
                    download.ok = fs::rename(&part.0, path).is_ok();
                    return download.ok;
                }
                Err(AttemptError::Retry(status, after)) => {
                    download.status = status;
                    if attempt == 3 {
                        break;
                    }
                    let wait = after.unwrap_or(self.retry_base * attempt).min(IDLE);
                    if wait >= deadline.saturating_duration_since(Instant::now()) {
                        break;
                    }
                    std::thread::sleep(wait);
                }
                Err(AttemptError::Stop(status)) => {
                    download.status = status;
                    break;
                }
            }
        }
        false
    }

    fn connect(&self, host: String, deadline: Instant) -> Option<Connection<'_>> {
        let mut hosts = self.connections.lock().unwrap();
        let lane = hosts.entry(host.clone()).or_default();
        let ticket = lane.next;
        lane.next += 1;
        lane.waiting.push_back(ticket);
        loop {
            let lane = hosts.get_mut(&host).unwrap();
            if Instant::now() >= deadline {
                lane.waiting.retain(|&queued| queued != ticket);
                if lane.waiting.is_empty() && lane.active == 0 {
                    hosts.remove(&host);
                }
                self.connection_ready.notify_all();
                return None;
            }
            if lane.active < 16 && lane.waiting.front() == Some(&ticket) {
                lane.waiting.pop_front();
                lane.active += 1;
                self.connection_ready.notify_all();
                return Some(Connection { store: self, host });
            }
            (hosts, _) = self
                .connection_ready
                .wait_timeout(hosts, deadline.saturating_duration_since(Instant::now()))
                .unwrap();
        }
    }

    fn attempt(&self, url: &str, part: &Path, deadline: Instant) -> Result<u64, AttemptError> {
        // The redirect helper calls this before every hop and drops the previous
        // response first. Keep the final permit alive while streaming its body.
        let connection = RefCell::new(None);
        let mut response = http_redirect::get(Pool::Menus, url, &[], |request| {
            connection.replace(None);
            let host = request.uri_ref().and_then(|uri| uri.host());
            let Some(permit) =
                host.and_then(|host| self.connect(host.to_ascii_lowercase(), deadline))
            else {
                return request.uri("/");
            };
            connection.replace(Some(permit));
            request
                .header("User-Agent", "Bale")
                .config()
                .timeout_global(Some(deadline.saturating_duration_since(Instant::now())))
                .build()
        })
        .map_err(|error| match error {
            // A refused certificate stays refused.
            _ if http::tls_error(&error).is_some() => AttemptError::Stop(0),
            ureq::Error::Io(_) | ureq::Error::Timeout(_) | ureq::Error::HostNotFound => {
                AttemptError::Retry(0, None)
            }
            _ => AttemptError::Stop(0),
        })?;
        let header = |name| response.headers().get(name).and_then(|v| v.to_str().ok());
        let status = response.status().as_u16();
        match status {
            200 => {}
            429 | 500..=599 => {
                let after = header("retry-after").and_then(|value| {
                    let value = value.trim();
                    value
                        .parse::<u64>()
                        .ok()
                        .or_else(|| {
                            http::http_date(value).map(|at| at.saturating_sub(http::unix_now()))
                        })
                        .map(Duration::from_secs)
                });
                return Err(AttemptError::Retry(status, after));
            }
            _ => return Err(AttemptError::Stop(status)),
        }
        if header("content-type").is_some_and(|value| {
            let kind = value
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            kind.starts_with("text/") || kind == "application/json"
        }) || header("content-length")
            .and_then(|value| value.parse::<u64>().ok())
            .is_some_and(|size| size > self.body_limit)
        {
            return Err(AttemptError::Stop(0));
        }
        let mut file = {
            let _disk = self.disk.lock().unwrap();
            File::create(part).map_err(|_| AttemptError::Stop(0))?
        };
        let mut body = response.body_mut().as_reader();
        let mut buffer = [0; 16384];
        let mut total = 0;
        loop {
            let count = body
                .read(&mut buffer)
                .map_err(|_| AttemptError::Retry(0, None))?;
            if count == 0 {
                break;
            }
            total += count as u64;
            if total > self.body_limit {
                return Err(AttemptError::Stop(0));
            }
            file.write_all(&buffer[..count])
                .map_err(|_| AttemptError::Stop(0))?;
        }
        if total == 0 {
            return Err(AttemptError::Stop(0));
        }
        Ok(total)
    }

    pub(crate) fn trim(self: &Arc<Self>) {
        let mut state = self.state.lock().unwrap();
        state.trim = true;
        self.maintain(&mut state);
    }

    fn maintain(self: &Arc<Self>, state: &mut State) {
        if state.maintaining {
            return;
        }
        let store = self.clone();
        state.maintaining = std::thread::Builder::new()
            .spawn(move || {
                loop {
                    let (touches, trim) = {
                        let mut state = store.state.lock().unwrap();
                        if state.touches.is_empty() && !state.trim {
                            state.maintaining = false;
                            return;
                        }
                        (
                            std::mem::take(&mut state.touches),
                            std::mem::take(&mut state.trim),
                        )
                    };
                    let _disk = store.disk.lock().unwrap();
                    for path in touches {
                        touch(&path);
                    }
                    if trim {
                        store.clean(false, 512 * MIB, 400 * MIB);
                    }
                }
            })
            .is_ok();
    }

    fn clean(&self, clear: bool, limit: u64, target: u64) {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return;
        };
        let pending: HashSet<_> = self.state.lock().unwrap().pending.keys().cloned().collect();
        let mut files = Vec::new();
        let mut total = 0u64;
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            match path.extension().and_then(|ext| ext.to_str()) {
                Some("part") => {
                    let removed = !pending.contains(&path.with_extension(""))
                        && (clear || age(modified) > Duration::from_secs(3600))
                        && fs::remove_file(path).is_ok();
                    if !removed {
                        total = total.saturating_add(meta.len());
                    }
                }
                None => {
                    let _ = fs::remove_file(path);
                }
                _ if clear => {
                    let _ = fs::remove_file(path);
                }
                _ => {
                    total = total.saturating_add(meta.len());
                    files.push((modified, meta.len(), path));
                }
            }
        }
        if total > limit {
            files.sort_unstable();
            for (_, size, path) in files {
                if fs::remove_file(path).is_ok() {
                    total -= size;
                }
                if total <= target {
                    break;
                }
            }
        }
    }

    #[cfg(feature = "debug-probes")]
    pub(crate) fn stats(&self) -> String {
        let mut stats = self.state.lock().unwrap().stats.clone();
        stats.now_ms = self.clock.elapsed().as_millis();
        serde_json::to_string(&stats).unwrap()
    }

    #[cfg(feature = "debug-probes")]
    pub(crate) fn clear(&self) {
        let _disk = self.disk.lock().unwrap();
        self.clean(true, 0, 0);
        let mut state = self.state.lock().unwrap();
        state.stats = Stats::default();
        state.missing.clear();
    }
}

fn age(time: SystemTime) -> Duration {
    time.elapsed().unwrap_or_default()
}

fn touch(path: &Path) {
    if let Ok(file) = fs::OpenOptions::new().write(true).open(path)
        && let Ok(modified) = file.metadata().and_then(|meta| meta.modified())
        && age(modified) > DAY
    {
        let _ = file.set_modified(SystemTime::now());
    }
}

#[derive(Default)]
struct Connections {
    next: u64,
    active: usize,
    waiting: VecDeque<u64>,
}

struct Connection<'a> {
    store: &'a Store,
    host: String,
}

impl Drop for Connection<'_> {
    fn drop(&mut self) {
        let mut hosts = self.store.connections.lock().unwrap();
        let lane = hosts.get_mut(&self.host).unwrap();
        lane.active -= 1;
        if lane.active == 0 && lane.waiting.is_empty() {
            hosts.remove(&self.host);
        }
        self.store.connection_ready.notify_all();
    }
}

enum AttemptError {
    Stop(u16),
    Retry(u16, Option<Duration>),
}

struct Partial(PathBuf);

impl Drop for Partial {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests;
