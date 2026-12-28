//! The debug HTTP server (feature `debug-server`): one request at a time on its own thread, with the work posted to
//! the UI thread. For a console on a trusted network; it has no sign-in.

use std::borrow::Cow;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use bale_ui::input::Action;
use bale_ui::log;
use bale_ui::win::UiThread;
use bale_ui::win::{entry, home, narrator};
use serde_json::{Value, json};
use windows::System::MemoryManager;

use crate::ffmpeginteropx_bindings::VideoDecoderMode;
use crate::film::{self, system};

const PORT: u16 = 8792; // 8791 is the FerroUI sample app's.
/// A held key as the system sends it: a delay, then repeats.
const REPEAT_DELAY: Duration = Duration::from_millis(500);
const REPEAT: Duration = Duration::from_millis(33);
const LONGEST_HOLD: u64 = 60_000;
const SERVER_ERROR: &str = "500 Internal Server Error";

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

type Failure = (&'static str, Cow<'static, str>);

const BAD_REQUEST: &str = "400 Bad Request";
const UNAVAILABLE: Failure = (
    "503 Service Unavailable",
    Cow::Borrowed("no page, or the UI thread did not answer (see /log)"),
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
            "name must be up, down, left, right, enter or escape".into(),
        ))
    };
    let length = || {
        parameter("ms")
            .and_then(|ms| ms.parse().ok())
            .filter(|ms| *ms <= LONGEST_HOLD)
            .map(Duration::from_millis)
            .ok_or((BAD_REQUEST, "ms must be a number up to 60000".into()))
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
            hold(ui, key, length()?);
            ask(ui, place)??
        }
        "/smooth" => {
            let (key, ms) = (named_key()?, length()?);
            smooth(ui, key, ms)?
        }
        "/text" => {
            let text = parameter("value").and_then(decode).ok_or((
                BAD_REQUEST,
                "value must be UTF-8 text, percent-encoded".into(),
            ))?;
            ask(ui, move || {
                if !entry::type_text(&text) {
                    return Err((BAD_REQUEST, "no text field has focus, or it is full".into()));
                }
                home::with("text", home::HomeView::show_fields);
                place()
            })??
        }
        "/uia" => {
            let on_ui = ui.clone();
            ask(ui, move || accessible(&on_ui))??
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
        path if path.starts_with("/film") || path.starts_with("/system") => {
            film_or_system(path, query, ui).map_err(|error| (SERVER_ERROR, error.into()))?
        }
        "/log" => return Ok(Reply::Text(log::lines().join("\n") + "\n")),
        _ => {
            return Err((
                "404 Not Found",
                "see README.md, or try /where /mem /film-state /log".into(),
            ));
        }
    }))
}

/// Step 0 of docs/rust-app-plan.md: a film without XAML, and what a player needs of the system.
fn film_or_system(path: &str, query: &str, ui: &UiThread) -> Result<Value, String> {
    let pairs: Vec<(&str, String)> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .filter_map(|(name, value)| Some((name, decode(value)?)))
        .collect();
    let text = |name: &str| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    };
    let number = |name: &str| text(name).and_then(|value| value.parse::<f64>().ok());
    match path {
        "/film" => {
            let request = film_request(&pairs, &text, &number)?;
            let opened = film::open(ui, &request)?;
            film::ask(ui, || system::take_media_buttons("A test film"))?;
            film::play(true)?;
            Ok(opened)
        }
        "/film-state" => film::state(),
        "/film-mark" => film::mark(),
        "/film-play" | "/film-pause" => {
            let on = path == "/film-play";
            film::ask(ui, move || system::show_playing(on))?;
            film::play(on)
        }
        "/film-seek" => film::seek(number("to").ok_or("to must be seconds")?),
        "/film-close" => {
            film::ask(ui, system::release_media_buttons)?;
            film::close(ui)
        }
        "/system-display" => film::ask(ui, system::display),
        "/system-display-to" => system::switch_display(ui, number("hz"), text("hdr") == Some("1")),
        "/system-key" => {
            system::inject_key(number("vk").ok_or("vk must be a key's number")? as u16)
                .map_err(|error| error.to_string())?;
            Ok(json!({ "sent": true }))
        }
        "/system-vault" => system::try_vault().map_err(|error| error.to_string()),
        _ => Err("no such request (README.md)".to_owned()),
    }
}

