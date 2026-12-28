//! Native SampleRequested subscription. Request and sample references never enter guard state.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

use windows::Foundation::{IPropertyValue, PropertyType, TypedEventHandler};
use windows::Media::Core::{
    IMediaStreamDescriptor, MediaStreamSample, MediaStreamSource, MediaStreamSourceErrorStatus,
    MediaStreamSourceSampleRequest, MediaStreamSourceSampleRequestedEventArgs,
    VideoStreamDescriptor,
};
use windows::Media::MediaProperties::{MediaPropertySet, VideoEncodingProperties};
use windows::Win32::Foundation::{E_FAIL, E_NOINTERFACE, E_POINTER};
use windows::Win32::System::Com::IAgileObject;
use windows::core::{AgileReference, Error, GUID, IUnknown, Interface, Result};

use crate::av1_decoder::{OutputFacts, SourceFacts};
use crate::ffmpeginteropx_bindings::{
    DecoderEngine, FFmpegMediaSource, IFFmpegMediaSource, VideoStreamInfo,
};
use crate::film_opening::Guard;
use crate::video_output_guard::{
    Decision, GuardState, RAV1G_OUTPUT_MARK, Rav1g, Stage, VerdictKind, normalize_subtype,
};

const FAILURE_LOG: &str = "player: decoded video output rejected; server conversion required";

#[repr(C)]
pub struct Options {
    flags: u32,
    base_layer: i32,
    bit_depth: i64,
    primaries: i64,
    transfer: i64,
    matrix: i64,
}

const _: () = {
    assert!(size_of::<Options>() == 40);
    assert!(std::mem::offset_of!(Options, base_layer) == 4);
    assert!(std::mem::offset_of!(Options, bit_depth) == 8);
    assert!(std::mem::offset_of!(Options, primaries) == 16);
    assert!(std::mem::offset_of!(Options, transfer) == 24);
    assert!(std::mem::offset_of!(Options, matrix) == 32);
    assert!(size_of::<Stats>() == 8);
    assert!(std::mem::offset_of!(Stats, gpu_engine) == 4);
};

const TONE_MAP: u32 = 1;
const ALLOW_NV12: u32 = 2;
const NV12_REQUESTED: u32 = 4;
const SOFTWARE_STAGE: u32 = 8;
const BASE_LAYER: u32 = 16;
const RAV1G: u32 = 32;
const SDR_DISPLAY: u32 = 64;

type FailureCallback = extern "C" fn(i64);
type Failed = Box<dyn Fn() + Send + Sync>;

// Keep the exact interface alive so its identity cannot be reused. Cache only agile descriptors.
struct AgileDescriptor {
    _descriptor: IMediaStreamDescriptor,
}

// SAFETY: Construction requires a successful IAgileObject query. The reference can be released
// from any apartment, and all access to the cache is serialized by the guard mutex.
unsafe impl Send for AgileDescriptor {}

enum Rule {
    Stage(Stage),
    Rav1g(Rav1g),
}

struct Check {
    state: GuardState<AgileDescriptor>,
    rule: Rule,
}

struct State {
    ffmpeg: AgileReference<IFFmpegMediaSource>,
    check: Mutex<Option<Check>>,
    gpu: AtomicI32,
    verdict: AtomicI32,
    logs: Mutex<VecDeque<String>>,
    failed: Failed,
}

/// Checks a source's decoded frames until it is dropped.
pub struct Handle {
    source: MediaStreamSource,
    token: i64,
    state: Arc<State>,
}

impl Drop for Handle {
    fn drop(&mut self) {
        let check = self
            .state
            .check
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .take();
        drop(check);
        let _ = self.source.RemoveSampleRequested(self.token);
    }
}

