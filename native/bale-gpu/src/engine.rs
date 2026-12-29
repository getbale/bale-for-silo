//! The film's IMFMediaEngine: opened on our own D3D11 device in rendering mode, where the engine presents into its own
//! composition swap chain; [`crate::engine_session`] drives it. Reports hold only step names and HRESULTs, never the URL or
//! the system's error text.
//!
//! `Input::Source` plays a caller-supplied COM object (FFmpegInteropX's MediaStreamSource): it must expose
//! `IMFMediaSource`, which an `IMFMediaEngineExtension` hands to the engine for a private URL, as Chromium's
//! MediaFoundationRenderer does (media/renderers/win/media_engine_extension.cc).

use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(feature = "debug-probes")]
use std::sync::{PoisonError, TryLockError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL};
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_FORMAT_SUPPORT_RENDER_TARGET, D3D11_FORMAT_SUPPORT_TEXTURE2D,
    D3D11_FORMAT_SUPPORT_VIDEO_PROCESSOR_OUTPUT, D3D11_SDK_VERSION, D3D11CreateDevice,
    ID3D11Device,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::Win32::Media::MediaFoundation::{
    CLSID_MFMediaEngineClassFactory, IMFAsyncCallback, IMFAsyncResult, IMFAttributes,
    IMFByteStream, IMFDXGIDeviceManager, IMFGetService, IMFMediaEngine, IMFMediaEngineClassFactory,
    IMFMediaEngineEx, IMFMediaEngineExtension, IMFMediaEngineExtension_Impl, IMFMediaEngineNotify,
    IMFMediaEngineNotify_Impl, IMFMediaSource, IMFMediaSourceEx, MF_BYTESTREAM_CONTENT_TYPE,
    MF_E_UNEXPECTED, MF_MEDIA_ENGINE_CALLBACK, MF_MEDIA_ENGINE_CANPLAY,
    MF_MEDIA_ENGINE_CANPLAY_MAYBE, MF_MEDIA_ENGINE_DXGI_MANAGER, MF_MEDIA_ENGINE_EXTENSION,
    MF_MEDIA_ENGINE_STATISTIC, MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, MF_MEDIASOURCE_SERVICE,
    MF_OBJECT_MEDIASOURCE, MF_OBJECT_TYPE, MFARGB, MFCreateAsyncResult, MFCreateAttributes,
    MFCreateDXGIDeviceManager, MFCreateMFByteStreamOnStreamEx, MFInvokeCallback,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::SetEvent;
use windows::core::PCWSTR;
use windows::core::{BOOL, BSTR, GUID, HRESULT, IUnknown, Interface, OutRef, Ref, implement};

use crate::engine_open::{Answer, GiveUp, Outcome};
use crate::engine_target::Target;

pub(crate) const MF_VERSION: u32 = 0x0002_0070; // MF_SDK_VERSION 2 << 16 | MF_API_VERSION 0x70
/// How long a caller that cannot end the open itself lets it wait.
pub(crate) const OPEN_TIMEOUT: Duration = Duration::from_secs(20);

// combase.dll: windows-rs links CoCreateInstance from ole32.dll.
#[link(name = "combase", kind = "raw-dylib")]
unsafe extern "system" {
    fn CoCreateInstance(
        clsid: *const GUID,
        outer: *mut core::ffi::c_void,
        context: u32,
        iid: *const GUID,
        instance: *mut *mut core::ffi::c_void,
    ) -> HRESULT;
}

/// QueryPerformanceCounter in milliseconds (counter × 1000 / frequency): the clock of the frame observer's
/// records (`frames`) and the FFmpegInteropX fork's per-frame log lines, so the debug frame log
/// joins them on time. NaN if QPC fails (never on Windows XP and later).
pub(crate) fn qpc_ms() -> f64 {
    static SCALE: OnceLock<f64> = OnceLock::new();
    let scale = *SCALE.get_or_init(|| {
        let mut frequency = 0;
        // SAFETY: the out-pointer is a valid local.
        match unsafe { QueryPerformanceFrequency(&mut frequency) } {
            Ok(()) if frequency > 0 => 1000.0 / frequency as f64,
            _ => f64::NAN,
        }
    });
    let mut counter = 0;
    // SAFETY: the out-pointer is a valid local.
    match unsafe { QueryPerformanceCounter(&mut counter) } {
        Ok(()) => counter as f64 * scale,
        Err(_) => f64::NAN,
    }
}

/// The engine for readers on other threads that must not take the session lock: the debug frame observer's
/// sample callback (`frames`) and this engine's own event callback, for the debug frame log. `Session::close`
/// holds the session lock across Shutdown, so a sample callback waiting for it could hold up the media source
/// that Shutdown tears down. Empty until a debug caller fills it (`Session::frame_clock`,
/// `Session::set_frame_log`); `close` empties it before Shutdown, waiting for a reader inside the engine, so no
/// reader calls the engine during or after Shutdown. The event callback only tries the lock (`try_position`), so
/// a sample callback that holds it while waiting for the engine can never wait on that callback in turn. Filled,
/// it makes a reference cycle (engine → its callback → `Shared` → engine) that `close` ends; every session is
/// closed (`SessionHandle`'s drop).
#[cfg(feature = "debug-probes")]
#[derive(Default)]
pub(crate) struct EngineClock(Mutex<Option<ClockEngine>>);

/// IMFMediaEngine, readable from the clock's threads.
#[cfg(feature = "debug-probes")]
struct ClockEngine(IMFMediaEngine);

// SAFETY: the Media Engine is free-threaded (Bale already calls one engine from the UI, poll and engine
// threads). The clock only reads its time and state, under the clock's lock.
#[cfg(feature = "debug-probes")]
unsafe impl Send for ClockEngine {}

#[cfg(feature = "debug-probes")]
impl EngineClock {
    /// Fills (or, before Shutdown, empties) the clock; waits for a reader inside the engine.
    pub(crate) fn set(&self, engine: Option<&IMFMediaEngine>) {
        // A poisoned lock still holds the engine: always replace it, or close could not end the cycle.
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *slot = engine.cloned().map(ClockEngine);
    }

    /// The engine's current time in seconds, for the engine's own event callback; None while empty, not
    /// finite, or when the clock stays busy. Never waits for the lock: the engine may call back while it holds
    /// its own lock, and a sample callback holding the clock may be waiting for that engine lock, so after a
    /// few tries it gives up instead.
    pub(crate) fn try_position(&self) -> Option<f64> {
        for _ in 0..32 {
            match self.0.try_lock() {
                Ok(slot) => {
                    let ClockEngine(engine) = slot.as_ref()?;
                    // SAFETY: a live engine; close empties the slot (under this lock) before Shutdown.
                    let seconds = unsafe { engine.GetCurrentTime() };
                    return seconds.is_finite().then_some(seconds);
                }
                Err(TryLockError::WouldBlock) => std::thread::yield_now(),
                Err(TryLockError::Poisoned(_)) => return None,
            }
        }
        None
    }

    /// The engine's current time in seconds and whether it is playing, as film_order/watch.rs has it of
    /// the player's film: not paused, seeking, ended or waiting for data (ready state below
    /// HAVE_FUTURE_DATA). None while empty or with a time that is not finite.
    pub(crate) fn read(&self) -> Option<(f64, bool)> {
        let slot = self.0.lock().ok()?;
        let ClockEngine(engine) = slot.as_ref()?;
        // SAFETY: a live engine; close empties the slot (under this lock) before Shutdown.
        unsafe {
            let seconds = engine.GetCurrentTime();
            let playing = !engine.IsPaused().as_bool()
                && !engine.IsSeeking().as_bool()
                && !engine.IsEnded().as_bool()
                && engine.GetReadyState() >= 3;
            seconds.is_finite().then_some((seconds, playing))
        }
    }
}

/// Events kept with their parameters for the close report.
const RECENT_EVENTS: usize = 64;

/// State the engine's callback writes from its own threads.
pub(crate) struct Shared {
    clock: Instant,
    can_play: AtomicBool,
    error: AtomicBool,
    ended: AtomicBool,
    first_frame: AtomicBool,
    events: Mutex<Vec<(u32, u128)>>,
    /// The last `RECENT_EVENTS` events with both parameters (progress/timeupdate omitted), for the close report: a
    /// restart loop late in playback is past the first-400 list above.
    recent: Mutex<std::collections::VecDeque<(u32, usize, u32, u128)>>,
    pub(crate) playback_events: Mutex<crate::engine_events::PlaybackEvents>,
    /// Object types the extension was asked for (source input only).
    extension_requests: Mutex<Vec<i32>>,
    /// The engine for debug readers that must not take the session lock.
    #[cfg(feature = "debug-probes")]
    pub(crate) engine_clock: EngineClock,
    /// Debug frame log (`Session::set_frame_log`): each playback event also records the engine position.
    #[cfg(feature = "debug-probes")]
    pub(crate) frame_log: AtomicBool,
    /// Debug notify log (`NOTIFY_LOG`): every event but timeupdate/progress, drained as log lines on the poll.
    #[cfg(feature = "debug-probes")]
    pub(crate) notify_ring: Mutex<NotifyRing>,
}

/// Debug notify log switch, process-wide (memory only, default off): while on, `EventNotify` records every event
/// except TIMEUPDATE (18) and PROGRESS (2) of every session, open or opened later
/// (`bale_gpu_engine_notify_log`, `Session::notify_lines`).
#[cfg(feature = "debug-probes")]
pub(crate) static NOTIFY_LOG: AtomicBool = AtomicBool::new(false);

/// Notify records the poll has not drained yet; the oldest are dropped (and counted) past this.
#[cfg(feature = "debug-probes")]
const NOTIFY_RING: usize = 512;

/// One `EventNotify` call: id, both parameters and QPC milliseconds.
#[cfg(feature = "debug-probes")]
#[derive(Clone, Copy)]
pub(crate) struct NotifyRecord {
    pub(crate) event: u32,
    pub(crate) param1: usize,
    pub(crate) param2: u32,
    pub(crate) qpc_ms: f64,
}

#[cfg(feature = "debug-probes")]
#[derive(Default)]
pub(crate) struct NotifyRing {
    pub(crate) records: std::collections::VecDeque<NotifyRecord>,
    /// Records dropped since the last drain.
    pub(crate) lost: u32,
}

#[cfg(feature = "debug-probes")]
impl NotifyRing {
    fn push(&mut self, record: NotifyRecord) {
        if self.records.len() == NOTIFY_RING {
            self.records.pop_front();
            self.lost = self.lost.saturating_add(1);
        }
        self.records.push_back(record);
    }
}

/// `engine: notify NAME(id) p1=0x.. p2=0x.. qpc=ms`, the notify log's line for one record.
#[cfg(feature = "debug-probes")]
pub(crate) fn notify_line(record: &NotifyRecord) -> String {
    format!(
        "engine: notify {}({}) p1=0x{:X} p2=0x{:08X} qpc={:.0}",
        event_name(record.event).to_uppercase(),
        record.event,
        record.param1,
        record.param2,
        record.qpc_ms
    )
}

/// `engine: error code=<n> extended=0x........` from the engine's current IMFMediaError, or None without one.
///
/// # Safety
/// `engine` must be alive (not shut down).
#[cfg(feature = "debug-probes")]
pub(crate) unsafe fn error_line(engine: &IMFMediaEngine) -> Option<String> {
    // SAFETY: the engine is alive (caller); GetError returns an owned IMFMediaError or fails.
    let error = unsafe { engine.GetError() }.ok()?;
    // SAFETY: `error` is the owned IMFMediaError GetError just returned; reading its code has no other requirement.
    let code = unsafe { error.GetErrorCode() };
    // SAFETY: same live IMFMediaError as above; the call only reads it.
    let extended = match unsafe { error.GetExtendedErrorCode() } {
        Ok(()) => 0u32,
        Err(error) => error.code().0 as u32,
    };
    Some(format!(
        "engine: error code={code} extended=0x{extended:08X}"
    ))
}

impl Shared {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            clock: Instant::now(),
            can_play: AtomicBool::new(false),
            error: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            first_frame: AtomicBool::new(false),
            events: Mutex::new(Vec::new()),
            recent: Mutex::new(std::collections::VecDeque::with_capacity(RECENT_EVENTS)),
            playback_events: Mutex::new(crate::engine_events::PlaybackEvents::default()),
            extension_requests: Mutex::new(Vec::new()),
            #[cfg(feature = "debug-probes")]
            engine_clock: EngineClock::default(),
            #[cfg(feature = "debug-probes")]
            frame_log: AtomicBool::new(false),
            #[cfg(feature = "debug-probes")]
            notify_ring: Mutex::new(NotifyRing::default()),
        })
    }

    pub(crate) fn ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    pub(crate) fn failed(&self) -> bool {
        self.error.load(Ordering::Acquire)
    }

    pub(crate) fn elapsed_seconds(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }
}

