//! What a film's worker shares with the UI thread and with the threads that Windows calls it on.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[cfg(feature = "debug-probes")]
use bale_app::film_measures::picture_memory::{Change, PictureMemory};
use bale_core::film_media::MediaReader;
use bale_core::film_order::watch::{EngineState, Now, Runs};
use bale_core::film_order::{Asked, Cancel, Shown};
use bale_core::winrt_video_output_guard::Handle as OutputGuard;
use ui::win::UiThread;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

use super::controls;
use super::engine::Session;
use super::figures::Found;
#[cfg(feature = "debug-probes")]
use super::frame_reader::FrameReader;
use super::helper::Helper;
use super::notice::News;
#[cfg(feature = "debug-probes")]
use crate::abi::debug_server::memory::count_picture;

/// Who hears of a film.
pub trait Listener: Send + Sync {
    /// A line for the log, or some that belong together. From any thread.
    fn log(&self, lines: &str);
    /// On the UI thread, in the order in which it happened. Nothing comes after the close.
    fn hear(&self, film: u64, news: News);
    /// How far the close is, and whether the renderer's device was held. From the film's own thread: a suspended app has to
    /// hear it too.
    fn closed(&self, film: u64, closed: Closed, held_device: bool);
}

/// How far a close is.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// The film's picture and sound have ended.
    Engine = 1,
    Everything = 2,
}

/// Where the film was when the worker last looked.
#[derive(Clone, Copy, Default)]
struct Seen {
    state: EngineState,
    at: f64,
    /// Its clock went on.
    moves: bool,
    /// A seek that the engine hasn't heard of yet.
    goes_to: Option<f64>,
}

/// What the host reads of an open film.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Moment {
    /// In player seconds.
    pub position: f64,
    pub duration: f64,
    pub frames_per_second: f64,
    pub frame_delay: f64,
    pub frames_rendered: u64,
    pub frames_dropped: u64,
    pub frames_corrupted: u64,
    pub width: u32,
    pub height: u32,
    /// [`Runs`]
    pub runs: i32,
    /// rav1g decodes the film, which is known before the film has opened.
    pub is_rav1g: i32,
}

pub struct Shared {
    pub number: u64,
    pub cancel: Cancel,
    pub helper: Helper,
    listener: Arc<dyn Listener>,
    ui: UiThread,
    /// The host has asked for the close. Written on the UI thread.
    is_closed: AtomicBool,
    /// Another mount has to go without the library that hands over packets.
    refuses_packets: AtomicBool,
    is_rav1g: AtomicBool,
    /// The film's place in pixels, its width in the upper half.
    size: AtomicU64,
    /// The worker's, which holds this for as long as each of its calls. Whoever runs on the UI thread doesn't wait for it.
    session: Mutex<Option<Session>>,
    seen: Mutex<Seen>,
    shown: Mutex<Shown>,
    pub reader: Mutex<Option<Arc<MediaReader>>>,
    pub found: Mutex<Found>,
    guard: Mutex<Option<OutputGuard>>,
    /// With `frame-log` on, while the film has a source of its own pictures.
    #[cfg(feature = "debug-probes")]
    pub frames: Mutex<Option<Arc<FrameReader>>>,
    #[cfg(feature = "debug-probes")]
    picture_memory: Mutex<PictureMemory>,
}

pub fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The performance counter, and its counts in a second.
pub fn performance_counter() -> (i64, i64) {
    let (mut count, mut frequency) = (0, 0);
    // SAFETY: two places to write a number to. Neither fails since Windows XP.
    unsafe {
        _ = QueryPerformanceCounter(&mut count);
        _ = QueryPerformanceFrequency(&mut frequency);
    }
    (count, frequency.max(1))
}

/// The performance counter in seconds, which is the clock of the host's own measurements as well.
pub fn seconds() -> f64 {
    let (count, frequency) = performance_counter();
    count as f64 / frequency as f64
}

pub fn now() -> Now {
    let seconds = seconds();
    Now {
        seconds,
        ms: (seconds * 1000.0) as i64,
    }
}

impl Shared {
    /// UI thread.
    pub fn new(number: u64, listener: Arc<dyn Listener>, ui: UiThread) -> Self {
        Self {
            number,
            cancel: Cancel::default(),
            helper: Helper::default(),
            listener,
            ui,
            is_closed: AtomicBool::new(false),
            refuses_packets: AtomicBool::new(false),
            is_rav1g: AtomicBool::new(false),
            size: AtomicU64::new(0),
            session: Mutex::default(),
            seen: Mutex::default(),
            shown: Mutex::default(),
            reader: Mutex::default(),
            found: Mutex::default(),
            guard: Mutex::default(),
            #[cfg(feature = "debug-probes")]
            frames: Mutex::default(),
            #[cfg(feature = "debug-probes")]
            picture_memory: Mutex::default(),
        }
    }

    /// Never with an address, a header or a text of the server's.
    pub fn log(&self, line: &str) {
        self.listener.log(line);
    }

    /// The host hears it on the UI thread, unless the film is closed by then.
    pub fn tell(self: &Arc<Self>, news: News) {
        let film = Arc::clone(self);
        self.ui.post(move || film.deliver(news));
    }

    fn deliver(&self, news: News) {
        if self.is_closed() {
            return;
        }
        let changes_controls = matches!(news, News::Opened { .. } | News::Runs);
        self.listener.hear(self.number, news);
        // The host may have closed the film in there.
        if changes_controls && !self.is_closed() {
            controls::show(self, self.runs());
        }
    }