impl Check {
    fn inspect(
        &mut self,
        state: &State,
        request: &MediaStreamSourceSampleRequest,
        log: &mut Option<String>,
    ) -> Result<Option<bool>> {
        let Some(descriptor) = descriptor(request)? else {
            return Ok(None);
        };
        let identity = descriptor.as_raw() as usize;
        if self.state.knows_non_video(identity) {
            return Ok(None);
        }
        let video = match descriptor.cast::<VideoStreamDescriptor>() {
            Ok(video) => video,
            Err(err) if err.code() == E_NOINTERFACE => {
                if descriptor.cast::<IAgileObject>().is_ok() {
                    self.state.remember_non_video(
                        identity,
                        AgileDescriptor {
                            _descriptor: descriptor,
                        },
                    );
                }
                return Ok(None);
            }
            Err(err) => return Err(err),
        };
        if self.state.failed() {
            return Ok(Some(false));
        }

        let current = current_video(&state.ffmpeg.resolve()?)?;
        let engine = current
            .as_ref()
            .map(VideoStreamInfo::DecoderEngine)
            .transpose()?;
        let hardware = engine == Some(DecoderEngine::FFmpegD3D11HardwareDecoder);
        let software = engine == Some(DecoderEngine::FFmpegSoftwareDecoder);
        match &mut self.rule {
            Rule::Stage(stage) => {
                let Some(current) = current else {
                    return Ok(Some(false));
                };
                let (index, codec) = if stage.base_layer.is_some() {
                    (
                        Some(current.StreamIndex()?),
                        Some(current.CodecName()?.to_string()),
                    )
                } else {
                    (None, None)
                };
                let format = facts(&video.EncodingProperties()?, false)?;
                Ok(Some(stage.accepts(
                    software,
                    hardware,
                    index,
                    codec.as_deref(),
                    &format,
                )))
            }
            Rule::Rav1g(rule) => {
                rule.observe_engine(engine.map(|_| hardware));
                state
                    .gpu
                    .store(rule.gpu_engine.map_or(-1, i32::from), Ordering::Release);
                let (verdict, line) = rule.check(facts(&video.EncodingProperties()?, true)?);
                state.verdict.store(verdict as i32, Ordering::Release);
                *log = line;
                Ok(Some(verdict != VerdictKind::Reject))
            }
        }
    }
}

impl State {
    fn on_sample(
        &self,
        sender: Option<&MediaStreamSource>,
        args: Option<&MediaStreamSourceSampleRequestedEventArgs>,
    ) {
        let mut request = None;
        let mut log = None;
        let decision = {
            let mut check = self.check.lock().unwrap_or_else(|err| err.into_inner());
            let Some(check) = check.as_mut() else {
                return;
            };
            let checked = catch_unwind(AssertUnwindSafe(|| {
                let args = args.ok_or_else(|| Error::from_hresult(E_POINTER))?;
                check.inspect(self, request.insert(args.Request()?), &mut log)
            }));
            match checked {
                Ok(Ok(None)) => Decision::Pass,
                Ok(Ok(Some(allowed))) => check.state.decide(Ok::<_, ()>(allowed)),
                _ => check.state.decide(Err(())),
            }
        };

        if let Decision::Reject { report } = decision {
            if let Some(request) = request {
                let _ = request.SetSample(None::<&MediaStreamSample>);
            }
            if let Some(sender) = sender {
                let _ = sender.NotifyError(MediaStreamSourceErrorStatus::Other);
            }
            if report {
                self.push_log(log.take());
                self.push_log(Some(FAILURE_LOG.into()));
                (self.failed)();
            }
        }
        self.push_log(log);
    }

    fn push_log(&self, log: Option<String>) {
        if let Some(log) = log {
            self.logs
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .push_back(log);
        }
    }
}

fn descriptor(request: &MediaStreamSourceSampleRequest) -> Result<Option<IMediaStreamDescriptor>> {
    let mut out = std::ptr::null_mut();
    // SAFETY: request supplies the correct vtable, and the out-pointer is valid. A successful
    // null result is a missing descriptor, distinct from a failing HRESULT.
    unsafe {
        (request.vtable().StreamDescriptor)(request.as_raw(), &mut out).ok()?;
        Ok((!out.is_null()).then(|| IMediaStreamDescriptor::from_raw(out)))
    }
}

fn current_video(source: &IFFmpegMediaSource) -> Result<Option<VideoStreamInfo>> {
    let mut out = std::ptr::null_mut();
    // SAFETY: QI acquired this interface, the vtable matches the pinned metadata, and the
    // successful non-null out value transfers one reference to the video stream.
    unsafe {
        (source.vtable().CurrentVideoStream)(source.as_raw(), &mut out).ok()?;
        Ok((!out.is_null()).then(|| VideoStreamInfo::from_raw(out)))
    }
}