/// What the engine plays.
pub enum Input<'a> {
    /// A public http(s) URL, UTF-16.
    Url(&'a [u16]),
    /// A COM object that should expose `IMFMediaSource`.
    Source(IUnknown),
    /// An authenticated byte stream (a WinRT `IRandomAccessStream`, such as the player's Rust range
    /// stream) and its MIME type, UTF-16: wrapped with `MFCreateMFByteStreamOnStreamEx` and opened with
    /// `SetSourceFromByteStream`, so the system demuxer and decoders (and their HDR/DV path) still apply.
    Stream { stream: IUnknown, mime: &'a [u16] },
}

/// Hands the caller's media source to the engine for any URL (only the private one is ever set).
#[implement(IMFMediaEngineExtension)]
struct SourceExtension {
    source: IMFMediaSource,
    shared: Arc<Shared>,
}

impl IMFMediaEngineExtension_Impl for SourceExtension_Impl {
    fn CanPlayType(
        &self,
        _audio_only: BOOL,
        _mime_type: &BSTR,
    ) -> windows::core::Result<MF_MEDIA_ENGINE_CANPLAY> {
        Ok(MF_MEDIA_ENGINE_CANPLAY_MAYBE)
    }

    fn BeginCreateObject(
        &self,
        _url: &BSTR,
        _byte_stream: Ref<IMFByteStream>,
        kind: MF_OBJECT_TYPE,
        _cancel_cookie: OutRef<IUnknown>,
        callback: Ref<IMFAsyncCallback>,
        state: Ref<IUnknown>,
    ) -> windows::core::Result<()> {
        if let Ok(mut requests) = self.shared.extension_requests.lock() {
            requests.push(kind.0);
        }
        if kind != MF_OBJECT_MEDIASOURCE {
            return Err(MF_E_UNEXPECTED.into());
        }
        // SAFETY: the async result holds its own references to the source, callback and state.
        unsafe {
            let result = MFCreateAsyncResult(&self.source, callback.as_ref(), state.as_ref())?;
            result.SetStatus(HRESULT(0))?;
            MFInvokeCallback(&result)
        }
    }

    fn CancelObjectCreation(&self, _cancel_cookie: Ref<IUnknown>) -> windows::core::Result<()> {
        Ok(())
    }

    fn EndCreateObject(&self, result: Ref<IMFAsyncResult>) -> windows::core::Result<IUnknown> {
        let result = result.ok()?;
        // SAFETY: `result` is the async result created in BeginCreateObject.
        unsafe {
            result.GetStatus()?;
            result.GetObject()
        }
    }
}

#[implement(IMFMediaEngineNotify)]
struct Notify(Arc<Shared>);

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, param1: usize, param2: u32) -> windows::core::Result<()> {
        let shared = &self.0;
        // Debug notify log: a copy into a short ring, never an engine call (the ERROR's IMFMediaError is read on
        // the poll that drains it, Session::notify_lines).
        #[cfg(feature = "debug-probes")]
        if !matches!(event, 2 | 18)
            && NOTIFY_LOG.load(Ordering::Relaxed)
            && let Ok(mut ring) = shared.notify_ring.lock()
        {
            ring.push(NotifyRecord {
                event,
                param1,
                param2,
                qpc_ms: qpc_ms(),
            });
        }
        match event {
            // The engine waits on this handle when created with WAITFORSTABLE_STATE; signal it as the sample does.
            1008 => {
                // SAFETY: for NOTIFYSTABLESTATE, param1 is an event handle owned by the engine.
                let _ = unsafe { SetEvent(HANDLE(param1 as *mut core::ffi::c_void)) };
                return Ok(());
            }
            14 => shared.can_play.store(true, Ordering::Release),
            5 => shared.error.store(true, Ordering::Release),
            19 => shared.ended.store(true, Ordering::Release),
            1009 => shared.first_frame.store(true, Ordering::Release),
            _ => {}
        }
        if matches!(event, 8 | 9 | 12 | 13 | 16 | 17 | 19 | 1005 | 1006) {
            let seconds = shared.elapsed_seconds();
            let qpc_ms = qpc_ms();
            // Debug frame log only, never waiting (EngineClock::try_position); read before taking the ring's
            // lock, which is never held across an engine call.
            #[cfg(feature = "debug-probes")]
            let position = if shared.frame_log.load(Ordering::Acquire) {
                shared.engine_clock.try_position().unwrap_or(f64::NAN)
            } else {
                f64::NAN
            };
            #[cfg(not(feature = "debug-probes"))]
            let position = f64::NAN;
            if let Ok(mut events) = shared.playback_events.lock() {
                events.observe(crate::engine_events::PlaybackEvent {
                    seconds,
                    kind: event,
                    reserved: 0,
                    qpc_ms,
                    position,
                });
            }
        }
        if let Ok(mut events) = shared.events.lock()
            && events.len() < 400
        {
            events.push((event, shared.clock.elapsed().as_millis()));
        }
        if !matches!(event, 2 | 18)
            && let Ok(mut recent) = shared.recent.lock()
        {
            if recent.len() == RECENT_EVENTS {
                recent.pop_front();
            }
            recent.push_back((event, param1, param2, shared.clock.elapsed().as_millis()));
        }
        Ok(())
    }
}

