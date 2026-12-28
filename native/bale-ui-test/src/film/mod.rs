//! Step 0 of docs/rust-app-plan.md: a film shown without XAML. Bale's own reader, FFmpegInteropX and media engine play it;
//! the system compositor shows the engine's swap chain and the subtitle layer's (stage.rs). Only for measuring: the app has
//! no way to a film but the debug server.

mod libraries;
pub mod stage;
pub mod system;

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bale_ui::log;
use bale_ui::win::UiThread;
use serde_json::{Value, json};
use windows::Foundation::TimeSpan;
use windows::Media::Core::MediaStreamSource;
use windows::Media::Playback::MediaPlaybackItem;
use windows::Storage::Streams::IRandomAccessStream;
use windows_core::{HSTRING, IUnknown, Interface};

use crate::ffmpeginteropx_bindings::{
    FFmpegInteropLogging, FFmpegMediaSource, ILogProvider, ILogProvider_Impl, LogLevel,
    MediaSourceConfig, VideoDecoderMode,
};
use libraries::{Gpu, Reader, SessionState, SubtitleStats};
use stage::SubtitlePanel;

type Failed = String;

/// The interfaces this app was written against (native/bale-gpu/src/lib.rs and subs/mod.rs).
const ENGINE_ABI: u32 = 18;
const SUBTITLE_ABI: u32 = 5;
/// As often as Bale's player looks (native/bale-native/src/film/running.rs).
const POLL: Duration = Duration::from_millis(100);
/// A film that plays but stands still for longer has stopped where a viewer sees it.
const STALL: Duration = Duration::from_millis(250);

/// What to play, and how: Bale's settings for the film's kind (native/bale-core/src/film_opening), given by name.
pub struct Request {
    pub url: String,
    pub start: f64,
    pub decoder: VideoDecoderMode,
    pub fast_seek: bool,
    pub options: Vec<(String, String)>,
    pub buffer_ms: Option<i64>,
    /// The engine's picture: 0 is 8 bits a colour, 2 is 10.
    pub target: u32,
    pub subtitles: bool,
    pub controls: bool,
}

struct Film {
    parts: Arc<Parts>,
    stop: Arc<AtomicBool>,
    watcher: Option<JoinHandle<()>>,
    watch: Arc<Mutex<Watch>>,
    reader: Handle,
    media: FFmpegMediaSource,
    // The stream source lives as long as the item does.
    _item: MediaPlaybackItem,
    _source: MediaStreamSource,
    report: String,
    opened_ms: f64,
}

/// The engine session and the subtitle layer, both 0 once closed. Their calls may come from any thread, one at a time.
struct Parts {
    gpu: &'static Gpu,
    session: Mutex<Handle>,
    subtitles: Mutex<Handle>,
}

#[derive(Clone, Copy)]
struct Handle(*mut c_void);
// SAFETY: the libraries' functions may be called from any thread; `Parts` and `Film` see to the order.
unsafe impl Send for Handle {}

/// How the film runs since `mark`.
#[derive(Default)]
struct Watch {
    since: Option<(Instant, SessionState)>,
    last: SessionState,
    first_picture_ms: Option<f64>,
    /// When the position last moved, while playing.
    moved: Option<Instant>,
    stalls: u32,
    longest_stall_ms: f64,
}

static FILM: Mutex<Option<Film>> = Mutex::new(None);

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed(step: &str) -> impl Fn(windows_core::Error) -> Failed {
    move |error| format!("{step}: {error}")
}

fn check(step: &str, answer: i32) -> Result<(), Failed> {
    if answer < 0 {
        return Err(format!("{step}: 0x{answer:08X}"));
    }
    Ok(())
}

/// Runs `work` on the UI thread and waits for its answer. Not from the UI thread.
pub fn ask<R: Send + 'static>(
    ui: &UiThread,
    work: impl FnOnce() -> windows_core::Result<R> + Send + 'static,
) -> Result<R, Failed> {
    let (send, receive) = mpsc::channel();
    ui.post(move || {
        let _ = send.send(work());
    });
    receive
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| "the UI thread did not answer".to_owned())?
        .map_err(|error| error.to_string())
}