/// `url` is needed; `opt=name:value` may come several times and is one of the FFmpeg wrapper's options.
fn film_request<'a>(
    pairs: &[(&str, String)],
    text: &impl Fn(&str) -> Option<&'a str>,
    number: &impl Fn(&str) -> Option<f64>,
) -> Result<film::Request, String> {
    Ok(film::Request {
        url: text("url").ok_or("url is missing")?.to_owned(),
        start: number("start").unwrap_or(0.0),
        decoder: match text("decoder") {
            None | Some("auto") => VideoDecoderMode::Automatic,
            Some("system") => VideoDecoderMode::ForceSystemDecoder,
            Some("software") => VideoDecoderMode::ForceFFmpegSoftwareDecoder,
            Some(_) => return Err("decoder must be auto, system or software".to_owned()),
        },
        fast_seek: text("decoder") == Some("software"),
        options: pairs
            .iter()
            .filter(|(name, _)| *name == "opt")
            .filter_map(|(_, value)| value.split_once(':'))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect(),
        buffer_ms: number("buffer").map(|ms| ms as i64),
        target: number("target").unwrap_or(0.0) as u32,
        subtitles: text("sub") == Some("1"),
        controls: text("controls") == Some("1"),
    })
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

/// Holds a key and watches the UI thread meanwhile: the time between the commits it hands the compositor, and how
/// long it keeps urgent work waiting. The frames themselves are drawn by the system compositor, which an app cannot
/// time.
fn smooth(ui: &UiThread, key: i32, length: Duration) -> Result<Value, Failure> {
    ask(ui, || {
        home::with("commit times", home::HomeView::start_commit_times).ok_or(UNAVAILABLE)
    })??;
    let until = Instant::now() + length;
    let waits = thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            let mut waits = Vec::new();
            while Instant::now() < until {
                let (send, receive) = mpsc::channel();
                let asked = Instant::now();
                ui.post_urgent(move || {
                    let _ = send.send(asked.elapsed());
                });
                match receive.recv_timeout(Duration::from_secs(5)) {
                    Ok(wait) => waits.push(wait.as_secs_f32() * 1000.0),
                    Err(_) => break,
                }
                thread::sleep(Duration::from_millis(2));
            }
            waits
        });
        hold(ui, key, length);
        watcher.join().unwrap_or_default()
    });
    let commits = ask(ui, || {
        home::with("commit times", |view| Ok(view.commit_times())).ok_or(UNAVAILABLE)
    })??;
    Ok(json!({
        "ui_thread_busy_ms": spread(waits),
        "commit_interval_ms": spread(commits),
        "where": ask(ui, place)??,
    }))
}

fn spread(mut times: Vec<f32>) -> Value {
    times.sort_by(f32::total_cmp);
    let at = |share: f32| times.get(((times.len().max(1) - 1) as f32 * share).round() as usize);
    json!({ "count": times.len(), "p50": at(0.5), "p95": at(0.95), "max": at(1.0) })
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
        "search": at.fields.map(search),
    }))
}

/// The Search page's fields; of the password, only its length.
fn search(fields: Vec<entry::Shown>) -> Value {
    let (keyboard, covered) = entry::keyboard();
    let active = fields.iter().find(|field| field.focused);
    let text = fields
        .iter()
        .find(|field| !field.password)
        .map(|field| field.text.as_str());
    let password_length = fields
        .iter()
        .find(|field| field.password)
        .map(|field| field.length);
    json!({
        "field": active.map(|field| if field.password { "password" } else { "search" }),
        "text": text,
        "password_length": password_length,
        "selection": active.map(|field| [field.selection.start, field.selection.end]),
        "composition": active.and_then(|field| field.composition.as_ref()).map(|c| [c.start, c.end]),
        "keyboard_visible": keyboard,
        "keyboard_covers": [covered.X, covered.Y, covered.Width, covered.Height],
    })
}

/// The page as its UI Automation provider tells it.
fn accessible(ui: &UiThread) -> Result<Value, Failure> {
    let (seen, stale) = narrator::dump(ui, home::NARRATOR).map_err(|error| {
        log::write(&format!("the provider failed: {error}"));
        UNAVAILABLE
    })?;
    let elements: Vec<Value> = seen
        .into_iter()
        .map(|at| {
            let mut element = json!({
                "depth": at.depth,
                "type": match at.control_type {
                    50000 => "button".to_owned(),
                    50004 => "edit".to_owned(),
                    50007 => "list item".to_owned(),
                    50008 => "list".to_owned(),
                    50021 => "tool bar".to_owned(),
                    50033 => "pane".to_owned(),
                    other => other.to_string(),
                },
                "name": at.name,
                "box": at.frame,
            });
            for (key, yes) in [
                ("focused", at.focused),
                ("focusable", at.focusable),
                ("password", at.password),
                ("invokable", at.invokable),
            ] {
                if yes {
                    element[key] = true.into();
                }
            }
            match at.value {
                Some(Ok(value)) => element["value"] = value.into(),
                Some(Err(error)) => element["value_error"] = error.into(),
                None => {}
            }
            element
        })
        .collect();
    Ok(json!({
        "elements": elements,
        // Should be 0x80040201, element not available.
        "answer_for_a_gone_element": format!("{stale:#010x}"),
    }))
}

/// A percent-encoded query value.
fn decode(value: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = value.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'+' => b' ',
            b'%' => {
                let mut digit = || char::from(rest.next()?).to_digit(16);
                (digit()? * 16 + digit()?) as u8
            }
            other => other,
        });
    }
    String::from_utf8(bytes).ok()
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
    Ok(json!({
        "process_created_unix_ms": bale_ui::win::process_created_unix_ms(),
        "startup_ms": {
            "main": crate::app::main_ms(),
            "page_built": startup.page_built,
            "first_commit": startup.first_commit,
            "pictures_uploaded": startup.pictures_uploaded,
            "all_visible_pictures": startup.all_pictures,
        },
        "key_ui_thread_ms": spread(crate::app::key_times()),
        "surfaces": surfaces.surfaces,
        "surface_bytes": surfaces.surface_bytes,
    }))
}