/// A failed step: its name and HRESULT, nothing else.
pub(crate) struct Step(pub &'static str, pub HRESULT);

pub(crate) trait StepResult<T> {
    fn step(self, name: &'static str) -> Result<T, Step>;
}

impl<T> StepResult<T> for windows::core::Result<T> {
    fn step(self, name: &'static str) -> Result<T, Step> {
        self.map_err(|error| Step(name, error.code()))
    }
}

/// Rendering mode (windowless swap chain) instead of frame-server: the engine presents into its own
/// composition swap chain, which `attach` puts on the screen. This is the only IMFMediaEngine mode in which the
/// system keeps the HDR10 / Dolby Vision presentation path.
pub struct Present {
    /// Called once with the swap chain handle (borrowed for the call; the panel opens the surface for itself);
    /// returns an HRESULT.
    pub attach: unsafe extern "C" fn(context: *mut core::ffi::c_void, handle: isize) -> i32,
    pub context: *mut core::ffi::c_void,
    /// Destination rectangle in panel pixels.
    pub width: u32,
    pub height: u32,
}

/// How long to wait for `GetVideoSwapchainHandle` to return a handle after canplay.
const HANDLE_TIMEOUT: Duration = Duration::from_secs(3);

/// An engine that reached canplay with video.
pub(crate) struct Opened {
    pub engine: IMFMediaEngine,
    pub engine_ex: IMFMediaEngineEx,
    // Retain the open's COM references until the caller consumes Opened, also in production sessions.
    _device: ID3D11Device,
    _attributes: IMFAttributes,
    pub width: u32,
    pub height: u32,
}

/// Creates the engine on our own hardware D3D11 device for `input`, waits for canplay and reports
/// each step. `None`: no canplay or no video (already reported). `give_up` ends the wait for canplay; a caller that gave up
/// gets E_ABORT.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn open_engine(
    input: &Input,
    target: Target,
    windowless: bool,
    muted: bool,
    give_up: GiveUp<'_>,
    shared: &Arc<Shared>,
    engine_slot: &mut Option<IMFMediaEngine>,
    device_lifetime: &mut Option<Arc<crate::lifecycle::Device>>,
    report: &mut String,
) -> Result<Option<Opened>, Step> {
    // SAFETY: Media Foundation and D3D11 calls on interfaces this function creates and keeps in locals or the caller's
    // slots for as long as they are used; out-pointers are locals. The caller (this unsafe fn's contract) runs it on
    // the session's MTA worker thread.
    unsafe {
        let mut device: Option<ID3D11Device> = None;
        let mut level = D3D_FEATURE_LEVEL::default();
        // Hardware only, never WARP.
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            Some(&mut level),
            None,
        )
        .step("D3D11CreateDevice")?;
        let device = device.ok_or(Step("D3D11CreateDevice", HRESULT(0x8000_4003u32 as i32)))?;
        *device_lifetime = Some(crate::lifecycle::Device::track(&device));
        #[cfg(feature = "debug-probes")]
        crate::lifecycle::watch_release(&device);
        let _ = writeln!(report, "D3D11 feature level: 0x{:04X}", level.0);
        let format = DXGI_FORMAT(target.dxgi_format() as i32);
        match device.CheckFormatSupport(format) {
            Ok(support) => {
                let has = |flag: i32| support & flag as u32 != 0;
                let _ = writeln!(
                    report,
                    "Format support ({}): 0x{support:08X} texture2d={} render target={} video processor output={}",
                    target.format_name(),
                    has(D3D11_FORMAT_SUPPORT_TEXTURE2D.0),
                    has(D3D11_FORMAT_SUPPORT_RENDER_TARGET.0),
                    has(D3D11_FORMAT_SUPPORT_VIDEO_PROCESSOR_OUTPUT.0)
                );
            }
            Err(error) => {
                let _ = writeln!(
                    report,
                    "Format support ({}): CheckFormatSupport 0x{:08X}",
                    target.format_name(),
                    error.code().0 as u32
                );
            }
        }
        let multithread: ID3D10Multithread = device.cast().step("QI ID3D10Multithread")?;
        let _ = multithread.SetMultithreadProtected(true);

        let mut token = 0u32;
        let mut manager: Option<IMFDXGIDeviceManager> = None;
        MFCreateDXGIDeviceManager(&mut token, &mut manager).step("MFCreateDXGIDeviceManager")?;
        let manager = manager.ok_or(Step(
            "MFCreateDXGIDeviceManager",
            HRESULT(0x8000_4003u32 as i32),
        ))?;
        manager.ResetDevice(&device, token).step("ResetDevice")?;

        let mut attributes: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attributes, 3).step("MFCreateAttributes")?;
        let attributes =
            attributes.ok_or(Step("MFCreateAttributes", HRESULT(0x8000_4003u32 as i32)))?;
        let notify: IMFMediaEngineNotify = Notify(Arc::clone(shared)).into();
        let url = match input {
            Input::Url(url) => BSTR::from_wide(url),
            // A name hint only: the content type below decides the demuxer.
            Input::Stream { mime, .. } => {
                BSTR::from(if String::from_utf16_lossy(mime).contains("matroska") {
                    "bale-stream.mkv"
                } else {
                    "bale-stream.mp4"
                })
            }
            Input::Source(object) => {
                let source = object.cast::<IMFMediaSource>();
                let _ = writeln!(
                    report,
                    "Source interfaces: IMFMediaSource={} IMFMediaSourceEx={} IMFGetService={}",
                    source.is_ok(),
                    object.cast::<IMFMediaSourceEx>().is_ok(),
                    object.cast::<IMFGetService>().is_ok()
                );
                // A WinRT media source exposes its IMFMediaSource as a service rather than through QI.
                let source = match source {
                    Ok(source) => source,
                    Err(_) => {
                        let service = object
                            .cast::<IMFGetService>()
                            .step("QI IMFGetService")?
                            .GetService::<IMFMediaSource>(&MF_MEDIASOURCE_SERVICE);
                        let _ = writeln!(
                            report,
                            "GetService(MF_MEDIASOURCE_SERVICE): {}",
                            if service.is_ok() { "ok" } else { "fails" }
                        );
                        service.step("GetService MF_MEDIASOURCE_SERVICE")?
                    }
                };
                let extension: IMFMediaEngineExtension = SourceExtension {
                    source,
                    shared: Arc::clone(shared),
                }
                .into();
                attributes
                    .SetUnknown(&MF_MEDIA_ENGINE_EXTENSION, &extension)
                    .step("SetUnknown extension")?;
                BSTR::from("bale-mss:probe")
            }
        };
        attributes
            .SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)
            .step("SetUnknown DXGI manager")?;
        attributes
            .SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)
            .step("SetUnknown callback")?;
        attributes
            .SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, target.dxgi_format())
            .step("SetUINT32 output format")?;

        let mut raw = core::ptr::null_mut();
        CoCreateInstance(
            &CLSID_MFMediaEngineClassFactory,
            core::ptr::null_mut(),
            1, // CLSCTX_INPROC_SERVER
            &IMFMediaEngineClassFactory::IID,
            &mut raw,
        )
        .ok()
        .step("CoCreateInstance MediaEngineClassFactory")?;
        let factory = IMFMediaEngineClassFactory::from_raw(raw);
        let engine = factory
            .CreateInstance(0, &attributes)
            .step("CreateInstance")?;
        *engine_slot = Some(engine.clone());
        let engine_ex: IMFMediaEngineEx = engine.cast().step("QI IMFMediaEngineEx")?;
        report.push_str("Engine: created\n");

        if windowless {
            // Before SetSource, as Chromium's MediaFoundationRenderer does.
            engine_ex
                .EnableWindowlessSwapchainMode(true)
                .step("EnableWindowlessSwapchainMode")?;
            report.push_str("Rendering mode: windowless swap chain enabled\n");
        }
        engine.SetMuted(muted).step("SetMuted")?;
        // Debug audio tap (audio_tap/effect.rs): before the source loads, since Media Foundation applies an
        // inserted effect when the next media resource loads. Only when the debug switch asked; never fails the open.
        #[cfg(feature = "debug-probes")]
        crate::audio_tap::effect::insert_if_requested(&engine_ex, report);
        if let Input::Stream { stream, mime } = input {
            let byte_stream =
                MFCreateMFByteStreamOnStreamEx(stream).step("MFCreateMFByteStreamOnStreamEx")?;
            if let Ok(stream_attributes) = byte_stream.cast::<IMFAttributes>() {
                let mut text: Vec<u16> = mime.to_vec();
                text.push(0);
                let _ =
                    stream_attributes.SetString(&MF_BYTESTREAM_CONTENT_TYPE, PCWSTR(text.as_ptr()));
            }
            let _ = writeln!(
                report,
                "Source: caller byte stream, content type {}",
                String::from_utf16_lossy(mime)
            );
            engine_ex
                .SetSourceFromByteStream(&byte_stream, &url)
                .step("SetSourceFromByteStream")?;
        } else {
            engine.SetSource(&url).step("SetSource")?;
        }

        let open = Instant::now();
        let answer = || {
            if shared.can_play.load(Ordering::Acquire) {
                Some(Answer::CanPlay)
            } else if shared.error.load(Ordering::Acquire) {
                Some(Answer::Error)
            } else {
                None
            }
        };
        let outcome = crate::engine_open::wait(answer, give_up, std::thread::sleep);
        let _ = writeln!(
            report,
            "Open: {} after {} ms",
            outcome.name(),
            open.elapsed().as_millis()
        );
        match outcome {
            Outcome::CanPlay => {}
            Outcome::Cancelled => {
                return Err(Step("open (cancelled)", HRESULT(0x8000_4004u32 as i32)));
            }
            Outcome::Error | Outcome::TimedOut => return Ok(None),
        }

        let (mut width, mut height) = (0u32, 0u32);
        let _ = engine.GetNativeVideoSize(Some(&mut width), Some(&mut height));
        let has_video = engine.HasVideo().as_bool();
        let has_audio = engine.HasAudio().as_bool();
        let duration = engine.GetDuration();
        let _ = writeln!(
            report,
            "Video: {width}x{height} hasVideo={} hasAudio={} duration={}s",
            has_video,
            has_audio,
            trim(duration, 3)
        );
        if !has_video || width == 0 || height == 0 {
            return Ok(None);
        }
        Ok(Some(Opened {
            engine,
            engine_ex,
            _device: device,
            _attributes: attributes,
            width,
            height,
        }))
    }
}