/// Opens and plays a film; the answer says how that went. Not on the UI thread.
pub fn open(ui: &UiThread, request: &Request) -> Result<Value, Failed> {
    close(ui)?;
    let started = Instant::now();
    let gpu = Gpu::get()?;
    // SAFETY: plain calls.
    let versions = unsafe { ((gpu.bale_gpu_abi_version)(), (gpu.bale_sub_abi_version)()) };
    if versions != (ENGINE_ABI, SUBTITLE_ABI) {
        return Err(format!("another interface: {versions:?}"));
    }
    let controls = request.controls;
    let (width, height) = ask(ui, move || {
        stage::open(controls)?;
        stage::size()
    })?;
    let opened = open_parts(ui, gpu, request, (width, height), started);
    match opened {
        Ok(film) => {
            let answer = json!({ "opened_ms": film.opened_ms, "report": film.report });
            *lock(&FILM) = Some(film);
            Ok(answer)
        }
        Err(error) => {
            log::write(&format!("film: {error}"));
            ask(ui, stage::close)?;
            Err(error)
        }
    }
}

fn open_parts(
    ui: &UiThread,
    gpu: &'static Gpu,
    request: &Request,
    size: (u32, u32),
    started: Instant,
) -> Result<Film, Failed> {
    let (reader, stream) = open_reader(&request.url, request.start)?;
    let parts = Arc::new(Parts {
        gpu,
        session: Mutex::new(Handle(std::ptr::null_mut())),
        subtitles: Mutex::new(Handle(std::ptr::null_mut())),
    });
    let opened = (|| {
        let (media, item, source) = open_source(&stream, request)?;
        if request.subtitles {
            open_subtitles(ui, &parts, size)?;
        }
        let report = open_engine(ui, &parts, &source, size, request.target)?;
        Ok((media, item, source, report))
    })();
    let (media, item, source, report) = match opened {
        Ok(opened) => opened,
        Err(error) => {
            parts.close();
            close_reader(reader);
            return Err(error);
        }
    };
    let watch = Arc::new(Mutex::new(Watch::default()));
    let stop = Arc::new(AtomicBool::new(false));
    let watcher = {
        let (parts, watch, stop, ui) = (
            Arc::clone(&parts),
            Arc::clone(&watch),
            Arc::clone(&stop),
            ui.clone(),
        );
        let controls = request.controls;
        thread::Builder::new()
            .name("film".to_owned())
            .spawn(move || {
                let mut rounds = 0_u32;
                while !stop.load(Ordering::Acquire) {
                    let state = parts.state();
                    lock(&watch).look(state, started);
                    parts.tell_subtitles(&state);
                    // The controls' clock changes once a second.
                    if controls && rounds.is_multiple_of(5) {
                        ui.post(move || {
                            let _ =
                                stage::progress(state.position, state.duration, state.playing());
                        });
                    }
                    rounds = rounds.wrapping_add(1);
                    thread::sleep(POLL);
                }
            })
            .map_err(|error| error.to_string())?
    };
    Ok(Film {
        parts,
        stop,
        watcher: Some(watcher),
        watch,
        reader,
        media,
        _item: item,
        _source: source,
        report,
        opened_ms: milliseconds(started.elapsed()),
    })
}

fn open_reader(url: &str, start: f64) -> Result<(Handle, IRandomAccessStream), Failed> {
    let reader = Reader::get()?;
    let headers = b"[]";
    let (mut handle, mut length, mut ranges) = (std::ptr::null_mut(), 0, 0);
    // SAFETY: readable text of the given lengths and writable places for the answers.
    let answer = unsafe {
        (reader.bale_core_range_open)(
            url.as_ptr(),
            url.len(),
            headers.as_ptr(),
            headers.len(),
            0,
            start,
            0.0,
            &mut handle,
            &mut length,
            &mut ranges,
        )
    };
    if answer != 0 {
        return Err(format!("the film's server: error {answer}"));
    }
    log::write(&format!("film: {length} bytes, ranges {ranges}"));
    // SAFETY: a live reader; the answer is null or an IRandomAccessStream with a reference of its own.
    let stream = unsafe {
        let stream = (reader.bale_core_range_winrt)(handle);
        (!stream.is_null()).then(|| IRandomAccessStream::from_raw(stream))
    };
    match stream {
        Some(stream) => Ok((Handle(handle), stream)),
        None => {
            close_reader(Handle(handle));
            Err("no stream over the reader".to_owned())
        }
    }
}