const PRIMARIES: GUID = GUID::from_u128(0xdbfbe4d7_0740_4ee0_8192_850ab0e21935);
const TRANSFER: GUID = GUID::from_u128(0x5fb0fce9_be5c_4935_a811_ec838f8eed93);
const MATRIX: GUID = GUID::from_u128(0x3e23d450_2c75_4d25_a00e_b91670d12327);
const RANGE: GUID = GUID::from_u128(0xc21b8ee5_b956_4071_8daf_325edf5cab11);
const TONE_MAPPED: GUID = GUID::from_u128(0xb41e6a52_3c9d_4f0b_8e7a_5d2c1f9a0b37);
const RAV1G_MARK: GUID = GUID::from_u128(RAV1G_OUTPUT_MARK);

fn value(properties: &MediaPropertySet, key: GUID) -> Result<Option<u32>> {
    if !properties.HasKey(key)? {
        return Ok(None);
    }
    let value = properties.Lookup(key)?;
    let boxed = match value.cast::<IPropertyValue>() {
        Ok(boxed) => boxed,
        Err(err) if err.code() == E_NOINTERFACE => return Ok(None),
        Err(err) => return Err(err),
    };
    if boxed.Type()? == PropertyType::UInt32 {
        Ok(Some(boxed.GetUInt32()?))
    } else {
        Ok(None)
    }
}

fn facts(format: &VideoEncodingProperties, rav1g: bool) -> Result<OutputFacts> {
    let subtype = normalize_subtype(format.Subtype()?.to_string());
    let properties = format.Properties()?;
    Ok(OutputFacts {
        subtype: Some(subtype),
        rav1g_mark: rav1g && value(&properties, RAV1G_MARK)? == Some(1),
        tone_map_mark: value(&properties, TONE_MAPPED)? == Some(1),
        primaries: value(&properties, PRIMARIES)?,
        transfer: value(&properties, TRANSFER)?,
        matrix: value(&properties, MATRIX)?,
        range: value(&properties, RANGE)?,
    })
}

impl Handle {
    /// Checks every frame that `ffmpeg` gives through its stream source from here on, so make it before anything can ask
    /// for one. `base_layer`: the only video stream that may play. `failed` is called once, on the thread that asked for
    /// the frame, and that frame isn't shown.
    pub fn new(
        ffmpeg: &FFmpegMediaSource,
        guard: &Guard,
        base_layer: Option<i32>,
        failed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self> {
        let rule = match guard {
            Guard::Rav1g(rav1g) => Rule::Rav1g(Rav1g::new(
                SourceFacts {
                    frame_rate: None,
                    ..rav1g.source.clone()
                },
                rav1g.sdr_display,
                rav1g.nv12_only,
                rav1g.nv12_requested,
            )),
            Guard::Stage(stage) => Rule::Stage(Stage {
                tone_map: stage.tone_map,
                allow_nv12: stage.nv12_only,
                nv12_requested: stage.nv12_requested,
                software: stage.software_stage,
                base_layer,
            }),
        };
        let source = ffmpeg.GetMediaStreamSource()?;
        subscribe(&ffmpeg.cast()?, &source, rule, Box::new(failed))
    }

    /// The last verdict on rav1g's output in one word, and whether the graphics processor decodes.
    pub fn rav1g(&self) -> (Option<&'static str>, Option<bool>) {
        let verdict = match self.state.verdict.load(Ordering::Acquire) {
            1 => Some("direct"),
            2 => Some("stage"),
            3 => Some("dav1d"),
            4 => Some("reject"),
            _ => None,
        };
        let gpu = self.state.gpu.load(Ordering::Acquire);
        (verdict, (gpu >= 0).then_some(gpu == 1))
    }

    /// What it has to say for the log since the last call. The thread that asks for frames never writes a log itself.
    pub fn take_lines(&self) -> Vec<String> {
        let mut logs = (self.state.logs.lock()).unwrap_or_else(|err| err.into_inner());
        logs.drain(..).collect()
    }
}

fn rule_of(options: &Options) -> Rule {
    let enabled = |flag| options.flags & flag != 0;
    if enabled(RAV1G) {
        let color = |value| u32::try_from(value).ok();
        Rule::Rav1g(Rav1g::new(
            SourceFacts {
                bit_depth: (options.bit_depth != i64::MIN).then_some(options.bit_depth),
                primaries: color(options.primaries),
                transfer: color(options.transfer),
                matrix: color(options.matrix),
                frame_rate: None,
            },
            enabled(SDR_DISPLAY),
            enabled(ALLOW_NV12),
            enabled(NV12_REQUESTED),
        ))
    } else {
        Rule::Stage(Stage {
            tone_map: enabled(TONE_MAP),
            allow_nv12: enabled(ALLOW_NV12),
            nv12_requested: enabled(NV12_REQUESTED),
            software: enabled(SOFTWARE_STAGE),
            base_layer: enabled(BASE_LAYER).then_some(options.base_layer),
        })
    }
}

fn subscribe(
    ffmpeg: &IUnknown,
    source: &MediaStreamSource,
    rule: Rule,
    failed: Failed,
) -> Result<Handle> {
    let state = Arc::new(State {
        ffmpeg: AgileReference::new(&ffmpeg.cast::<IFFmpegMediaSource>()?)?,
        check: Mutex::new(Some(Check {
            state: GuardState::default(),
            rule,
        })),
        verdict: AtomicI32::new(0),
        gpu: AtomicI32::new(-1),
        logs: Mutex::new(VecDeque::new()),
        failed,
    });
    let sample_state = Arc::clone(&state);
    let handler =
        TypedEventHandler::<MediaStreamSource, MediaStreamSourceSampleRequestedEventArgs>::new(
            move |sender, args| {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    sample_state.on_sample(sender.as_ref(), args.as_ref())
                }));
                Ok(())
            },
        );
    let token = source.SampleRequested(&handler)?;
    Ok(Handle {
        source: source.clone(),
        token,
        state,
    })
}

