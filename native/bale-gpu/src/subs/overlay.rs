//! The subtitle overlay's Direct3D 11 renderer and render thread.
//!
//! One thread per overlay owns the libass session, the immediate context and the swap chain. API
//! calls only update [`State`] and wake that thread, so libass work (a first-use font lookup takes
//! 15-65 ms on the console) never runs on the caller, which is the UI thread. The one exception is
//! `load`, which waits for the parse result because the ABI reports unparsable scripts.
//!
//! Image subtitles (`bitmap`) arrive from the demux thread into a queue in [`State`]; the render
//! thread uploads the event that is due as textures and draws it under the libass images. Those
//! that arrive as packets (`packets`) it decodes itself, each when it is due.
//!
//! Closed captions (`cc`) are a live track: [`Overlay::begin_live`] loads an empty track from the
//! caption decoder's header, and the decoder, on the FFmpegInteropX tap's thread, queues event
//! changes through [`LiveSink`]; the render thread adds them to the libass track as they come.
//!
//! While the player's controls are up ([`Overlay::set_cover`]), what they would cover is drawn above
//! them (`lift`), whatever its kind.
//!
//! Subtitle text and URLs are never logged; nothing here logs at all.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, E_NOTIMPL, HANDLE, HMODULE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0,
    D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_MATRIX_3X2_F, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGISwapChain2,
};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::core::{Error, IUnknown, Interface, PCSTR, Result};

use super::bitmap::{self, Event as BitmapEvent, Queue, Sink};
use super::cc::{LiveCommand, LiveSink};
use super::fallback::{DEFAULT_FAMILY, family_for};
use super::lift::{Cover, Motion, Raised};
use super::packets::{Packet, PacketTrack};
use super::schedule::{Next, Schedule};
use super::{
    ATLAS_START, BaleSubStats, Clock, E_FAIL, E_INVALIDARG, FrameSignals, Layout, S_OK, Shelves,
    atlas_size_for, premultiplied,
};
use crate::ass::{Image, Images, Session, Track};

const VERTEX_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sub_vs.cso"));
const PIXEL_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sub_ps.cso"));
const RGBA_PIXEL_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sub_rgba_ps.cso"));

const BUFFER_COUNT: u32 = 2;
/// While an animated event is shown but the last render changed nothing, there is no
/// frame-latency signal to wait for: the thread asks libass again one 60 Hz frame later.
const FRAME: Duration = Duration::from_millis(16);
/// Longest sleep towards an event boundary. The wake-up after it renders again and recomputes, so
/// an error in the extrapolated clock or the schedule lasts a second at most.
const MAX_SLEEP: Duration = Duration::from_secs(1);
/// A boundary sleep ends this much early (and renders at the boundary's time), so the line's
/// frame is ready for the vsync it belongs to rather than the one after.
const LEAD: Duration = Duration::from_millis(1);
/// Upper bound for one frame-latency wait, so a swap chain nobody composites cannot hang the thread.
const LATENCY_TIMEOUT_MS: u32 = 1000;
/// Live caption events are kept this long after they end (a short seek back needs no reload).
const LIVE_RETENTION_MS: i64 = 60_000;
/// Live caption changes the render thread may fall behind by; past it the queue restarts with a
/// clear (only a render thread stalled for a long time gets there). An attach replays up to
/// `cc::MAX_HISTORY` kept captions at once, two events per row (box and text), so the cap leaves
/// room for that batch.
const MAX_LIVE_COMMANDS: usize = 16_384;

use crate::panel::ISwapChainPanelNative;

/// One quad: matches `Input` in `shaders/sub_vs.hlsl`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Instance {
    /// Destination x, y, width, height in frame pixels.
    rect: [f32; 4],
    /// Top-left texel of the bitmap in the atlas.
    atlas: [f32; 2],
    /// Premultiplied RGBA. For an image subtitle quad (`shaders/sub_rgba_ps.hlsl`), 1 / width and
    /// 1 / height of `rect` instead.
    color: [f32; 4],
}

enum Command {
    Load(Vec<u8>),
    Clear,
    /// An empty live caption track from `header`, fed through [`LiveSink`] as `generation`.
    LoadLive {
        generation: u64,
        header: Vec<u8>,
    },
}

/// Everything API calls and the render thread share.
struct State {
    /// Set with every change; the render thread clears it when it takes the work.
    signal: bool,
    stop: bool,
    /// The render thread is gone (stopped or panicked).
    exited: bool,
    layout: Option<Layout>,
    /// What the player's controls cover now, and how long the way there takes.
    cover: Option<(Cover, Duration)>,
    commands: VecDeque<Command>,
    /// Fonts added since the last load, handed to libass by the next one.
    fonts: Vec<(String, Vec<u8>)>,
    clock: Clock,
    clock_stamp: Instant,
    capture: bool,
    load_result: Option<i32>,
    capture_result: Option<Option<Capture>>,
    /// First Direct3D/DXGI failure of the render thread; drawing has stopped.
    failure: Option<i32>,
    stats: BaleSubStats,
    /// The token image subtitles are pushed with; 0 when none is bound.
    bitmap_token: u64,
    /// Image subtitle events, filled by the demux thread through [`Sink`].
    bitmaps: Queue,
    /// Those that came undecoded and weren't taken by the render thread yet, the same way.
    packets: PacketNews,
    /// The live caption track's generation; 0 when the track is not live (another load or a
    /// clear ends it).
    live_generation: u64,
    last_live_generation: u64,
    /// Caption changes for that track not taken by the render thread yet, filled through
    /// [`LiveSink`].
    live: Vec<LiveCommand>,
}

struct Shared {
    state: Mutex<State>,
    /// Wakes the render thread.
    wake: Condvar,
    /// Wakes callers waiting for a load or capture result.
    done: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Applies `change` and wakes the render thread; the render thread's first failure (or
    /// `E_FAIL` once it is gone) is returned instead of applying anything.
    fn post(&self, change: impl FnOnce(&mut State)) -> i32 {
        let mut state = self.lock();
        if let Some(hr) = state.unusable() {
            return hr;
        }
        change(&mut state);
        state.signal = true;
        self.wake.notify_one();
        S_OK
    }
}

/// What happened to the packets of image subtitles since the render thread looked last.
#[derive(Default)]
struct PacketNews {
    /// First, before what came.
    lost: Lost,
    came: Vec<Packet>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Lost {
    #[default]
    Nothing,
    /// The earlier packets of the stream.
    Packets,
    /// The stream.
    Stream,
}

impl PacketNews {
    fn lose(&mut self, lost: Lost) {
        self.came.clear();
        self.lost = self.lost.max(lost);
    }

    fn tell(self, track: &mut PacketTrack) {
        match self.lost {
            Lost::Nothing => {}
            Lost::Packets => track.forget(),
            Lost::Stream => track.end(),
        }
        for packet in self.came {
            track.push(packet);
        }
    }
}

impl Sink for Shared {
    fn push_packet(&self, token: u64, packet: Packet) -> i32 {
        let mut state = self.lock();
        if let Some(hr) = state.unusable() {
            return hr;
        }
        if state.bitmap_token != token {
            return bitmap::E_NOT_FOUND;
        }
        state.packets.came.push(packet);
        state.signal = true;
        self.wake.notify_one();
        S_OK
    }