fn close_reader(handle: Handle) {
    if let Ok(reader) = Reader::get() {
        // SAFETY: the reader's own handle, given up here; the stream over it has a reference of its own.
        unsafe {
            (reader.bale_core_range_close)(handle.0);
            (reader.bale_core_range_destroy)(handle.0);
        }
    }
}

fn open_source(
    stream: &IRandomAccessStream,
    request: &Request,
) -> Result<(FFmpegMediaSource, MediaPlaybackItem, MediaStreamSource), Failed> {
    watch_log().map_err(failed("FFmpeg's log"))?;
    let config = configuration(request).map_err(failed("settings"))?;
    let media = FFmpegMediaSource::CreateFromStreamAsync(stream, &config)
        .and_then(|opening| opening.join())
        .map_err(failed("FFmpeg"))?;
    let made = (|| {
        // The stream source is there once the item is.
        let item = media.CreateMediaPlaybackItem()?;
        let source = media.GetMediaStreamSource()?;
        if let Some(ms) = request.buffer_ms {
            source.SetBufferTime(TimeSpan {
                Duration: ms * 10_000,
            })?;
        }
        Ok((item, source))
    })();
    match made {
        Ok((item, source)) => Ok((media, item, source)),
        Err(error) => {
            let _ = media.Close();
            Err(failed("the stream source")(error))
        }
    }
}

/// The settings every film of Bale's has, and then the request's own.
fn configuration(request: &Request) -> windows_core::Result<MediaSourceConfig> {
    let config = MediaSourceConfig::new()?;
    config.General()?.SetFastSeek(request.fast_seek)?;
    config.Video()?.SetVideoDecoderMode(request.decoder)?;
    config.Audio()?.SetSystemDecoderAAC(true)?;
    config.Audio()?.SetSystemDecoderMP3(true)?;
    let options = config.FFmpegOptions()?;
    let set = |name: &str, value: &str| {
        let value: IUnknown =
            windows::Foundation::PropertyValue::CreateString(&HSTRING::from(value))?.cast()?;
        options.Insert(
            &HSTRING::from(name),
            &value.cast::<windows_core::IInspectable>()?,
        )
    };
    for (name, value) in [
        ("rw_timeout", "10000000"),
        ("bale_system_decoder_dolby", "0"),
        ("bale_dolby_level_match", "1"),
        ("bale_audio_switch_in_place", "1"),
        ("bale_dolby_uniform_type", "3"),
        ("bale_pcm_uniform_type", "1"),
        ("bale_truehd_decoder", "1"),
        ("bale_flac_decoder", "1"),
        ("bale_fast_seek_without_session", "1"),
    ] {
        set(name, value)?;
    }
    if request.start > 0.0 {
        // As PlaybackStartWindow: any keyframe from 5 s before to 3 s after, or for software video any before.
        let ms = |seconds: f64| format!("{:.0}", seconds * 1000.0);
        let from = if request.fast_seek {
            0.001
        } else {
            (request.start - 5.0).max(0.001)
        };
        set("bale_start_ms", &ms(request.start))?;
        set("bale_start_from_ms", &ms(from))?;
        set("bale_start_to_ms", &ms(request.start + 3.0))?;
    }
    for (name, value) in &request.options {
        set(name, value)?;
    }
    Ok(config)
}

struct Attaching {
    ui: UiThread,
}

/// The engine's callback, on the thread that opens it.
unsafe extern "C" fn attach(context: *mut c_void, handle: isize) -> i32 {
    // SAFETY: `open_engine`'s own value, alive for the whole call.
    let attaching = unsafe { &*context.cast::<Attaching>() };
    match ask(&attaching.ui, move || stage::show_video(handle)) {
        Ok(()) => 0,
        Err(error) => {
            log::write(&format!("film: the picture's surface: {error}"));
            0x8000_4005_u32 as i32
        }
    }
}