/// Subscribe after the wrapper's own handler.
///
/// # Safety
/// The borrowed interfaces must be valid for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_video_output_guard_create(
    ffmpeg: *mut c_void,
    source: *mut c_void,
    options: *const Options,
    id: i64,
    failed: Option<FailureCallback>,
    output: *mut *mut Handle,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: The caller passes borrowed COM objects and ABI storage valid for the call.
        let (ffmpeg, source, options, output) = unsafe {
            (
                IUnknown::from_raw_borrowed(&ffmpeg),
                IUnknown::from_raw_borrowed(&source),
                options.as_ref(),
                output.as_mut(),
            )
        };
        let (Some(ffmpeg), Some(source), Some(options), Some(failed), Some(output)) =
            (ffmpeg, source, options, failed, output)
        else {
            return E_POINTER.0;
        };
        *output = std::ptr::null_mut();
        let source = match source.cast::<MediaStreamSource>() {
            Ok(source) => source,
            Err(error) => return error.code().0,
        };
        match subscribe(
            ffmpeg,
            &source,
            rule_of(options),
            Box::new(move || failed(id)),
        ) {
            Ok(handle) => {
                *output = Box::into_raw(Box::new(handle));
                0
            }
            Err(err) => err.code().0,
        }
    }))
    .unwrap_or(E_FAIL.0)
}

/// # Safety
/// The caller serializes handle destruction with any reads.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_video_output_guard_destroy(handle: *mut Handle) {
    if !handle.is_null() {
        // SAFETY: The caller transfers the unique owning pointer returned by create.
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(handle) })));
    }
}

#[repr(C)]
pub struct Stats {
    verdict: i32,
    gpu_engine: i32,
}

/// # Safety
/// The handle must be valid for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_video_output_guard_stats(handle: *const Handle) -> Stats {
    // SAFETY: The caller keeps the handle alive.
    match unsafe { handle.as_ref() } {
        Some(handle) => Stats {
            verdict: handle.state.verdict.load(Ordering::Acquire),
            gpu_engine: handle.state.gpu.load(Ordering::Acquire),
        },
        None => Stats {
            verdict: 0,
            gpu_engine: -1,
        },
    }
}

/// Returns the UTF-8 byte count.
///
/// # Safety
/// The handle and writable buffer must be valid for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_video_output_guard_log(
    handle: *const Handle,
    output: *mut u8,
    capacity: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: The caller keeps the handle alive for the call.
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0;
        };
        let mut logs = handle
            .state
            .logs
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let Some(line) = logs.front() else {
            return 0;
        };
        if output.is_null() || line.len() > capacity {
            return 0;
        }
        // SAFETY: The caller supplies capacity writable bytes disjoint from the stored message.
        unsafe {
            std::ptr::copy_nonoverlapping(line.as_ptr(), output, line.len());
        }
        let length = line.len();
        logs.pop_front();
        length
    }))
    .unwrap_or(0)
}