    fn push(&self, token: u64, event: BitmapEvent) -> i32 {
        let mut state = self.lock();
        if let Some(hr) = state.unusable() {
            return hr;
        }
        // A push that raced a rebind belongs to the old stream.
        if state.bitmap_token != token {
            return bitmap::E_NOT_FOUND;
        }
        state.bitmaps.push(event);
        state.signal = true;
        self.wake.notify_one();
        S_OK
    }

    fn replace(&self, token: u64, events: Vec<BitmapEvent>, now: i64, end: i64) -> i32 {
        let mut state = self.lock();
        if let Some(hr) = state.unusable() {
            return hr;
        }
        if state.bitmap_token != token {
            return bitmap::E_NOT_FOUND;
        }
        state.bitmaps.replace_window(events, now, end);
        state.packets.lose(Lost::Stream);
        state.signal = true;
        self.wake.notify_one();
        S_OK
    }

    fn flush(&self, token: u64) -> i32 {
        let mut state = self.lock();
        if state.bitmap_token != token {
            return bitmap::E_NOT_FOUND;
        }
        state.bitmaps.flush();
        state.packets.lose(Lost::Packets);
        state.signal = true;
        self.wake.notify_one();
        S_OK
    }

    fn unbound(&self, token: u64) {
        let mut state = self.lock();
        if state.bitmap_token == token {
            state.bitmap_token = 0;
            state.bitmaps.flush();
            state.packets.lose(Lost::Stream);
            state.signal = true;
            self.wake.notify_one();
        }
    }
}

impl LiveSink for Shared {
    fn live(&self, generation: u64, commands: &mut Vec<LiveCommand>) -> i32 {
        let mut state = self.lock();
        if let Some(hr) = state.unusable() {
            commands.clear();
            return hr;
        }
        if generation == 0 || state.live_generation != generation {
            commands.clear();
            return bitmap::E_NOT_FOUND;
        }
        for command in commands.drain(..) {
            queue_live(&mut state.live, command);
        }
        if state.live.len() > MAX_LIVE_COMMANDS {
            state.live.clear();
            state.live.push(LiveCommand::Clear);
        }
        state.signal = true;
        self.wake.notify_one();
        S_OK
    }

    fn end_live(&self, generation: u64) {
        let mut state = self.lock();
        if generation != 0 && state.live_generation == generation {
            state.live_generation = 0;
            state.live.clear();
            if !matches!(state.commands.back(), Some(Command::Clear)) {
                state.commands.push_back(Command::Clear);
            }
            state.signal = true;
            self.wake.notify_one();
        }
    }
}

/// Queues `command`, folding it into what is still queued: a clear drops everything before it, and
/// a new end goes into the event's queued add or end.
fn queue_live(queue: &mut Vec<LiveCommand>, command: LiveCommand) {
    match command {
        LiveCommand::Clear => {
            queue.clear();
            queue.push(LiveCommand::Clear);
        }
        LiveCommand::SetEnd { id, end_ms } => {
            for queued in queue.iter_mut().rev() {
                match queued {
                    LiveCommand::Add {
                        id: queued_id,
                        end_ms: queued_end,
                        ..
                    }
                    | LiveCommand::SetEnd {
                        id: queued_id,
                        end_ms: queued_end,
                    } if *queued_id == id => {
                        *queued_end = end_ms;
                        return;
                    }
                    // Nothing before a clear is still on the track.
                    LiveCommand::Clear => break,
                    _ => {}
                }
            }
            queue.push(LiveCommand::SetEnd { id, end_ms });
        }
        add @ LiveCommand::Add { .. } => queue.push(add),
    }
}

impl State {
    fn unusable(&self) -> Option<i32> {
        if self.exited {
            Some(E_FAIL)
        } else {
            self.failure
        }
    }

    /// The live caption track ends: its decoder's next changes are refused.
    fn end_live(&mut self) {
        self.live_generation = 0;
        self.live.clear();
    }
}

/// A read-back frame (tests): premultiplied BGRA rows, top to bottom.
pub struct Capture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// The handle behind the `bale_sub_overlay_*` exports.
pub struct Overlay {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    /// Only touched by `create` and `Drop`, both on the UI thread.
    panel: Option<ISwapChainPanelNative>,
    /// One load (and one capture) waits for its result at a time.
    load_lock: Mutex<()>,
    capture_lock: Mutex<()>,
    // Keep the final trim behind panel detachment AND worker exit, even if the worker failed early.
    _device_lifetime: Arc<crate::lifecycle::Device>,
}

impl Overlay {
    /// Creates the device, the composition swap chain and the render thread. `panel` is a borrowed
    /// XAML `SwapChainPanel` (`IInspectable*`) or null to render offscreen; when it is set this
    /// must run on the UI thread.
    ///
    /// # Safety
    /// `panel` must be null or a live COM pointer for the call.
    pub unsafe fn create(panel: *mut c_void, width: u32, height: u32) -> Result<Box<Self>> {
        // SAFETY: forwarded contract.
        unsafe { Self::create_with_driver(panel, width, height, D3D_DRIVER_TYPE_HARDWARE) }
    }