fn open_engine(
    ui: &UiThread,
    parts: &Parts,
    source: &MediaStreamSource,
    (width, height): (u32, u32),
    target: u32,
) -> Result<String, Failed> {
    let attaching = Attaching { ui: ui.clone() };
    let mut session = std::ptr::null_mut();
    let mut report = vec![0_u8; 16 * 1024];
    // SAFETY: a live source, a callback and its context that outlive the call, and writable places for the answers.
    let written = unsafe {
        (parts.gpu.bale_gpu_engine_session_open_target)(
            std::ptr::null(),
            0,
            source.as_raw(),
            std::ptr::null(),
            0,
            width,
            height,
            Some(attach),
            (&raw const attaching).cast_mut().cast(),
            0.0,
            0,
            0,
            target,
            std::ptr::null(),
            &mut session,
            report.as_mut_ptr(),
            report.len() as u32,
        )
    };
    report.truncate((written as usize).min(report.len()));
    let report = String::from_utf8_lossy(&report).into_owned();
    for line in report.lines() {
        log::write(&format!("engine: {line}"));
    }
    if session.is_null() {
        return Err(format!("the engine did not open: {report}"));
    }
    *lock(&parts.session) = Handle(session);
    Ok(report)
}

fn open_subtitles(
    ui: &UiThread,
    parts: &Arc<Parts>,
    (width, height): (u32, u32),
) -> Result<(), Failed> {
    let gpu = parts.gpu;
    let overlay = ask(ui, move || {
        let panel: stage::ISwapChainPanelNative = SubtitlePanel.into();
        let mut overlay = std::ptr::null_mut();
        // SAFETY: a live panel, which the layer keeps its own reference to, and a writable place for the answer.
        let answer =
            unsafe { (gpu.bale_sub_overlay_create)(panel.as_raw(), width, height, &mut overlay) };
        windows_core::HRESULT(answer).ok()?;
        Ok(Handle(overlay))
    })?;
    *lock(&parts.subtitles) = overlay;
    let text = sample_subtitles();
    // SAFETY: the live layer; the text is readable for its length, and a style and a font's name may be missing.
    unsafe {
        check(
            "the subtitles' place",
            (gpu.bale_sub_overlay_set_layout)(
                overlay.0,
                width,
                height,
                1.0,
                1.0,
                0.0,
                0.0,
                width as f32,
                height as f32,
            ),
        )?;
        check(
            "the subtitles",
            (gpu.bale_sub_overlay_load_text_styled)(
                overlay.0,
                0,
                text.as_ptr(),
                text.len(),
                std::ptr::null_mut(),
                std::ptr::null(),
                0,
            ),
        )
    }
}

