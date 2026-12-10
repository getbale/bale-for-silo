//! The POST tap point: an audio effect MFT that bale_gpu inserts into its media engine with
//! `IMFMediaEngineEx::InsertAudioEffect` (debug-probes builds only, and only after `bale_audio_tap_effect(1, ..)`).
//! Media Foundation places audio effects after its decoders (so Dolby AC-3/E-AC-3 arrive decoded) and before the
//! audio renderer. The effect accepts float32 or integer PCM, never changes the media type (output = input), hands
//! every input sample on as it came (the same `IMFSample`, no copy) and, while the POST capture is armed, copies its
//! PCM into the tap (integer PCM converted to float for the copy only).
//!
//! Microsoft: "The effect is applied when the next media resource is loaded" (IMFMediaEngineEx::InsertAudioEffect),
//! so `insert_if_requested` runs before SetSource. It is inserted as optional (`fOptional` TRUE): if the topology
//! can't take it, playback goes on without it. Nothing here may fail a sample: a tap failure is only counted.

use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};

use windows::Win32::Foundation::{E_INVALIDARG, E_NOTIMPL, E_POINTER};
use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFMediaBuffer, IMFMediaEngineEx, IMFMediaEvent, IMFMediaType, IMFSample,
    IMFTransform, IMFTransform_Impl, MF_E_INVALIDMEDIATYPE, MF_E_INVALIDSTREAMNUMBER,
    MF_E_NO_MORE_TYPES, MF_E_NOTACCEPTING, MF_E_TRANSFORM_NEED_MORE_INPUT,
    MF_E_TRANSFORM_TYPE_NOT_SET, MF_MEDIATYPE_EQUAL_FORMAT_DATA, MF_MEDIATYPE_EQUAL_FORMAT_TYPES,
    MF_MEDIATYPE_EQUAL_MAJOR_TYPES, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT,
    MF_MT_AUDIO_CHANNEL_MASK, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
    MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MFAudioFormat_Float, MFAudioFormat_PCM, MFCreateMediaType,
    MFMediaType_Audio, MFSampleExtension_Discontinuity, MFT_INPUT_STATUS_ACCEPT_DATA,
    MFT_INPUT_STREAM_INFO, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_TYPE, MFT_OUTPUT_DATA_BUFFER,
    MFT_OUTPUT_STATUS_SAMPLE_READY, MFT_OUTPUT_STREAM_INFO, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFT_OUTPUT_STREAM_WHOLE_SAMPLES, MFT_SET_TYPE_TEST_ONLY,
};
use windows::core::{Ref, implement};

use super::{
    BaleAudioTapEffectInfo, EFFECT_FORMAT_FLOAT32, EFFECT_FORMAT_NONE, EFFECT_FORMAT_PCM16,
    EFFECT_FORMAT_PCM24, EFFECT_FORMAT_PCM32, EFFECT_NOT_TRIED, EVENT_DISCONTINUITY, EVENT_SWITCH,
    POST, PTS_NONE, STREAM_UNKNOWN, armed, convert, event, write_with,
};

static REQUESTED: AtomicBool = AtomicBool::new(false);
static INSERT_HR: AtomicI32 = AtomicI32::new(EFFECT_NOT_TRIED);
static ATTEMPTS: AtomicU32 = AtomicU32::new(0);
static INPUT_FORMAT: AtomicU32 = AtomicU32::new(EFFECT_FORMAT_NONE);
static CHANNELS: AtomicU32 = AtomicU32::new(0);
static RATE: AtomicU32 = AtomicU32::new(0);
static SAMPLES: AtomicU64 = AtomicU64::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static LAST_ERROR: AtomicI32 = AtomicI32::new(0);
static REFUSALS: AtomicU32 = AtomicU32::new(0);

/// Called by the engine open (engine.rs) after the engine exists and before SetSource / SetSourceFromByteStream.
/// Appends one report line when the effect was requested; never fails the open.
pub(crate) fn insert_if_requested(engine_ex: &IMFMediaEngineEx, report: &mut String) {
    if !REQUESTED.load(Ordering::Acquire) {
        return;
    }
    ATTEMPTS.fetch_add(1, Ordering::AcqRel);
    let effect: IMFTransform = TapEffect::default().into();
    // SAFETY: a live engine and a live effect; the engine keeps its own reference.
    let hr = match unsafe { engine_ex.InsertAudioEffect(&effect, true) } {
        Ok(()) => 0,
        Err(error) => error.code().0,
    };
    INSERT_HR.store(hr, Ordering::Release);
    if hr == 0 {
        report.push_str(
            "Audio tap: POST effect inserted (optional; applies when the source loads)\n",
        );
    } else {
        let _ = writeln!(
            report,
            "Audio tap: InsertAudioEffect 0x{:08X}; playing without the POST effect",
            hr as u32
        );
    }
}

