//! The debug HTTP server (feature `debug-server`): one request at a time on its own thread, with the work posted to
//! the UI thread. For a console on a trusted network; it has no sign-in.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use bale_ui::input::Action;
use bale_ui::log;
use bale_ui::win::UiThread;
use bale_ui::win::home;
use serde_json::{Value, json};
use windows::System::MemoryManager;

const PORT: u16 = 8791;
/// A held key as the system sends it: a delay, then repeats.
const REPEAT_DELAY: Duration = Duration::from_millis(500);
const REPEAT: Duration = Duration::from_millis(33);
const LONGEST_HOLD: u64 = 60_000;

pub fn start(ui: UiThread) {
    let started = thread::Builder::new()
        .name("debug server".to_owned())
        .spawn(move || match TcpListener::bind(("0.0.0.0", PORT)) {
            Ok(listener) => {
                log::write(&format!("debug server on port {PORT}"));
                for stream in listener.incoming().flatten() {
                    if let Err(error) = serve(&stream, &ui) {
                        log::write(&format!("debug server: {error}"));
                    }
                }
            }
            Err(error) => log::write(&format!("no debug server: {error}")),
        });
    if let Err(error) = started {
        log::write(&format!("no debug server: {error}"));
    }
}

fn serve(mut stream: &TcpStream, ui: &UiThread) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut lines = BufReader::new(stream.take(16 * 1024)).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    // Read to the end of the headers, or closing the socket would reset the reply.
    for line in lines {
        if line?.is_empty() {
            break;
        }
    }
    let target = request.split(' ').nth(1).unwrap_or_default();
    let (status, kind, body) = match answer(target, ui) {
        Ok(Reply::Json(value)) => ("200 OK", "application/json", value.to_string()),
        Ok(Reply::Text(text)) => ("200 OK", "text/plain; charset=utf-8", text),
        Err((status, error)) => (
            status,
            "application/json",
            json!({ "error": error }).to_string(),
        ),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

enum Reply {
    Json(Value),
    Text(String),
}

type Failure = (&'static str, &'static str);

const BAD_REQUEST: &str = "400 Bad Request";
const UNAVAILABLE: Failure = (
    "503 Service Unavailable",
    "no page, or the UI thread did not answer (see /log)",
);

fn answer(target: &str, ui: &UiThread) -> Result<Reply, Failure> {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let parameter = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value)
    };
    let named_key = || {
        parameter("name").and_then(Action::key_named).ok_or((
            BAD_REQUEST,
            "name must be up, down, left, right, enter or escape",
        ))
    };
    Ok(Reply::Json(match path {
        "/where" => ask(ui, place)??,
        "/key" => {
            let key = named_key()?;
            ask(ui, move || {
                crate::app::key(key, false);
                place()
            })??
        }
        "/hold" => {
            let key = named_key()?;
            let ms = parameter("ms")
                .and_then(|ms| ms.parse().ok())
                .filter(|ms| *ms <= LONGEST_HOLD)
                .ok_or((BAD_REQUEST, "ms must be a number up to 60000"))?;
            hold(ui, key, Duration::from_millis(ms));
            ask(ui, place)??
        }
        "/mem" => ask(ui, memory)??,
        "/stats" => ask(ui, stats)??,
        // As if the graphics device had been lost.
        "/rebuild" => {
            ask(ui, || {
                home::with("rebuild", home::HomeView::rebuild).ok_or(UNAVAILABLE)
            })??;
            json!({ "rebuilt": true })
        }
        "/log" => return Ok(Reply::Text(log::lines().join("\n") + "\n")),
        _ => {
            return Err((
                "404 Not Found",
                "try /where /key /hold /mem /stats /rebuild /log",
            ));
        }
    }))
}

/// Runs `work` on the UI thread and waits for what it returns.
fn ask<R: Send + 'static>(
    ui: &UiThread,
    work: impl FnOnce() -> R + Send + 'static,
) -> Result<R, Failure> {
    let (send, receive) = mpsc::channel();
    ui.post(move || {
        // The asker may have given up.
        let _ = send.send(work());
    });
    receive
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| UNAVAILABLE)
}

/// Presses a key and repeats it as a held one, at the rate the system sends (the app paces the moves itself).
fn hold(ui: &UiThread, key: i32, length: Duration) {
    let started = Instant::now();
    let press = |repeat| {
        ui.post(move || {
            crate::app::key(key, repeat);
        });
    };
    press(false);
    let mut next = REPEAT_DELAY;
    while next < length {
        thread::sleep(next.saturating_sub(started.elapsed()));
        press(true);
        next += REPEAT;
    }
    thread::sleep(length.saturating_sub(started.elapsed()));
}

fn place() -> Result<Value, Failure> {
    let at = home::with("where", |view| Ok(view.place())).ok_or(UNAVAILABLE)?;
    Ok(json!({
        "zone": format!("{:?}", at.zone),
        "row": at.row,
        "column": at.column,
        "tab": at.tab,
        "title": at.title,
        "rail_offset_epx": at.rail_offset,
        "page_offset_epx": at.page_offset,
        "pending_pictures": at.pending,
        "realised_rows": at.realised_rows,
        "realised_cards": at.realised_cards,
    }))
}

fn memory() -> Result<Value, Failure> {
    let (gpu, surfaces) =
        home::with("memory", |view| Ok((view.gpu_memory()?, view.memory()))).ok_or(UNAVAILABLE)?;
    Ok(json!({
        "app_bytes": MemoryManager::AppMemoryUsage().ok(),
        "app_limit_bytes": MemoryManager::AppMemoryUsageLimit().ok(),
        "gpu_bytes": gpu.usage,
        "gpu_budget_bytes": gpu.budget,
        "surface_bytes": surfaces.surface_bytes,
    }))
}

fn stats() -> Result<Value, Failure> {
    let (startup, surfaces) =
        home::with("stats", |view| Ok((view.startup(), view.memory()))).ok_or(UNAVAILABLE)?;
    let mut times = crate::app::key_times();
    times.sort_by(f32::total_cmp);
    let at = |share: f32| times.get(((times.len().max(1) - 1) as f32 * share).round() as usize);
    Ok(json!({
        "startup_ms": {
            "first_commit": startup.first_commit,
            "all_visible_pictures": startup.all_pictures,
        },
        "key_ui_thread_ms": {
            "count": times.len(),
            "p50": at(0.5),
            "p95": at(0.95),
            "max": at(1.0),
        },
        "surfaces": surfaces.surfaces,
        "surface_bytes": surfaces.surface_bytes,
    }))
}