    /// Runs `work` on the UI thread, whether or not the film is closed.
    pub fn on_ui_thread(&self, work: impl FnOnce() + Send + 'static) {
        self.ui.post(work);
    }

    /// The same before everything else that waits there.
    pub fn urgently_on_ui_thread(&self, work: impl FnOnce() + Send + 'static) {
        self.ui.post_urgent(work);
    }

    /// UI thread. The host hears no news of the film from here on.
    pub fn shut(&self) {
        self.is_closed.store(true, Ordering::Release);
        self.cancel.cancel();
    }

    pub fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Acquire)
    }

    /// The library with packets couldn't open the film, or can't read what the server gives it.
    pub fn refuses_packets(&self) {
        self.refuses_packets.store(true, Ordering::Release);
    }

    /// rav1g has the film, and its source didn't fall back to dav1d as it opened.
    pub fn has_rav1g(&self) {
        self.is_rav1g.store(true, Ordering::Release);
    }

    pub fn has_refused_packets(&self) -> bool {
        self.refuses_packets.load(Ordering::Acquire)
    }

    pub fn has_closed(&self, closed: Closed, held_device: bool) {
        self.listener.closed(self.number, closed, held_device);
    }

    pub fn set_size(&self, width: u32, height: u32) {
        let size = u64::from(width) << 32 | u64::from(height);
        self.size.store(size, Ordering::Release);
        #[cfg(feature = "debug-probes")]
        self.count_memory(|memory| memory.resized((width, height)));
    }

    /// The memory of the film's picture, whenever something of it changes.
    #[cfg(feature = "debug-probes")]
    pub fn count_memory(&self, change: impl FnOnce(&mut PictureMemory) -> Option<Change>) {
        let mut memory = lock(&self.picture_memory);
        if let Some(change) = change(&mut memory) {
            count_picture(change);
        }
    }

    pub fn size(&self) -> (u32, u32) {
        let size = self.size.load(Ordering::Acquire);
        ((size >> 32) as u32, size as u32)
    }

    /// Calls the engine, once nobody else does. None: it isn't open. Not from the UI thread, but for the debug server.
    pub fn with_session<T>(&self, work: impl FnOnce(&Session) -> T) -> Option<T> {
        lock(&self.session).as_ref().map(work)
    }

    pub fn set_session(&self, session: Session) {
        *lock(&self.session) = Some(session);
    }

    pub fn take_session(&self) -> Option<Session> {
        lock(&self.session).take()
    }

    /// The worker has looked at the engine.
    pub fn saw(&self, state: EngineState, runs: Runs, done: Asked, at: f64) -> bool {
        let mut seen = lock(&self.seen);
        *seen = Seen {
            state,
            at,
            moves: runs == Runs::Playing,
            goes_to: seen.goes_to,
        };
        drop(seen);
        lock(&self.shown).saw(runs, done)
    }

    /// Where the film goes counts as its place until the engine has heard of it.
    pub fn goes_to(&self, target: Option<f64>) {
        lock(&self.seen).goes_to = target;
    }

    pub fn runs(&self) -> Runs {
        lock(&self.shown).runs()
    }

    /// The film counts as playing or paused as soon as it is asked for. Whether that changed anything.
    pub fn asks(&self, plays: bool) -> (Asked, bool) {
        let has_picture = lock(&self.seen).state.has_picture();
        lock(&self.shown).asks(plays, has_picture)
    }

    /// UI thread: the engine's clock as it is now or, while the worker is busy with the engine, as it must be by now.
    pub fn moment(&self) -> Moment {
        let live = match self.session.try_lock() {
            Ok(session) => session.as_ref().and_then(Session::state),
            Err(_) => None,
        };
        let seen = *lock(&self.seen);
        let since = if seen.moves { seconds() - seen.at } else { 0.0 };
        let position = match (seen.goes_to, live) {
            (Some(target), _) => target,
            (None, Some(state)) => state.position,
            (None, None) => seen.state.position + since,
        };
        let position = if position.is_finite() {
            position.max(0.0)
        } else {
            0.0
        };
        let EngineState {
            duration,
            frames_per_second,
            frame_delay,
            frames_rendered,
            frames_dropped,
            frames_corrupted,
            width,
            height,
            ..
        } = seen.state;
        Moment {
            position,
            duration,
            frames_per_second,
            frame_delay,
            frames_rendered,
            frames_dropped,
            frames_corrupted,
            width,
            height,
            runs: self.runs() as i32,
            is_rav1g: self.is_rav1g.load(Ordering::Acquire).into(),
        }
    }

    pub fn set_guard(&self, guard: OutputGuard) {
        *lock(&self.guard) = Some(guard);
    }

    pub fn take_guard(&self) -> Option<OutputGuard> {
        lock(&self.guard).take()
    }

    pub fn with_guard<T>(&self, work: impl FnOnce(&OutputGuard) -> T) -> Option<T> {
        lock(&self.guard).as_ref().map(work)
    }

    /// Writes what the guard had to say. The thread that asks for frames never writes a log itself.
    pub fn flush_guard(&self) {
        for line in self.with_guard(OutputGuard::take_lines).unwrap_or_default() {
            self.log(&line);
        }
    }
}

/// A pointer that another library gave, for a call on another thread.
#[derive(Clone, Copy)]
pub struct Pointer(pub *mut c_void);

// SAFETY: only an address. Whoever uses it says why what is there may be used from that thread.
unsafe impl Send for Pointer {}
// SAFETY: as above.
unsafe impl Sync for Pointer {}