/// Debug switch and readout for the POST effect: `mode` 1 asks every following engine open to insert it, 0 stops
/// that, -1 leaves it. Fills `*info` when non-null. Returns 0, or `E_ARG` (-2) for another mode.
///
/// # Safety
/// `info` must be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_audio_tap_effect(
    mode: i32,
    info: *mut BaleAudioTapEffectInfo,
) -> i32 {
    match mode {
        1 => {
            if !REQUESTED.swap(true, Ordering::AcqRel) {
                INSERT_HR.store(EFFECT_NOT_TRIED, Ordering::Release);
            }
        }
        0 => REQUESTED.store(false, Ordering::Release),
        -1 => {}
        _ => return super::E_ARG,
    }
    if !info.is_null() {
        let value = BaleAudioTapEffectInfo {
            requested: i32::from(REQUESTED.load(Ordering::Acquire)),
            insert_hr: INSERT_HR.load(Ordering::Acquire),
            attempts: ATTEMPTS.load(Ordering::Acquire),
            input_format: INPUT_FORMAT.load(Ordering::Acquire),
            channels: CHANNELS.load(Ordering::Acquire),
            sample_rate: RATE.load(Ordering::Acquire),
            samples: SAMPLES.load(Ordering::Acquire),
            frames: FRAMES.load(Ordering::Acquire),
            last_error_hr: LAST_ERROR.load(Ordering::Acquire),
            type_refusals: REFUSALS.load(Ordering::Acquire),
        };
        // SAFETY: the caller guarantees `info` is writable.
        unsafe { info.write(value) };
    }
    0
}

/// What the tap needs of the input type.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Pcm {
    channels: u32,
    rate: u32,
    mask: u64,
    /// Bytes per sample in the buffer.
    container: usize,
    float: bool,
    format: u32,
}

/// Reads and checks an audio type: float32 or 16/24/32-bit integer PCM, 1..32 channels. `None` refuses it.
fn pcm(media_type: &IMFMediaType) -> Option<Pcm> {
    // SAFETY: attribute reads on a live media type.
    unsafe {
        if media_type.GetGUID(&MF_MT_MAJOR_TYPE).ok()? != MFMediaType_Audio {
            return None;
        }
        let subtype = media_type.GetGUID(&MF_MT_SUBTYPE).ok()?;
        let channels = media_type.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).ok()?;
        let rate = media_type.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).ok()?;
        let bits = media_type.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).ok()?;
        if channels == 0 || channels > super::MAX_CHANNELS || rate == 0 || rate > super::MAX_RATE {
            return None;
        }
        // A 24-bit stream in 32-bit containers says so in its block alignment.
        let container = media_type
            .GetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT)
            .ok()
            .filter(|align| *align > 0 && align % channels == 0)
            .map_or(bits.div_ceil(8), |align| align / channels) as usize;
        let mask = media_type
            .GetUINT32(&MF_MT_AUDIO_CHANNEL_MASK)
            .map_or(0, u64::from);
        let (float, format) = if subtype == MFAudioFormat_Float && bits == 32 && container == 4 {
            (true, EFFECT_FORMAT_FLOAT32)
        } else if subtype == MFAudioFormat_PCM {
            match (bits, container) {
                (16, 2) => (false, EFFECT_FORMAT_PCM16),
                (24, 3) | (24, 4) => (false, EFFECT_FORMAT_PCM24),
                (32, 4) => (false, EFFECT_FORMAT_PCM32),
                _ => return None,
            }
        } else {
            return None;
        };
        Some(Pcm {
            channels,
            rate,
            mask,
            container,
            float,
            format,
        })
    }
}