/// Two hours of styled lines: one a second, every other one moving, so that the layer draws anew all the time.
fn sample_subtitles() -> String {
    let mut text = String::from(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\n\n[V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, \
         Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, \
         MarginR, MarginV, Encoding\n\
         Style: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,3,1,2,40,40,60,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
    );
    for second in 0..7200_u32 {
        let clock = |at: u32| format!("{}:{:02}:{:02}.00", at / 3600, at / 60 % 60, at % 60);
        let moving = if second % 2 == 1 {
            "{\\an8\\move(600,120,1320,120)}"
        } else {
            ""
        };
        text.push_str(&format!(
            "Dialogue: 0,{},{},Default,,0,0,0,,{moving}Second {second} of the film\n",
            clock(second),
            clock(second + 1),
        ));
    }
    text
}

impl Parts {
    fn state(&self) -> SessionState {
        let session = lock(&self.session);
        let mut state = SessionState::default();
        if !session.0.is_null() {
            // SAFETY: a live session (it closes under this lock) and a writable place for the answer.
            unsafe { (self.gpu.bale_gpu_engine_session_state)(session.0, &mut state) };
        }
        state
    }

    fn tell_subtitles(&self, state: &SessionState) {
        let subtitles = lock(&self.subtitles);
        if !subtitles.0.is_null() {
            let ms = (state.position * 1000.0) as i64;
            // SAFETY: a live layer (it closes under this lock).
            unsafe {
                (self.gpu.bale_sub_overlay_set_clock)(
                    subtitles.0,
                    ms,
                    1.0,
                    u32::from(state.playing()),
                )
            };
        }
    }

    fn call(&self, step: &str, work: impl FnOnce(&Gpu, *mut c_void) -> i32) -> Result<(), Failed> {
        let session = lock(&self.session);
        if session.0.is_null() {
            return Err("no film".to_owned());
        }
        check(step, work(self.gpu, session.0))
    }

    fn close(&self) {
        let session = std::mem::replace(&mut *lock(&self.session), Handle(std::ptr::null_mut()));
        let subtitles =
            std::mem::replace(&mut *lock(&self.subtitles), Handle(std::ptr::null_mut()));
        // SAFETY: both were taken out above, so nothing else uses them any more.
        unsafe {
            if !session.0.is_null() {
                (self.gpu.bale_gpu_engine_session_close)(session.0, std::ptr::null_mut(), 0);
            }
            if !subtitles.0.is_null() {
                (self.gpu.bale_sub_overlay_destroy)(subtitles.0);
            }
        }
    }
}

impl SessionState {
    fn playing(&self) -> bool {
        self.flags & 0b1111 == 0 && self.ready_state >= 3
    }
}

impl Watch {
    fn look(&mut self, state: SessionState, started: Instant) {
        let now = Instant::now();
        if state.frames_rendered > 0 && self.first_picture_ms.is_none() {
            self.first_picture_ms = Some(milliseconds(started.elapsed()));
        }
        // Waiting for data counts: that is what a viewer sees as a stop. Paused, ended and seeking do not.
        let should_move = state.flags & 0b1111 == 0 && self.first_picture_ms.is_some();
        if !should_move || state.position != self.last.position {
            if let Some(moved) = self.moved.take_if(|_| should_move)
                && now - moved > STALL
            {
                self.stalls += 1;
                self.longest_stall_ms = self.longest_stall_ms.max(milliseconds(now - moved));
            }
            self.moved = should_move.then_some(now);
        }
        self.last = state;
        if self.since.is_none() && should_move {
            self.since = Some((now, state));
        }
    }
}

/// Counts from here on.
pub fn mark() -> Result<Value, Failed> {
    let film = lock(&FILM);
    let film = film.as_ref().ok_or("no film")?;
    let mut watch = lock(&film.watch);
    watch.since = Some((Instant::now(), watch.last));
    (watch.stalls, watch.longest_stall_ms) = (0, 0.0);
    Ok(json!({ "marked": watch.last.position }))
}

pub fn state() -> Result<Value, Failed> {
    let film = lock(&FILM);
    let Some(film) = film.as_ref() else {
        return Ok(json!({ "film": false }));
    };
    let mut subtitles = SubtitleStats::default();
    {
        let layer = lock(&film.parts.subtitles);
        if !layer.0.is_null() {
            // SAFETY: a live layer (it closes under this lock) and a writable place for the answer.
            unsafe { (film.parts.gpu.bale_sub_overlay_stats)(layer.0, &mut subtitles) };
        }
    }
    let watch = lock(&film.watch);
    let last = watch.last;
    let window = watch.since.map(|(since, then)| {
        let seconds = since.elapsed().as_secs_f64();
        json!({
            "seconds": seconds,
            "film_seconds": last.position - then.position,
            "frames": last.frames_rendered.saturating_sub(then.frames_rendered),
            "dropped": last.frames_dropped.saturating_sub(then.frames_dropped),
            "corrupted": last.frames_corrupted.saturating_sub(then.frames_corrupted),
            "stalls": watch.stalls,
            "longest_stall_ms": watch.longest_stall_ms,
        })
    });
    Ok(json!({
        "film": true,
        "position": last.position,
        "duration": last.duration,
        "video": [last.width, last.height],
        "frames_per_second": last.frames_per_second,
        "flags": last.flags,
        "ready_state": last.ready_state,
        "opened_ms": film.opened_ms,
        "first_picture_ms": watch.first_picture_ms,
        "since_mark": window,
        "subtitles": {
            "presents": subtitles.presents,
            "events": subtitles.events,
            "last_render_us": subtitles.last_render_us,
            "max_render_us": subtitles.max_render_us,
        },
    }))
}

pub fn play(on: bool) -> Result<Value, Failed> {
    let parts = {
        let film = lock(&FILM);
        Arc::clone(&film.as_ref().ok_or("no film")?.parts)
    };
    // SAFETY: `call` passes a live session.
    parts.call(if on { "play" } else { "pause" }, |gpu, session| unsafe {
        if on {
            (gpu.bale_gpu_engine_session_play)(session)
        } else {
            (gpu.bale_gpu_engine_session_pause)(session)
        }
    })?;
    Ok(json!({ "playing": on }))
}

/// The play/pause key of a media remote; on the Xbox it arrives as an ordinary key. UI thread.
pub fn play_pause_key() {
    let playing = {
        let film = lock(&FILM);
        let Some(film) = film.as_ref() else { return };
        film.parts.state().playing()
    };
    if let Err(error) = play(!playing)
        .and_then(|_| system::show_playing(!playing).map_err(|error| error.to_string()))
    {
        log::write(&format!("film: play/pause key: {error}"));
    }
}

pub fn seek(seconds: f64) -> Result<Value, Failed> {
    let film = lock(&FILM);
    let film = film.as_ref().ok_or("no film")?;
    // SAFETY: `call` passes a live session.
    film.parts.call("seek", |gpu, session| unsafe {
        (gpu.bale_gpu_engine_session_seek)(session, seconds, 0)
    })?;
    Ok(json!({ "to": seconds }))
}

/// The window changed: the picture and the subtitles follow. UI thread.
pub fn resize(size: (f32, f32)) {
    if let Err(error) = stage::resize(size) {
        log::write(&format!("film: resize: {error}"));
    }
    // The film may be opening or closing on another thread, which then asks for the size itself.
    let Ok(film) = FILM.try_lock() else { return };
    if let Some(film) = film.as_ref() {
        let (width, height) = (size.0 as u32, size.1 as u32);
        // SAFETY: `call` passes a live session.
        let answer = film.parts.call("resize", |gpu, session| unsafe {
            (gpu.bale_gpu_engine_session_resize)(session, width, height)
        });
        log::write(&format!("film: {width}x{height}: {answer:?}"));
        let subtitles = lock(&film.parts.subtitles);
        if !subtitles.0.is_null() {
            let (w, h) = size;
            // SAFETY: a live layer (it closes under this lock).
            unsafe {
                (film.parts.gpu.bale_sub_overlay_set_layout)(
                    subtitles.0,
                    width,
                    height,
                    1.0,
                    1.0,
                    0.0,
                    0.0,
                    w,
                    h,
                )
            };
        }
    }
}

/// Ends the film, if there is one. Not on the UI thread.
pub fn close(ui: &UiThread) -> Result<Value, Failed> {
    let Some(mut film) = lock(&FILM).take() else {
        return Ok(json!({ "closed": false }));
    };
    let started = Instant::now();
    film.stop.store(true, Ordering::Release);
    if let Some(watcher) = film.watcher.take() {
        let _ = watcher.join();
    }
    ask(ui, stage::close)?;
    film.parts.close();
    let closed = film.media.Close();
    close_reader(film.reader);
    log::write(&format!("film: closed ({closed:?})"));
    Ok(json!({ "closed": true, "ms": milliseconds(started.elapsed()) }))
}

fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

#[windows_core::implement(ILogProvider)]
struct Log;

impl ILogProvider_Impl for Log_Impl {
    fn Log(&self, level: LogLevel, message: &HSTRING) -> windows_core::Result<()> {
        let message = message.to_string_lossy();
        // The wrapper's own lines, and whatever goes wrong.
        if level.0 <= LogLevel::Warning.0 || message.starts_with("Bale") {
            log::write(&format!("ffmpeg: {}", message.trim_end()));
        }
        Ok(())
    }
}

fn watch_log() -> windows_core::Result<()> {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let mut answer = Ok(());
    ONCE.call_once(|| {
        answer = (|| {
            FFmpegInteropLogging::SetLogLevel(LogLevel::Info)?;
            let provider: ILogProvider = Log.into();
            FFmpegInteropLogging::SetLogProvider(&provider)
        })();
    });
    answer
}