/// The engine's swap chain handle. `GetVideoSwapchainHandle` makes a new one for every call and leaves closing it to
/// the caller: one that stays open keeps the film's swap chain (24 MiB in 1080p) until the app ends, in memory that no
/// count of the app shows.
struct SurfaceHandle(HANDLE);

impl Drop for SurfaceHandle {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns the handle and closes it once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Rendering mode: sets the output rectangle, waits for the engine's swap chain handle (starting
/// playback after a second if a caller media source needs that), hands it to `present.attach` and
/// gives the video `size`.
pub(crate) unsafe fn attach_present(
    engine: &IMFMediaEngine,
    engine_ex: &IMFMediaEngineEx,
    present: &Present,
    size: (u32, u32),
    report: &mut String,
) -> Result<(), Step> {
    // SAFETY: calls on the caller's borrowed engine interfaces (live for the call, this unsafe fn's contract); the
    // swap-chain handle and rectangles are locals.
    unsafe {
        let rect = |width: u32, height: u32| RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        let destination = rect(size.0, size.1);
        let border = MFARGB {
            rgbBlue: 0,
            rgbGreen: 0,
            rgbRed: 0,
            rgbAlpha: 255,
        };
        // Chromium's MediaFoundationRenderer sets the output rectangle before asking for the handle; a
        // caller media source (FFmpegInteropX) gets no swap chain without it, or before playback starts.
        engine_ex
            .UpdateVideoStream(None, Some(&destination), Some(&border))
            .step("UpdateVideoStream")?;
        let waited = Instant::now();
        let mut started_early = false;
        let handle = loop {
            match engine_ex.GetVideoSwapchainHandle() {
                Ok(handle) if !handle.is_invalid() && !handle.0.is_null() => {
                    break SurfaceHandle(handle);
                }
                Err(error) => return Err(Step("GetVideoSwapchainHandle", error.code())),
                Ok(_) if waited.elapsed() >= HANDLE_TIMEOUT => {
                    return Err(Step(
                        "GetVideoSwapchainHandle null",
                        HRESULT(0x8000_4005u32 as i32),
                    ));
                }
                Ok(_) => {
                    if !started_early && waited.elapsed() >= Duration::from_secs(1) {
                        engine.Play().step("Play (for the swap chain)")?;
                        started_early = true;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        };
        let _ = writeln!(
            report,
            "Swap chain handle: after {} ms{}",
            waited.elapsed().as_millis(),
            if started_early {
                " (only once playing)"
            } else {
                ""
            }
        );
        HRESULT((present.attach)(present.context, handle.0.0 as isize))
            .ok()
            .step("SetSwapChainHandle (UI thread)")?;
        drop(handle);
        report.push_str("Panel: swap chain attached\n");
        engine_ex
            .UpdateVideoStream(None, Some(&destination), Some(&border))
            .step("UpdateVideoStream")?;
        Ok(())
    }
}

/// One engine counter (frames rendered, dropped, ...) as an integer, if it is one.
pub(crate) unsafe fn stat_count(engine_ex: &IMFMediaEngineEx, id: i32) -> Option<u64> {
    // SAFETY: GetStatistics fills a PROPVARIANT; numeric variants own nothing.
    let value = unsafe { engine_ex.GetStatistics(MF_MEDIA_ENGINE_STATISTIC(id)) }.ok()?;
    // SAFETY: the union member read matches the variant type.
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        match inner.vt.0 {
            3 | 19 => Some(u64::from(inner.Anonymous.ulVal)),
            20 | 21 => Some(inner.Anonymous.uhVal),
            _ => None,
        }
    }
}

pub(crate) unsafe fn append_error(report: &mut String, engine: &IMFMediaEngine) {
    // SAFETY: the engine is alive; GetError returns an owned IMFMediaError or fails.
    if let Ok(error) = unsafe { engine.GetError() } {
        // SAFETY: `error` is the owned IMFMediaError GetError just returned; reading its code has no other requirement.
        let code = unsafe { error.GetErrorCode() };
        // SAFETY: same live IMFMediaError as above; the call only reads it.
        let extended = match unsafe { error.GetExtendedErrorCode() } {
            Ok(()) => 0u32,
            Err(error) => error.code().0 as u32,
        };
        if code != 0 || extended != 0 {
            let _ = writeln!(
                report,
                "Engine error: code={code} extended=0x{extended:08X}"
            );
        }
    }
}

pub(crate) fn append_events(report: &mut String, shared: &Shared) {
    let events = shared
        .events
        .lock()
        .map(|events| events.clone())
        .unwrap_or_default();
    let listed: Vec<String> = events
        .iter()
        .filter(|(event, _)| !matches!(event, 2 | 18))
        .take(40)
        .map(|(event, ms)| format!("{}@{ms}", event_name(*event)))
        .collect();
    let _ = writeln!(
        report,
        "Events (progress/timeupdate omitted): {}",
        listed.join(" ")
    );
    let recent = shared
        .recent
        .lock()
        .map(|recent| recent.iter().copied().collect::<Vec<_>>())
        .unwrap_or_default();
    if !recent.is_empty() {
        // Parameters as numbers only: for ERROR, param1 is the MF_MEDIA_ENGINE_ERR code and param2 the HRESULT.
        let listed: Vec<String> = recent
            .iter()
            .map(|(event, p1, p2, ms)| format!("{}({p1},0x{p2:08X})@{ms}", event_name(*event)))
            .collect();
        let _ = writeln!(
            report,
            "Recent events (last {RECENT_EVENTS}, name(param1,param2)@ms): {}",
            listed.join(" ")
        );
    }
    let requests = shared
        .extension_requests
        .lock()
        .map(|requests| requests.clone())
        .unwrap_or_default();
    if !requests.is_empty() {
        let kinds: Vec<String> = requests.iter().map(|kind| kind.to_string()).collect();
        let _ = writeln!(
            report,
            "Extension requests (0=media source, 1=byte stream): {}",
            kinds.join(" ")
        );
    }
    let _ = writeln!(
        report,
        "First frame ready: {}",
        if shared.first_frame.load(Ordering::Acquire) {
            "True"
        } else {
            "False"
        }
    );
}

/// Up to `places` decimals, trailing zeros trimmed.
fn trim(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

fn event_name(id: u32) -> String {
    let name = match id {
        1 => "loadstart",
        3 => "suspend",
        4 => "abort",
        5 => "ERROR",
        6 => "emptied",
        7 => "stalled",
        8 => "play",
        9 => "pause",
        10 => "loadedmetadata",
        11 => "loadeddata",
        12 => "waiting",
        13 => "playing",
        14 => "canplay",
        15 => "canplaythrough",
        16 => "seeking",
        17 => "seeked",
        19 => "ended",
        20 => "ratechange",
        21 => "durationchange",
        22 => "volumechange",
        1000 => "formatchange",
        1005 => "bufferingstarted",
        1006 => "bufferingended",
        1008 => "stablestate",
        1009 => "firstframeready",
        1010 => "trackschange",
        1012 => "resourcelost",
        1014 => "streamrenderingerror",
        1015 => "ratesupported",
        _ => return id.to_string(),
    };
    name.to_string()
}