fn same_type(a: &IMFMediaType, b: &IMFMediaType) -> bool {
    let wanted = MF_MEDIATYPE_EQUAL_MAJOR_TYPES
        | MF_MEDIATYPE_EQUAL_FORMAT_TYPES
        | MF_MEDIATYPE_EQUAL_FORMAT_DATA;
    // SAFETY: both live; IsEqual only reads them (S_FALSE comes back as Ok with fewer flags).
    unsafe { a.IsEqual(b) }.is_ok_and(|flags| flags & wanted == wanted)
}

fn partial_type(subtype: &windows::core::GUID) -> windows::core::Result<IMFMediaType> {
    // SAFETY: a new media type, filled before it is returned.
    unsafe {
        let media_type = MFCreateMediaType()?;
        media_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        media_type.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        Ok(media_type)
    }
}

#[derive(Default)]
struct State {
    input: Option<IMFMediaType>,
    output: Option<IMFMediaType>,
    format: Option<Pcm>,
    pending: Option<IMFSample>,
}

#[implement(IMFTransform)]
#[derive(Default)]
struct TapEffect(Mutex<State>);

impl TapEffect {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn check_stream(id: u32) -> windows::core::Result<()> {
    if id == 0 {
        Ok(())
    } else {
        Err(MF_E_INVALIDSTREAMNUMBER.into())
    }
}

fn refuse() -> windows::core::Error {
    REFUSALS.fetch_add(1, Ordering::AcqRel);
    MF_E_INVALIDMEDIATYPE.into()
}

/// Copies one sample's PCM into the POST capture. Errors only count; the sample goes on either way.
fn tap(sample: &IMFSample, format: Pcm) {
    if let Err(error) = tap_buffers(sample, format) {
        LAST_ERROR.store(error.code().0, Ordering::Release);
    }
}

fn tap_buffers(sample: &IMFSample, format: Pcm) -> windows::core::Result<()> {
    // SAFETY: reads of a live sample and its buffers; each Lock is paired with Unlock.
    unsafe {
        if sample
            .GetUINT32(&MFSampleExtension_Discontinuity)
            .is_ok_and(|value| value != 0)
        {
            let _ = event(
                POST,
                EVENT_DISCONTINUITY,
                sample.GetSampleTime().unwrap_or(PTS_NONE),
                STREAM_UNKNOWN,
            );
        }
        let mut pts = sample.GetSampleTime().unwrap_or(PTS_NONE);
        let frame_bytes = format.container * format.channels as usize;
        for index in 0..sample.GetBufferCount()? {
            let buffer: IMFMediaBuffer = sample.GetBufferByIndex(index)?;
            let mut data = std::ptr::null_mut();
            let mut length = 0u32;
            buffer.Lock(&mut data, None, Some(&mut length))?;
            if !data.is_null() {
                let bytes = std::slice::from_raw_parts(data, length as usize);
                let frames = bytes.len() / frame_bytes;
                if frames > 0 {
                    let code = write_with(
                        POST,
                        frames as u32,
                        format.channels,
                        format.rate,
                        format.mask,
                        pts,
                        STREAM_UNKNOWN,
                        |dst, copy| {
                            convert(
                                &bytes[..copy * frame_bytes],
                                format.container,
                                format.float,
                                dst,
                            )
                        },
                    );
                    if code < 0 && code != super::E_NOT_ARMED {
                        LAST_ERROR.store(code, Ordering::Release);
                    }
                }
            }
            buffer.Unlock()?;
            // Later buffers of one sample carry no time of their own: the capture continues from the frames.
            pts = PTS_NONE;
        }
        Ok(())
    }
}

/// Frames in a sample, for the readout.
fn frames_in(sample: &IMFSample, format: Pcm) -> u64 {
    // SAFETY: a live sample.
    let bytes = unsafe { sample.GetTotalLength() }.unwrap_or(0);
    u64::from(bytes) / (format.container as u64 * u64::from(format.channels)).max(1)
}

impl IMFTransform_Impl for TapEffect_Impl {
    fn GetStreamLimits(
        &self,
        input_minimum: *mut u32,
        input_maximum: *mut u32,
        output_minimum: *mut u32,
        output_maximum: *mut u32,
    ) -> windows::core::Result<()> {
        for out in [input_minimum, input_maximum, output_minimum, output_maximum] {
            if out.is_null() {
                return Err(E_POINTER.into());
            }
            // SAFETY: checked non-null; Media Foundation passes writable slots.
            unsafe { out.write(1) };
        }
        Ok(())
    }