    /// [`Overlay::create`] on a chosen driver type (tests use WARP).
    ///
    /// # Safety
    /// As [`Overlay::create`].
    pub unsafe fn create_with_driver(
        panel: *mut c_void,
        width: u32,
        height: u32,
        driver: D3D_DRIVER_TYPE,
    ) -> Result<Box<Self>> {
        let layout = Layout::full(width, height);
        if !layout.is_valid() {
            return Err(Error::from_hresult(windows::core::HRESULT(E_INVALIDARG)));
        }
        let gpu = Gpu::new(driver, width, height)?;
        let device_lifetime = Arc::clone(&gpu._device_lifetime);
        // SAFETY: the caller guarantees a live COM pointer when non-null.
        let panel = match unsafe { IUnknown::from_raw_borrowed(&panel) } {
            Some(panel) => {
                let native: ISwapChainPanelNative = panel.cast()?;
                // SAFETY: live interfaces; the panel takes its own swap chain reference.
                unsafe { native.SetSwapChain(gpu.swap_chain.as_raw()) }.ok()?;
                Some(native)
            }
            None => None,
        };
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                signal: false,
                stop: false,
                exited: false,
                layout: None,
                cover: None,
                commands: VecDeque::new(),
                fonts: Vec::new(),
                clock: Clock {
                    position_ms: 0,
                    rate: 1.0,
                    playing: false,
                },
                clock_stamp: Instant::now(),
                capture: false,
                load_result: None,
                capture_result: None,
                failure: None,
                stats: BaleSubStats {
                    width,
                    height,
                    ..BaleSubStats::default()
                },
                bitmap_token: 0,
                bitmaps: Queue::default(),
                packets: PacketNews::default(),
                live_generation: 0,
                last_live_generation: 0,
                live: Vec::new(),
            }),
            wake: Condvar::new(),
            done: Condvar::new(),
        });
        let thread = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("bale-subs".into())
                .spawn(move || {
                    let _exit = Exit(&shared);
                    // A panic (ours or in a dependency) ends the thread; `Exit` then fails callers.
                    let _ = catch_unwind(AssertUnwindSafe(|| run(&shared, gpu, layout)));
                })
        };
        let detach = |panel: &Option<ISwapChainPanelNative>| {
            if let Some(panel) = panel {
                // SAFETY: live interface; null detaches the swap chain.
                let _ = unsafe { panel.SetSwapChain(std::ptr::null_mut()) };
            }
        };
        let thread = match thread {
            Ok(thread) => thread,
            Err(_) => {
                detach(&panel);
                return Err(Error::from_hresult(windows::core::HRESULT(E_FAIL)));
            }
        };
        Ok(Box::new(Overlay {
            shared,
            thread: Some(thread),
            panel,
            load_lock: Mutex::new(()),
            capture_lock: Mutex::new(()),
            _device_lifetime: device_lifetime,
        }))
    }

    pub fn set_layout(&self, layout: Layout) -> i32 {
        if !layout.is_valid() {
            return E_INVALIDARG;
        }
        self.shared.post(|state| state.layout = Some(layout))
    }

    /// The player's controls come up over the lowest `cover.reach` of the panel, or go away
    /// (`reach` 0): what they cover rises, or returns, within `time`.
    pub fn set_cover(&self, cover: Cover, time: Duration) -> i32 {
        if !cover.is_valid() {
            return E_INVALIDARG;
        }
        self.shared.post(|state| state.cover = Some((cover, time)))
    }

    /// Replaces the track. Waits for the render thread to parse `script`: `E_INVALIDARG` when
    /// libass does not recognise it (the previous track is dropped either way).
    pub fn load(&self, script: &[u8]) -> i32 {
        if script.is_empty() {
            return E_INVALIDARG;
        }
        let _one = self
            .load_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let script = script.to_vec();
        let posted = self.shared.post(|state| {
            state.load_result = None;
            state.end_live();
            state.commands.push_back(Command::Load(script));
        });
        if posted != S_OK {
            return posted;
        }
        let mut state = self.shared.lock();
        loop {
            if let Some(hr) = state.load_result.take() {
                return hr;
            }
            if state.exited {
                return E_FAIL;
            }
            state = self
                .shared
                .done
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub fn add_font(&self, name: &[u8], data: &[u8]) -> i32 {
        if data.is_empty() || i32::try_from(data.len()).is_err() {
            return E_INVALIDARG;
        }
        let font = (String::from_utf8_lossy(name).into_owned(), data.to_vec());
        self.shared.post(|state| state.fonts.push(font))
    }

    pub fn clear(&self) -> i32 {
        self.shared.post(|state| {
            state.end_live();
            if !matches!(state.commands.back(), Some(Command::Clear)) {
                state.commands.push_back(Command::Clear);
            }
        })
    }

    /// Replaces the track with an empty live caption track from `header` (an ASS script without
    /// events, `subs::cc::header`) and returns its generation and the sink a caption decoder feeds
    /// it through. Does not wait for the render thread; a header libass cannot read leaves no track,
    /// and the decoder's changes are then dropped. Another load, a clear or another live track
    /// ends this one.
    pub fn begin_live(
        &self,
        header: Vec<u8>,
    ) -> std::result::Result<(u64, Weak<dyn LiveSink>), i32> {
        let mut generation = 0;
        let posted = self.shared.post(|state| {
            state.end_live();
            state.last_live_generation += 1;
            generation = state.last_live_generation;
            state.live_generation = generation;
            state
                .commands
                .push_back(Command::LoadLive { generation, header });
        });
        if posted != S_OK {
            return Err(posted);
        }
        let sink: Arc<dyn LiveSink> = self.shared.clone();
        Ok((generation, Arc::downgrade(&sink)))
    }

    pub fn set_clock(&self, position_ms: i64, rate: f64, playing: bool) -> i32 {
        if !rate.is_finite() {
            return E_INVALIDARG;
        }
        let stamp = Instant::now();
        self.shared.post(|state| {
            state.clock = Clock {
                position_ms,
                rate,
                playing,
            };
            state.clock_stamp = stamp;
        })
    }

    pub fn stats(&self) -> BaleSubStats {
        self.shared.lock().stats
    }

    /// Draws the image subtitle events pushed with `token` from now on (see `bitmap`); 0 unbinds.
    /// A change of token drops what was queued.
    pub fn bind_bitmaps(&self, token: u64) -> i32 {
        let sink: Arc<dyn Sink> = self.shared.clone();
        // Out of the registry first, so no push for the old token arrives after its queue went.
        bitmap::unbind(&sink);
        let posted = self.shared.post(|state| {
            if state.bitmap_token != token {
                state.bitmap_token = token;
                state.bitmaps.flush();
                state.packets.lose(Lost::Stream);
            }
        });
        if posted == S_OK && token != 0 {
            bitmap::bind(token, &sink);
        }
        posted
    }

    /// Redraws the current frame, reads the back buffer and presents it (tests; not in the C ABI).
    /// `None` when the overlay cannot draw.
    pub fn capture(&self) -> Option<Capture> {
        let _one = self
            .capture_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let posted = self.shared.post(|state| {
            state.capture_result = None;
            state.capture = true;
        });
        if posted != S_OK {
            return None;
        }
        let mut state = self.shared.lock();
        loop {
            if let Some(capture) = state.capture_result.take() {
                return capture;
            }
            if state.exited {
                return None;
            }
            state = self
                .shared
                .done
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        let sink: Arc<dyn Sink> = self.shared.clone();
        bitmap::unbind(&sink);
        drop(sink);
        {
            let mut state = self.shared.lock();
            state.stop = true;
            state.signal = true;
            self.shared.wake.notify_one();
        }
        if let Some(panel) = self.panel.take() {
            // SAFETY: live interface, on the UI thread (destroy's contract); null detaches.
            let _ = unsafe { panel.SetSwapChain(std::ptr::null_mut()) };
        }
        // Detach first: the panel must release its swap-chain reference before the worker's
        // GPU fields drop and its final device lease calls Trim.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Marks the render thread as gone and releases every waiting caller, however the thread ends.
struct Exit<'a>(&'a Shared);

impl Drop for Exit<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.exited = true;
        self.0.done.notify_all();
    }
}

struct Work {
    stop: bool,
    layout: Option<Layout>,
    cover: Option<(Cover, Duration)>,
    commands: VecDeque<Command>,
    fonts: Vec<(String, Vec<u8>)>,
    clock: Clock,
    clock_stamp: Instant,
    capture: bool,
    /// Caption changes for live track `live_generation` (0 when there is none).
    live_generation: u64,
    live: Vec<LiveCommand>,
    packets: PacketNews,
    /// An API call ended the wait (or there was none); false when a timed wait ran out.
    signalled: bool,
}

/// How the render thread waits for its next iteration.
#[derive(Clone, Copy, PartialEq)]
enum Pace {
    /// Until an API call: nothing can change on its own (no track, paused, or drawing failed).
    Idle,
    /// A frame was presented; the frame-latency wait already paced the loop.
    Presented,
    /// An animated event is shown but nothing was presented: ask libass again after [`FRAME`].
    Frame,
    /// Playing with nothing animated: sleep until `deadline`. `at_ms` is the event boundary due
    /// then, or `None` when the sleep was capped at [`MAX_SLEEP`].
    Boundary {
        deadline: Instant,
        at_ms: Option<i64>,
    },
}

fn take_work(shared: &Shared, pace: Pace) -> Work {
    let mut state = shared.lock();
    let deadline = match pace {
        Pace::Idle => {
            while !state.signal {
                state = shared
                    .wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            None
        }
        Pace::Presented => None,
        Pace::Frame => Some(Instant::now() + FRAME),
        Pace::Boundary { deadline, .. } => Some(deadline),
    };
    if let Some(deadline) = deadline {
        // Any API call ends the sleep; a spurious wake-up goes back to it.
        while !state.signal {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            state = shared
                .wake
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
    let signalled = std::mem::take(&mut state.signal);
    Work {
        stop: state.stop,
        layout: state.layout.take(),
        cover: state.cover.take(),
        commands: std::mem::take(&mut state.commands),
        fonts: std::mem::take(&mut state.fonts),
        clock: state.clock,
        clock_stamp: state.clock_stamp,
        capture: std::mem::take(&mut state.capture),
        live_generation: state.live_generation,
        live: std::mem::take(&mut state.live),
        packets: std::mem::take(&mut state.packets),
        signalled,
    }
}

/// The render thread: applies queued changes, renders the track at the media clock and presents
/// only frames that differ from what is on screen. While playing it renders every display frame
/// only while an animated event is shown; otherwise it sleeps until the next event starts or ends
/// (see [`Schedule`]). Every API call wakes it and renders at once. Image subtitles are drawn
/// under the track and change only when an event starts or ends, which is one more boundary to
/// sleep to; a push wakes the thread like an API call.
fn run(shared: &Shared, mut gpu: Gpu, mut layout: Layout) {
    let apply_layout = |session: &Session, layout: &Layout| {
        session.set_layout(
            layout.width as i32,
            layout.height as i32,
            layout.margins(),
            layout.storage_size(),
        );
    };
    // Without a session every load fails; clear, layout and capture still work.
    let session = Session::new(layout.width as i32, layout.height as i32);
    if let Some(session) = &session {
        apply_layout(session, &layout);
    }
    let mut track: Option<Track<'_>> = None;
    // The generation of the live caption track `track` is, 0 for another track.
    let mut live_generation = 0;
    let mut schedule = Schedule::default();
    let mut fonts: Vec<(String, Vec<u8>)> = Vec::new();
    let mut stats = BaleSubStats {
        width: layout.width,
        height: layout.height,
        ..BaleSubStats::default()
    };
    // What `stats.events` and `stats.images` report while no image subtitles are bound.
    let mut track_events = 0;
    let mut track_images = 0;
    // The image subtitles that come as packets.
    let mut packets = PacketTrack::default();
    // The image subtitle event whose textures the GPU holds, and how many of them were drawn.
    let mut shown: Option<Arc<BitmapEvent>> = None;
    let mut rects_drawn = 0;
    let mut failure: Option<i32> = None;
    let mut on_screen = false;
    // The controls' last cover, the rise above it since `cover_since`, and how far up the frame on
    // screen was drawn.
    let mut cover = Cover::default();
    let mut motion = Motion::default();
    let mut cover_since = Instant::now();
    let mut share_drawn = 0.0;
    let mut pace = Pace::Idle;
    loop {
        if pace == Pace::Presented {
            gpu.take_signals(LATENCY_TIMEOUT_MS);
        }
        let mut work = take_work(shared, pace);
        // After a sleep the last frame's signal has come: nothing waits for it, but it must not stay.
        gpu.take_signals(0);
        if work.stop {
            break;
        }
        fonts.append(&mut work.fonts);
        // Layout, track and capture changes redraw even when libass reports no change.
        let mut force = work.capture;
        let moved = work.layout.is_some();
        if let Some(new) = work.layout {
            layout = new;
            if failure.is_none()
                && let Err(error) = gpu.set_layout(&layout)
            {
                failure = Some(error.code().0);
            }
            if let Some(session) = &session {
                apply_layout(session, &layout);
            }
            stats.width = layout.width;
            stats.height = layout.height;
            force = true;
        }
        for command in work.commands {
            // The old track goes first either way: stale subtitles are worse than none.
            track = None;
            live_generation = 0;
            schedule = Schedule::default();
            track_events = 0;
            force = true;
            match command {
                Command::Clear => {}
                Command::Load(script) => {
                    let result = match &session {
                        None => E_FAIL,
                        Some(session) => {
                            for (name, bytes) in fonts.drain(..) {
                                session.add_font(&name, &bytes);
                            }
                            session.set_default_family(family_for(&script));
                            match session.track(&script) {
                                Some(parsed) => {
                                    track_events = parsed.events();
                                    schedule = parsed.schedule();
                                    track = Some(parsed);
                                    S_OK
                                }
                                None => E_INVALIDARG,
                            }
                        }
                    };
                    stats.max_render_us = 0;
                    // Answer the waiting caller before the font provider (re)starts below.
                    let mut state = shared.lock();
                    state.load_result = Some(result);
                    shared.done.notify_all();
                }
                Command::LoadLive { generation, header } => {
                    if let Some(session) = &session {
                        for (name, bytes) in fonts.drain(..) {
                            session.add_font(&name, &bytes);
                        }
                        session.set_default_family(DEFAULT_FAMILY);
                        if let Some(parsed) = session.live_track(&header) {
                            track = Some(parsed);
                            live_generation = generation;
                        }
                    }
                    stats.max_render_us = 0;
                }
            }
        }

        let mut now = work.clock.at(work.clock_stamp.elapsed());
        if let Pace::Boundary {
            at_ms: Some(at_ms), ..
        } = pace
            && !work.signalled
        {
            // The sleep ended [`LEAD`] before the boundary: render the boundary's frame.
            now = now.max(at_ms);
        }
        // Caption changes go into the live track; libass's own change detection then decides
        // whether the picture changed (most changes are for events still to come).
        if live_generation != 0
            && work.live_generation == live_generation
            && !work.live.is_empty()
            && let Some(live) = track.as_mut()
        {
            for command in work.live {
                match command {
                    LiveCommand::Add {
                        id,
                        layer,
                        start_ms,
                        end_ms,
                        text,
                    } => live.add_event(id, layer, start_ms, end_ms, &text),
                    LiveCommand::SetEnd { id, end_ms } => live.set_event_end(id, end_ms),
                    LiveCommand::Clear => live.flush_events(),
                }
            }
            live.prune_events(now.saturating_sub(LIVE_RETENTION_MS));
            track_events = live.events();
            schedule = live.schedule();
        }
        work.packets.tell(&mut packets);
        let (visible, bound, queued, bitmap_boundary) = if packets.is_empty() {
            let mut state = shared.lock();
            state.bitmaps.prune(now);
            (
                state.bitmaps.visible(now).cloned(),
                state.bitmap_token != 0,
                state.bitmaps.len() as u32,
                state.bitmaps.next_boundary(now),
            )
        } else {
            let visible = packets.visible(now);
            (visible, true, packets.len(), packets.next_boundary())
        };
        let replaced = match (&shown, &visible) {
            (Some(old), Some(new)) => !Arc::ptr_eq(old, new),
            (None, None) => false,
            _ => true,
        };
        if replaced {
            // The textures live exactly as long as their event is the visible one.
            if failure.is_none()
                && let Err(error) = gpu.upload_bitmaps(visible.as_deref())
            {
                failure = Some(error.code().0);
            }
            shown = visible;
            force = true;
        }
        if let Some(event) = shown.as_deref().filter(|_| replaced || moved) {
            gpu.place_bitmaps(event, &layout);
        }
        if let Some((next, time)) = work.cover {
            let up = next.reach > 0.0;
            motion = Motion::start(motion.share(cover_since.elapsed()), up, time);
            cover_since = Instant::now();
            // On the way back the lines still stand where the last cover put them.
            if up {
                cover = next;
            }
        }
        let showing = on_screen || rects_drawn > 0;
        if !showing {
            motion.end();
        }
        let share = motion.share(cover_since.elapsed());
        gpu.raised = cover.scaled(layout.scale_y, share);
        force |= showing && share != share_drawn;
        let mut presented = false;
        let mut capture = None;
        if failure.is_none() {
            let drawn = match (&session, &track) {
                (Some(session), Some(track)) => {
                    session.ensure_fonts();
                    stats.renders += 1;
                    gpu.draw_track(session, track, now, force)
                }
                _ if force || on_screen => gpu.draw_empty().map(|()| Some(Drawn::default())),
                _ => Ok(None),
            };
            let frame = drawn.and_then(|drawn| {
                let Some(drawn) = drawn else {
                    return Ok(None);
                };
                if work.capture {
                    capture = Some(gpu.read_back()?);
                }
                gpu.present()?;
                Ok(Some(drawn))
            });
            match frame {
                Ok(Some(drawn)) => {
                    presented = true;
                    on_screen = drawn.images > 0;
                    rects_drawn = gpu.bitmaps_drawn();
                    share_drawn = share;
                    stats.presents += 1;
                    if track.is_some() {
                        let micros = u32::try_from(drawn.elapsed.as_micros()).unwrap_or(u32::MAX);
                        stats.last_render_us = micros;
                        stats.max_render_us = stats.max_render_us.max(micros);
                        track_images = drawn.images;
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    failure = Some(error.code().0);
                    capture = None;
                }
            }
        }

        (stats.events, stats.images) = if bound {
            (queued, rects_drawn)
        } else {
            (track_events, track_images)
        };
        let mut state = shared.lock();
        state.stats = stats;
        state.failure = failure;
        if work.capture {
            state.capture_result = Some(capture);
            shared.done.notify_all();
        }
        drop(state);
        let rising =
            failure.is_none() && (on_screen || rects_drawn > 0) && share != motion.target();
        pace = if rising && presented {
            Pace::Presented
        } else if rising {
            Pace::Frame
        } else if failure.is_some() || (track.is_none() && bitmap_boundary.is_none()) {
            Pace::Idle
        } else {
            match schedule.next_with(now, &work.clock, bitmap_boundary) {
                Next::Never => Pace::Idle,
                Next::EveryFrame if presented => Pace::Presented,
                Next::EveryFrame => Pace::Frame,
                Next::Boundary { at_ms, wall } => {
                    let cap = Instant::now() + MAX_SLEEP;
                    let due = work
                        .clock_stamp
                        .checked_add(wall)
                        .map(|due| due.checked_sub(LEAD).unwrap_or(due));
                    match due {
                        Some(deadline) if deadline <= cap => Pace::Boundary {
                            deadline,
                            at_ms: Some(at_ms),
                        },
                        _ => Pace::Boundary {
                            deadline: cap,
                            at_ms: None,
                        },
                    }
                }
            }
        };
    }
}

#[derive(Default)]
struct Drawn {
    images: u32,
    /// libass render + upload + draw (not the present).
    elapsed: Duration,
}

struct Atlas {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    width: u32,
    height: u32,
}

impl Atlas {
    fn new(device: &ID3D11Device, (width, height): (u32, u32)) -> Result<Self> {
        let mut texture = None;
        let mut view = None;
        // SAFETY: valid descriptor and live output slots; no initial data.
        unsafe {
            device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: width,
                    Height: height,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                    MiscFlags: 0,
                },
                None,
                Some(&mut texture),
            )?;
            let texture: ID3D11Texture2D = texture.ok_or_else(fail)?;
            crate::memledger::track_texture(&texture, crate::memledger::SUBTITLES)?;
            device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            Ok(Atlas {
                texture,
                view: view.ok_or_else(fail)?,
                width,
                height,
            })
        }
    }
}

fn fail() -> Error {
    Error::from_hresult(windows::core::HRESULT(E_FAIL))
}

/// One rectangle of the visible image subtitle event.
struct Bitmap {
    view: ID3D11ShaderResourceView,
    /// Position and size in canvas pixels.
    source: (i32, i32, u32, u32),
    /// Where it is drawn: x, y, width, height in frame pixels.
    rect: [f32; 4],
    /// Its rows that show anything (`bitmap::Rect::shown_rows`).
    shown_rows: Vec<(u32, u32)>,
}

impl Bitmap {
    /// The quad of its rows between `top` and `bottom` (pixels below its top edge), `offset` pixels
    /// from its place: see `shaders/sub_rgba_ps.hlsl` for the last two fields.
    fn quad(&self, (top, bottom): (f32, f32), offset: f32) -> Instance {
        let [x, y, w, h] = self.rect;
        Instance {
            rect: [x, y + top + offset, w, bottom - top],
            atlas: [0.0, top],
            color: [1.0 / w.max(1.0), 1.0 / h.max(1.0), 0.0, 0.0],
        }
    }

    /// The rows that show anything, as pixels below its top edge.
    fn shown(&self) -> impl Iterator<Item = (f32, f32)> {
        let scale = self.rect[3] / self.source.3.max(1) as f32;
        self.shown_rows.iter().map(move |&(top, bottom)| {
            ((top as f32 * scale).floor(), (bottom as f32 * scale).ceil())
        })
    }

    fn is_drawn(&self) -> bool {
        self.rect[2] >= 1.0 && self.rect[3] >= 1.0
    }
}

/// Device, swap chain and the quad pipeline. Lives on the render thread after `create`.
struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain2,
    /// Frame-latency waitable object (owned), or invalid when the swap chain gave none.
    latency: HANDLE,
    signals: FrameSignals,
    target: Option<ID3D11RenderTargetView>,
    vertex_shader: ID3D11VertexShader,
    pixel_shader: ID3D11PixelShader,
    /// Image subtitle quads: samples an RGBA texture instead of the coverage atlas.
    rgba_shader: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    /// The visible image subtitle event, drawn first in every frame.
    bitmaps: Vec<Bitmap>,
    input_layout: ID3D11InputLayout,
    blend: ID3D11BlendState,
    rasterizer: ID3D11RasterizerState,
    constants: ID3D11Buffer,
    atlas: Atlas,
    instance_buffer: Option<ID3D11Buffer>,
    instance_capacity: usize,
    width: u32,
    height: u32,
    /// How far this frame's subtitles rise above the player's controls.
    raised: Raised,
    // Per-frame batching state.
    /// The mapped atlas of the open batch: first byte and row pitch.
    mapped: Option<(*mut u8, usize)>,
    shelves: Shelves,
    pending: Vec<Instance>,
    /// Sizes of this frame's images, to size the atlas for the next frame when one batch was not enough.
    sizes: Vec<(u32, u32)>,
    batches: u32,
    _device_lifetime: Arc<crate::lifecycle::Device>,
}

// SAFETY: `create` builds the value and hands it to the render thread, which is its only user from
// then on. Direct3D 11 devices and DXGI swap chains are free-threaded; the immediate context and the
// mapped pointer are only used by that one thread.
unsafe impl Send for Gpu {}

impl Drop for Gpu {
    fn drop(&mut self) {
        // Private context: unbind back buffer, atlas and bitmap views before releasing them.
        // SAFETY: drop runs once while `self.context` is still owned; ClearState and Flush take no pointers.
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
        if !self.latency.is_invalid() {
            // SAFETY: the handle came from GetFrameLatencyWaitableObject and is closed once.
            let _ = unsafe { CloseHandle(self.latency) };
        }
    }
}

impl Gpu {
    fn new(driver: D3D_DRIVER_TYPE, width: u32, height: u32) -> Result<Self> {
        if cfg!(bale_grain_no_shaders) {
            return Err(E_NOTIMPL.into());
        }
        let mut device = None;
        let mut context = None;
        // SAFETY: no adapter or software module; out-pointers are live local COM slots.
        unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device: ID3D11Device = device.ok_or_else(fail)?;
        let context: ID3D11DeviceContext = context.ok_or_else(fail)?;
        let flags = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: BUFFER_COUNT,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            // Transparent where nothing is drawn, so the video shows through.
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: flags.0 as u32,
        };
        // SAFETY: live device; the descriptor outlives the call.
        let swap_chain: IDXGISwapChain2 = unsafe {
            let factory: IDXGIFactory2 = device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            factory
                .CreateSwapChainForComposition(&device, &desc, None)?
                .cast()?
        };
        crate::memledger::track_swap_chain(&swap_chain, crate::memledger::SUBTITLES)?;
        // SAFETY: a waitable swap chain; the returned handle is ours to close (see Drop).
        let latency = unsafe { swap_chain.GetFrameLatencyWaitableObject() };

        let per_instance =
            |name: &'static std::ffi::CStr, format, offset| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: PCSTR(name.as_ptr().cast()),
                SemanticIndex: 0,
                Format: format,
                InputSlot: 0,
                AlignedByteOffset: offset,
                InputSlotClass: D3D11_INPUT_PER_INSTANCE_DATA,
                InstanceDataStepRate: 1,
            };
        let elements = [
            per_instance(c"RECT", DXGI_FORMAT_R32G32B32A32_FLOAT, 0),
            per_instance(c"ATLAS", DXGI_FORMAT_R32G32_FLOAT, 16),
            per_instance(c"COLOR", DXGI_FORMAT_R32G32B32A32_FLOAT, 24),
        ];
        let mut blend_desc = D3D11_BLEND_DESC::default();
        // Premultiplied "over": the images already carry colour times alpha.
        blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let rasterizer_desc = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_NONE,
            DepthClipEnable: true.into(),
            ..Default::default()
        };
        let mut vertex_shader = None;
        let mut pixel_shader = None;
        let mut rgba_shader = None;
        let mut sampler = None;
        let mut input_layout = None;
        let mut blend = None;
        let mut rasterizer = None;
        let mut constants = None;
        // SAFETY: descriptors, bytecode and output slots stay live for these synchronous calls.
        unsafe {
            device.CreateVertexShader(VERTEX_SHADER, None, Some(&mut vertex_shader))?;
            device.CreatePixelShader(PIXEL_SHADER, None, Some(&mut pixel_shader))?;
            device.CreatePixelShader(RGBA_PIXEL_SHADER, None, Some(&mut rgba_shader))?;
            // Image subtitles are scaled from their canvas to the video rectangle.
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            device.CreateInputLayout(&elements, VERTEX_SHADER, Some(&mut input_layout))?;
            device.CreateBlendState(&blend_desc, Some(&mut blend))?;
            device.CreateRasterizerState(&rasterizer_desc, Some(&mut rasterizer))?;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<[f32; 4]>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut constants),
            )?;
        }
        let constants = constants.ok_or_else(fail)?;
        crate::memledger::track_buffer(&constants, crate::memledger::SUBTITLES)?;
        let gpu = Gpu {
            _device_lifetime: crate::lifecycle::Device::track(&device),
            atlas: Atlas::new(&device, ATLAS_START)?,
            device,
            context,
            swap_chain,
            latency,
            signals: FrameSignals::default(),
            target: None,
            vertex_shader: vertex_shader.ok_or_else(fail)?,
            pixel_shader: pixel_shader.ok_or_else(fail)?,
            rgba_shader: rgba_shader.ok_or_else(fail)?,
            sampler: sampler.ok_or_else(fail)?,
            bitmaps: Vec::new(),
            input_layout: input_layout.ok_or_else(fail)?,
            blend: blend.ok_or_else(fail)?,
            rasterizer: rasterizer.ok_or_else(fail)?,
            constants,
            instance_buffer: None,
            instance_capacity: 0,
            width,
            height,
            raised: Raised::default(),
            mapped: None,
            shelves: Shelves::new(0, 0),
            pending: Vec::new(),
            sizes: Vec::new(),
            batches: 0,
        };
        gpu.update_constants();
        Ok(gpu)
    }

    fn update_constants(&self) {
        let scale = [2.0 / self.width as f32, 2.0 / self.height as f32, 0.0, 0.0];
        // SAFETY: the buffer holds exactly these 16 bytes; the copy is synchronous.
        unsafe {
            self.context
                .UpdateSubresource(&self.constants, 0, None, scale.as_ptr().cast(), 0, 0);
        }
    }

    /// Takes the frame-latency signals of the frames presented so far, waiting up to `timeout_ms` for
    /// each. The last one says that the swap chain wants the next frame (about one vsync after a present).
    fn take_signals(&mut self, timeout_ms: u32) {
        let latency = self.latency;
        if !latency.is_invalid() {
            // SAFETY: an owned, live handle.
            self.signals
                .take(|| unsafe { WaitForSingleObject(latency, timeout_ms) } == WAIT_OBJECT_0);
        }
    }

    /// Resizes the buffers and sets the inverse composition scale, so one buffer pixel is one
    /// physical pixel whatever scale XAML applies to the panel.
    fn set_layout(&mut self, layout: &Layout) -> Result<()> {
        // SAFETY: live interfaces on their owning thread. Every reference to the back buffer is
        // released (ours, and the context's via ClearState + Flush) before ResizeBuffers.
        unsafe {
            if (layout.width, layout.height) != (self.width, self.height) {
                self.target = None;
                self.context.ClearState();
                self.context.Flush();
                self.swap_chain.ResizeBuffers(
                    BUFFER_COUNT,
                    layout.width,
                    layout.height,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
                )?;
                crate::memledger::track_swap_chain(&self.swap_chain, crate::memledger::SUBTITLES)?;
                self.width = layout.width;
                self.height = layout.height;
                self.update_constants();
            }
            self.swap_chain.SetMatrixTransform(&DXGI_MATRIX_3X2_F {
                _11: 1.0 / layout.scale_x,
                _22: 1.0 / layout.scale_y,
                ..Default::default()
            })
        }
    }

    /// Replaces the image subtitle textures with those of `event`: one immutable premultiplied
    /// RGBA texture per rectangle. `None` only releases the old ones.
    fn upload_bitmaps(&mut self, event: Option<&BitmapEvent>) -> Result<()> {
        self.bitmaps.clear();
        for rect in event.map_or(&[][..], |event| &event.rects) {
            let rgba = rect.rgba();
            let mut texture = None;
            let mut view = None;
            // SAFETY: valid descriptor and live output slots; `rgba` holds `h` rows of `w * 4`
            // bytes and outlives the call, which copies it.
            unsafe {
                self.device.CreateTexture2D(
                    &D3D11_TEXTURE2D_DESC {
                        Width: rect.w,
                        Height: rect.h,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        Usage: D3D11_USAGE_IMMUTABLE,
                        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                        CPUAccessFlags: 0,
                        MiscFlags: 0,
                    },
                    Some(&D3D11_SUBRESOURCE_DATA {
                        pSysMem: rgba.as_ptr().cast(),
                        SysMemPitch: rect.w * 4,
                        SysMemSlicePitch: 0,
                    }),
                    Some(&mut texture),
                )?;
                let texture: ID3D11Texture2D = texture.ok_or_else(fail)?;
                crate::memledger::track_texture(&texture, crate::memledger::SUBTITLES)?;
                self.device
                    .CreateShaderResourceView(&texture, None, Some(&mut view))?;
            }
            self.bitmaps.push(Bitmap {
                view: view.ok_or_else(fail)?,
                source: (rect.x, rect.y, rect.w, rect.h),
                rect: [0.0; 4],
                shown_rows: rect.shown_rows(),
            });
        }
        Ok(())
    }

    /// Positions the uploaded rectangles of `event` for `layout`.
    fn place_bitmaps(&mut self, event: &BitmapEvent, layout: &Layout) {
        let placement = event.placement(layout);
        for bitmap in &mut self.bitmaps {
            let (x, y, w, h) = bitmap.source;
            bitmap.rect = placement.rect(x, y, w, h);
        }
    }

    /// Image subtitle rectangles in a drawn frame.
    fn bitmaps_drawn(&self) -> u32 {
        self.bitmaps
            .iter()
            .filter(|bitmap| bitmap.is_drawn())
            .count() as u32
    }

    /// The image subtitles' quads, with the bitmap each is cut from: one per picture, or one per
    /// line of text in it while some of them stand above the player's controls.
    fn bitmap_quads(&self) -> (Vec<usize>, Vec<Instance>) {
        let drawn = || {
            let bitmaps = self.bitmaps.iter().enumerate();
            bitmaps.filter(|(_, bitmap)| bitmap.is_drawn())
        };
        if self.raised.is_at_rest() {
            return drawn()
                .map(|(at, bitmap)| (at, bitmap.quad((0.0, bitmap.rect[3]), 0.0)))
                .unzip();
        }
        let lines: Vec<(usize, (f32, f32))> = drawn()
            .flat_map(|(at, bitmap)| bitmap.shown().map(move |rows| (at, rows)))
            .collect();
        let pieces: Vec<(f32, f32)> = lines
            .iter()
            .map(|&(at, (top, bottom))| {
                let y = self.bitmaps[at].rect[1];
                (y + top, y + bottom)
            })
            .collect();
        let offsets = self.raised.offsets(&pieces, self.height as f32);
        lines
            .into_iter()
            .zip(offsets)
            .map(|((at, rows), offset)| (at, self.bitmaps[at].quad(rows, offset)))
            .unzip()
    }

    /// Draws the image subtitles and leaves the pipeline set for the libass quads that go on top.
    fn draw_bitmaps(&mut self) -> Result<()> {
        let (sources, quads) = self.bitmap_quads();
        if quads.is_empty() {
            return Ok(());
        }
        self.bind_instances(&quads)?;
        // SAFETY: live interfaces on their owning thread; the binding arrays outlive the calls,
        // and `quad` is inside the buffer just bound.
        unsafe {
            let context = &self.context;
            context.PSSetShader(&self.rgba_shader, None);
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            for (quad, &at) in sources.iter().enumerate() {
                context.PSSetShaderResources(0, Some(&[Some(self.bitmaps[at].view.clone())]));
                context.DrawInstanced(4, 1, 0, quad as u32);
            }
            context.PSSetShader(&self.pixel_shader, None);
        }
        Ok(())
    }

    /// Binds the pipeline, clears the back buffer to transparent and draws the image subtitles.
    fn begin_frame(&mut self) -> Result<()> {
        // SAFETY: live interfaces on their owning thread; slices and descriptors outlive the calls.
        unsafe {
            let target = match &self.target {
                Some(target) => target.clone(),
                None => {
                    // With a flip swap chain buffer 0 is always the current back buffer.
                    let buffer: ID3D11Texture2D = self.swap_chain.GetBuffer(0)?;
                    let mut target = None;
                    self.device
                        .CreateRenderTargetView(&buffer, None, Some(&mut target))?;
                    self.target.insert(target.ok_or_else(fail)?).clone()
                }
            };
            let context = &self.context;
            context.ClearRenderTargetView(&target, &[0.0; 4]);
            // A present unbinds the target, so it is bound again for every frame.
            context.OMSetRenderTargets(Some(&[Some(target)]), None);
            context.OMSetBlendState(&self.blend, None, u32::MAX);
            context.RSSetState(&self.rasterizer);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.width as f32,
                Height: self.height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.IASetInputLayout(&self.input_layout);
            context.VSSetShader(&self.vertex_shader, None);
            context.VSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.PSSetShader(&self.pixel_shader, None);
        }
        self.sizes.clear();
        self.batches = 0;
        self.draw_bitmaps()
    }

    /// Copies one image's coverage into the atlas and queues its quad, `offset` pixels from its
    /// place, drawing the open batch first when the atlas is full.
    fn push(&mut self, image: &Image, offset: f32) -> Result<()> {
        let (w, h) = (image.w as u32, image.h as u32);
        self.sizes.push((w, h));
        if w > self.atlas.width || h > self.atlas.height {
            let size = atlas_size_for(&[(w, h)], (self.atlas.width, self.atlas.height));
            if w > size.0 || h > size.1 {
                // Larger than any atlas (a frame beyond 4096 px): leave it out.
                return Ok(());
            }
            self.flush()?;
            self.atlas = Atlas::new(&self.device, size)?;
        }
        let mut at = self.open_batch()?.place(w, h);
        if at.is_none() {
            self.flush()?;
            at = self.open_batch()?.place(w, h);
        }
        let ((x, y), (data, pitch)) = at.zip(self.mapped).ok_or_else(fail)?;
        for row in 0..image.h {
            let source = image.row(row);
            // SAFETY: the shelf packer keeps `(x, y)..(x + w, y + h)` inside the mapped atlas, whose
            // rows are `pitch >= width` bytes apart.
            unsafe {
                let target = data.add((y as usize + row as usize) * pitch + x as usize);
                std::ptr::copy_nonoverlapping(source.as_ptr(), target, source.len());
            }
        }
        self.pending.push(Instance {
            rect: [
                image.dst_x as f32,
                image.dst_y as f32 + offset,
                w as f32,
                h as f32,
            ],
            atlas: [x as f32, y as f32],
            color: premultiplied(image.color),
        });
        Ok(())
    }

    /// Maps the atlas for a new batch unless one is open.
    fn open_batch(&mut self) -> Result<&mut Shelves> {
        if self.mapped.is_none() {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: a dynamic texture on its owning thread; DISCARD because every batch rewrites
            // all the texels it reads.
            unsafe {
                self.context.Map(
                    &self.atlas.texture,
                    0,
                    D3D11_MAP_WRITE_DISCARD,
                    0,
                    Some(&mut mapped),
                )?;
            }
            if mapped.pData.is_null() || (mapped.RowPitch as usize) < self.atlas.width as usize {
                // SAFETY: mapped just above.
                unsafe { self.context.Unmap(&self.atlas.texture, 0) };
                return Err(fail());
            }
            self.mapped = Some((mapped.pData.cast(), mapped.RowPitch as usize));
            self.shelves = Shelves::new(self.atlas.width, self.atlas.height);
        }
        Ok(&mut self.shelves)
    }

    /// Draws the open batch: unmaps the atlas, uploads the instances, one instanced draw.
    fn flush(&mut self) -> Result<()> {
        if self.mapped.take().is_some() {
            // SAFETY: mapped by `open_batch`.
            unsafe { self.context.Unmap(&self.atlas.texture, 0) };
        }
        if self.pending.is_empty() {
            return Ok(());
        }
        let pending = std::mem::take(&mut self.pending);
        self.bind_instances(&pending)?;
        // SAFETY: live interfaces on their owning thread; the bound buffer holds the instances.
        unsafe {
            self.context
                .PSSetShaderResources(0, Some(&[Some(self.atlas.view.clone())]));
            self.context.DrawInstanced(4, pending.len() as u32, 0, 0);
        }
        // Keeps the allocation for the next batch.
        self.pending = pending;
        self.pending.clear();
        self.batches += 1;
        Ok(())
    }

    /// Copies `instances` into the instance buffer (grown when too small) and binds it.
    fn bind_instances(&mut self, instances: &[Instance]) -> Result<()> {
        if self.instance_buffer.is_none() || self.instance_capacity < instances.len() {
            let capacity = instances.len().next_power_of_two().max(256);
            let bytes = u32::try_from(capacity * size_of::<Instance>()).map_err(|_| fail())?;
            let mut buffer = None;
            // SAFETY: valid descriptor and live output slot; no initial data.
            unsafe {
                self.device.CreateBuffer(
                    &D3D11_BUFFER_DESC {
                        ByteWidth: bytes,
                        Usage: D3D11_USAGE_DYNAMIC,
                        BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                        ..Default::default()
                    },
                    None,
                    Some(&mut buffer),
                )?;
            }
            let buffer = buffer.ok_or_else(fail)?;
            crate::memledger::track_buffer(&buffer, crate::memledger::SUBTITLES)?;
            self.instance_buffer = Some(buffer);
            self.instance_capacity = capacity;
        }
        let buffer = self.instance_buffer.clone().ok_or_else(fail)?;
        // SAFETY: live interfaces on their owning thread. The mapped buffer holds at least
        // `instances.len()` instances; the binding arrays are locals that outlive the calls.
        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            if !mapped.pData.is_null() {
                std::ptr::copy_nonoverlapping(
                    instances.as_ptr(),
                    mapped.pData.cast(),
                    instances.len(),
                );
            }
            self.context.Unmap(&buffer, 0);
            if mapped.pData.is_null() {
                return Err(fail());
            }
            let stride = size_of::<Instance>() as u32;
            let offset = 0u32;
            let buffer = Some(buffer);
            self.context
                .IASetVertexBuffers(0, 1, Some(&buffer), Some(&stride), Some(&offset));
        }
        Ok(())
    }

    /// Draws what is queued; when the frame needed several batches the atlas grows for the next one.
    fn end_frame(&mut self) -> Result<()> {
        self.flush()?;
        if self.batches > 1 {
            let current = (self.atlas.width, self.atlas.height);
            let size = atlas_size_for(&self.sizes, current);
            if size != current {
                self.atlas = Atlas::new(&self.device, size)?;
            }
        }
        Ok(())
    }

    /// Renders `track` at `now_ms` and draws its images into the back buffer. `None` when libass
    /// reports no change and `force` is off: nothing was drawn, there is nothing to present.
    fn draw_track(
        &mut self,
        session: &Session,
        track: &Track<'_>,
        now_ms: i64,
        force: bool,
    ) -> Result<Option<Drawn>> {
        let start = Instant::now();
        let mut drawn = None;
        let images = session.render(track, now_ms, force, |images| {
            drawn = Some(self.draw_images(images));
        });
        match drawn {
            None => return Ok(None),
            Some(Err(error)) => {
                let _ = self.flush();
                return Err(error);
            }
            Some(Ok(())) => self.end_frame()?,
        }
        Ok(Some(Drawn {
            images,
            elapsed: start.elapsed(),
        }))
    }

    /// A new frame with `images` in it; none are left when a line has just gone.
    fn draw_images(&mut self, images: Images<'_>) -> Result<()> {
        self.begin_frame()?;
        let offsets = if self.raised.is_at_rest() {
            Vec::new()
        } else {
            let edges = |image: &Image| (image.dst_y as f32, (image.dst_y + image.h) as f32);
            let pieces: Vec<(f32, f32)> = images.map(edges).collect();
            self.raised.offsets(&pieces, self.height as f32)
        };
        for (at, image) in images.enumerate() {
            self.push(image, offsets.get(at).copied().unwrap_or(0.0))?;
        }
        Ok(())
    }

    /// A frame without libass images: transparent but for the image subtitles.
    fn draw_empty(&mut self) -> Result<()> {
        self.begin_frame()
    }

    fn present(&mut self) -> Result<()> {
        // SAFETY: live swap chain on its owning thread. Sync interval 1: one frame per vsync.
        unsafe { self.swap_chain.Present(1, DXGI_PRESENT(0)) }.ok()?;
        self.signals.presented();
        Ok(())
    }

    /// Copies the drawn (not yet presented) back buffer out.
    fn read_back(&mut self) -> Result<Capture> {
        let (width, height) = (self.width, self.height);
        let mut bgra = vec![0u8; width as usize * height as usize * 4];
        // SAFETY: live interfaces on their owning thread; the staging texture matches the back
        // buffer, and each mapped row has at least `width * 4` readable bytes.
        unsafe {
            let buffer: ID3D11Texture2D = self.swap_chain.GetBuffer(0)?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            buffer.GetDesc(&mut desc);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            desc.MiscFlags = 0;
            let mut staging = None;
            self.device
                .CreateTexture2D(&desc, None, Some(&mut staging))?;
            let staging: ID3D11Texture2D = staging.ok_or_else(fail)?;
            crate::memledger::track_texture(&staging, crate::memledger::SUBTITLES)?;
            self.context.CopyResource(&staging, &buffer);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let row_bytes = width as usize * 4;
            let readable = !mapped.pData.is_null() && mapped.RowPitch as usize >= row_bytes;
            if readable {
                for (y, row) in bgra.chunks_exact_mut(row_bytes).enumerate() {
                    let source = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                    std::ptr::copy_nonoverlapping(source, row.as_mut_ptr(), row_bytes);
                }
            }
            self.context.Unmap(&staging, 0);
            if !readable {
                return Err(fail());
            }
        }
        Ok(Capture {
            width,
            height,
            bgra,
        })
    }
}