    fn GetStreamCount(&self, inputs: *mut u32, outputs: *mut u32) -> windows::core::Result<()> {
        if inputs.is_null() || outputs.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: checked non-null.
        unsafe {
            inputs.write(1);
            outputs.write(1);
        }
        Ok(())
    }

    fn GetStreamIDs(&self, _: u32, _: *mut u32, _: u32, _: *mut u32) -> windows::core::Result<()> {
        // Fixed stream IDs (0), as the docs allow.
        Err(E_NOTIMPL.into())
    }

    fn GetInputStreamInfo(
        &self,
        id: u32,
        info: *mut MFT_INPUT_STREAM_INFO,
    ) -> windows::core::Result<()> {
        check_stream(id)?;
        if info.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: checked non-null. No latency, no lookahead, any sample size and alignment.
        unsafe { info.write(MFT_INPUT_STREAM_INFO::default()) };
        Ok(())
    }

    fn GetOutputStreamInfo(&self, id: u32) -> windows::core::Result<MFT_OUTPUT_STREAM_INFO> {
        check_stream(id)?;
        // The effect hands on the input sample itself: it allocates no output.
        Ok(MFT_OUTPUT_STREAM_INFO {
            dwFlags: (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_WHOLE_SAMPLES.0)
                as u32,
            cbSize: 0,
            cbAlignment: 0,
        })
    }

    fn GetAttributes(&self) -> windows::core::Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }

    fn GetInputStreamAttributes(&self, _: u32) -> windows::core::Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }

    fn GetOutputStreamAttributes(&self, _: u32) -> windows::core::Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }

    fn DeleteInputStream(&self, _: u32) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn AddInputStreams(&self, _: u32, _: *const u32) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetInputAvailableType(&self, id: u32, index: u32) -> windows::core::Result<IMFMediaType> {
        check_stream(id)?;
        let state = self.state();
        if let Some(output) = &state.output {
            return if index == 0 {
                Ok(output.clone())
            } else {
                Err(MF_E_NO_MORE_TYPES.into())
            };
        }
        match index {
            0 => partial_type(&MFAudioFormat_Float),
            1 => partial_type(&MFAudioFormat_PCM),
            _ => Err(MF_E_NO_MORE_TYPES.into()),
        }
    }

    fn GetOutputAvailableType(&self, id: u32, index: u32) -> windows::core::Result<IMFMediaType> {
        check_stream(id)?;
        let state = self.state();
        match (&state.input, index) {
            (Some(input), 0) => Ok(input.clone()),
            (Some(_), _) => Err(MF_E_NO_MORE_TYPES.into()),
            (None, _) => Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()),
        }
    }

    fn SetInputType(
        &self,
        id: u32,
        media_type: Ref<IMFMediaType>,
        flags: u32,
    ) -> windows::core::Result<()> {
        check_stream(id)?;
        let test_only = flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0;
        let mut state = self.state();
        let Some(media_type) = media_type.as_ref() else {
            if !test_only {
                state.input = None;
                state.format = None;
            }
            return Ok(());
        };
        let format = pcm(media_type).ok_or_else(refuse)?;
        if test_only {
            return Ok(());
        }
        if state.format.is_some_and(|old| old != format) {
            // A new type mid-stream (another track or Media Foundation's switch).
            let _ = event(POST, EVENT_SWITCH, PTS_NONE, STREAM_UNKNOWN);
        }
        // Output always equals input: a different input clears the output until Media Foundation sets it again.
        if state
            .output
            .as_ref()
            .is_some_and(|output| !same_type(output, media_type))
        {
            state.output = None;
        }
        state.input = Some(media_type.clone());
        state.format = Some(format);
        INPUT_FORMAT.store(format.format, Ordering::Release);
        CHANNELS.store(format.channels, Ordering::Release);
        RATE.store(format.rate, Ordering::Release);
        Ok(())
    }

    fn SetOutputType(
        &self,
        id: u32,
        media_type: Ref<IMFMediaType>,
        flags: u32,
    ) -> windows::core::Result<()> {
        check_stream(id)?;
        let test_only = flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0;
        let mut state = self.state();
        let Some(media_type) = media_type.as_ref() else {
            if !test_only {
                state.output = None;
            }
            return Ok(());
        };
        pcm(media_type).ok_or_else(refuse)?;
        // Never a conversion: the output must be the input's type.
        if state
            .input
            .as_ref()
            .is_some_and(|input| !same_type(input, media_type))
        {
            return Err(refuse());
        }
        if !test_only {
            state.output = Some(media_type.clone());
        }
        Ok(())
    }

    fn GetInputCurrentType(&self, id: u32) -> windows::core::Result<IMFMediaType> {
        check_stream(id)?;
        self.state()
            .input
            .clone()
            .ok_or_else(|| MF_E_TRANSFORM_TYPE_NOT_SET.into())
    }

    fn GetOutputCurrentType(&self, id: u32) -> windows::core::Result<IMFMediaType> {
        check_stream(id)?;
        self.state()
            .output
            .clone()
            .ok_or_else(|| MF_E_TRANSFORM_TYPE_NOT_SET.into())
    }

    fn GetInputStatus(&self, id: u32) -> windows::core::Result<u32> {
        check_stream(id)?;
        let state = self.state();
        if state.input.is_none() {
            return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into());
        }
        Ok(if state.pending.is_none() {
            MFT_INPUT_STATUS_ACCEPT_DATA.0 as u32
        } else {
            0
        })
    }

    fn GetOutputStatus(&self) -> windows::core::Result<u32> {
        let state = self.state();
        Ok(if state.pending.is_some() {
            MFT_OUTPUT_STATUS_SAMPLE_READY.0 as u32
        } else {
            0
        })
    }

    fn SetOutputBounds(&self, _: i64, _: i64) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ProcessEvent(&self, _: u32, _: Ref<IMFMediaEvent>) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ProcessMessage(&self, message: MFT_MESSAGE_TYPE, _: usize) -> windows::core::Result<()> {
        if message == MFT_MESSAGE_COMMAND_FLUSH {
            self.state().pending = None;
            let _ = event(POST, EVENT_DISCONTINUITY, PTS_NONE, STREAM_UNKNOWN);
        }
        // Drain, end of stream and streaming notifications need nothing: one sample at most is held.
        Ok(())
    }

    fn ProcessInput(&self, id: u32, sample: Ref<IMFSample>, _: u32) -> windows::core::Result<()> {
        check_stream(id)?;
        let sample = sample
            .as_ref()
            .ok_or(windows::core::Error::from(E_POINTER))?;
        let mut state = self.state();
        let Some(format) = state.format else {
            return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into());
        };
        if state.pending.is_some() {
            return Err(MF_E_NOTACCEPTING.into());
        }
        if armed(POST) {
            tap(sample, format);
        }
        SAMPLES.fetch_add(1, Ordering::AcqRel);
        FRAMES.fetch_add(frames_in(sample, format), Ordering::AcqRel);
        state.pending = Some(sample.clone());
        Ok(())
    }

    fn ProcessOutput(
        &self,
        _: u32,
        count: u32,
        buffers: *mut MFT_OUTPUT_DATA_BUFFER,
        status: *mut u32,
    ) -> windows::core::Result<()> {
        if count == 0 || buffers.is_null() || status.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let mut state = self.state();
        if state.output.is_none() {
            return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into());
        }
        let Some(sample) = state.pending.take() else {
            return Err(MF_E_TRANSFORM_NEED_MORE_INPUT.into());
        };
        // SAFETY: Media Foundation passes `count` (>= 1) writable output buffers and a writable status.
        unsafe {
            let out = &mut *buffers;
            if let Some(given) = out.pSample.as_ref() {
                // A caller-allocated sample (we declared PROVIDES_SAMPLES, so unexpected): move our buffers and
                // attributes into it, still without copying audio.
                let moved: windows::core::Result<()> = (|| {
                    given.RemoveAllBuffers()?;
                    for index in 0..sample.GetBufferCount()? {
                        given.AddBuffer(&sample.GetBufferByIndex(index)?)?;
                    }
                    sample.CopyAllItems(given)?;
                    if let Ok(time) = sample.GetSampleTime() {
                        given.SetSampleTime(time)?;
                    }
                    if let Ok(duration) = sample.GetSampleDuration() {
                        given.SetSampleDuration(duration)?;
                    }
                    Ok(())
                })();
                if let Err(error) = moved {
                    LAST_ERROR.store(error.code().0, Ordering::Release);
                    return Err(error);
                }
            } else {
                *out.pSample = Some(sample);
            }
            out.dwStatus = 0;
            status.write(0);
        }
        Ok(())
    }
}
