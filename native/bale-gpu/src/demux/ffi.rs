//! The C ABI of `include/bale_demux.h` (ABI 1). Every export checks its pointers and struct sizes first (E_ARG
//! writes nothing), runs its body under `catch_unwind` (a panic returns E_DATA and poisons the handle: every later
//! call but destroy returns E_DATA), and writes only the ABI 1 bytes of the caller's output structs.

use super::audio_params::{self, AudioParams};
use super::demuxer::{Kind, NOPTS, SeekRequest, TRACK_ATTACHED_PIC};
use super::handle::Handle;
use super::io::{Error, Limits, Mem, PacketAlloc, Source};
use crate::codecpar::{BaleContainerVideo, BaleVideoParams, bale_codecpar_video};
use std::ffi::{c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{self, NonNull};

pub const ABI_VERSION: u32 = 1;

pub use super::demuxer::{FORMAT_MATROSKA, FORMAT_MPEGTS};

pub const OK: i32 = 0;
pub const EOF: i32 = 1;
pub const E_ARG: i32 = -1;
pub const E_DATA: i32 = -2;

pub const IO_SEEKABLE: u32 = 1;
pub const CFG_EAGER_INDEX: u32 = 1;
pub const CFG_WHOLE_PROBE: u32 = 2;
pub const SEEK_ANY: u32 = 1;
pub const UNKNOWN_SIZE: u64 = u64::MAX;

pub const IO_SIZE_1: u32 = 56;
pub const CONFIG_SIZE_1: u32 = 48;
pub const FORMAT_SIZE_1: u32 = 80;
pub const TRACK_SIZE_1: u32 = 200;
pub const AUDIO_PARAMS_SIZE_1: u32 = 80;
pub const CHAPTER_SIZE_1: u32 = 56;
pub const PACKET_SIZE_1: u32 = 144;
pub const STATS_SIZE_1: u32 = 64;

/// AV_PROFILE_UNKNOWN.
const PROFILE_UNKNOWN: i32 = -99;

/// Bounds of BaleDemuxConfig.read_chunk.
const MIN_READ_CHUNK: u32 = 4096;
const MAX_READ_CHUNK: u32 = 16 << 20;

pub type ReadAtFn =
    unsafe extern "C" fn(opaque: *mut c_void, offset: u64, buf: *mut u8, size: u64) -> i64;
pub type AbortedFn = unsafe extern "C" fn(opaque: *mut c_void) -> i32;
pub type AllocFn =
    unsafe extern "C" fn(opaque: *mut c_void, size: u64, token: *mut *mut c_void) -> *mut u8;
pub type ReleaseFn = unsafe extern "C" fn(opaque: *mut c_void, token: *mut c_void);

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BaleDemuxIo {
    pub struct_size: u32,
    pub flags: u32,
    pub size: u64,
    pub opaque: *mut c_void,
    pub read_at: Option<ReadAtFn>,
    pub aborted: Option<AbortedFn>,
    pub reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BaleDemuxAlloc {
    pub opaque: *mut c_void,
    pub alloc: Option<AllocFn>,
    pub release: Option<ReleaseFn>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BaleDemuxConfig {
    pub struct_size: u32,
    pub flags: u32,
    pub max_packet_bytes: u32,
    pub max_header_bytes: u32,
    pub max_index_entries: u32,
    pub read_chunk: u32,
    pub reserved: [u32; 6],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BaleDemuxFormat {
    pub struct_size: u32,
    pub format: u32,
    pub name: *const c_char,
    pub nb_tracks: u32,
    pub nb_chapters: u32,
    pub start_time: i64,
    pub duration: i64,
    pub bit_rate: i64,
    pub title: *const c_char,
    pub flags: u32,
    pub reserved: [u32; 5],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BaleDemuxAudioParams {
    pub struct_size: u32,
    /// `AP_*` bits.
    pub valid: u32,
    pub codec: u32,
    pub profile: i32,
    pub sample_rate: u32,
    pub channels: u32,
    pub channel_mask: u64,
    pub bits_per_raw_sample: u32,
    pub bits_per_coded_sample: u32,
    pub bit_rate: u64,
    pub frame_size: u32,
    pub reserved: [u32; 7],
}

impl From<AudioParams> for BaleDemuxAudioParams {
    fn from(p: AudioParams) -> Self {
        let mut valid = 0;
        let mut bit = |set: bool, bit: u32| valid |= if set { bit } else { 0 };
        bit(p.codec.is_some(), audio_params::AP_CODEC);
        bit(p.profile.is_some(), audio_params::AP_PROFILE);
        bit(p.sample_rate.is_some(), audio_params::AP_SAMPLE_RATE);
        bit(p.channels.is_some(), audio_params::AP_CHANNELS);
        bit(p.channel_mask.is_some(), audio_params::AP_CHANNEL_MASK);
        bit(
            p.bits_per_raw_sample.is_some(),
            audio_params::AP_BITS_PER_RAW_SAMPLE,
        );
        bit(
            p.bits_per_coded_sample.is_some(),
            audio_params::AP_BITS_PER_CODED_SAMPLE,
        );
        bit(p.bit_rate.is_some(), audio_params::AP_BIT_RATE);
        bit(p.frame_size.is_some(), audio_params::AP_FRAME_SIZE);
        Self {
            struct_size: AUDIO_PARAMS_SIZE_1,
            valid,
            codec: p.codec.unwrap_or(0),
            profile: p.profile.unwrap_or(PROFILE_UNKNOWN),
            sample_rate: p.sample_rate.unwrap_or(0),
            channels: p.channels.unwrap_or(0),
            channel_mask: p.channel_mask.unwrap_or(0),
            bits_per_raw_sample: p.bits_per_raw_sample.unwrap_or(0),
            bits_per_coded_sample: p.bits_per_coded_sample.unwrap_or(0),
            bit_rate: p.bit_rate.unwrap_or(0),
            frame_size: p.frame_size.unwrap_or(0),
            reserved: [0; 7],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BaleDemuxTrack {
    pub struct_size: u32,
    pub index: u32,
    pub kind: u32,
    pub codec: u32,
    pub codec_name: *const c_char,
    pub time_base_num: u32,
    pub time_base_den: u32,
    pub start_time: i64,
    pub duration: i64,
    pub disposition: u32,
    pub language: [c_char; 4],
    pub title: *const c_char,
    pub extradata: *const u8,
    pub extradata_size: u64,
    pub codec_tag: u32,
    pub bit_rate: u32,
    pub sample_rate: u32,
    pub channels: u32,
    pub channel_mask: u64,
    pub bits_per_coded_sample: u32,
    pub block_align: u32,
    pub frame_size: u32,
    pub initial_padding: u32,
    pub trailing_padding: u32,
    pub seek_preroll: u32,
    pub width: u32,
    pub height: u32,
    pub rotation: i32,
    pub flags: u32,
    pub file_name: *const c_char,
    pub mime_type: *const c_char,
    pub attachment_size: u64,
    pub reserved: [u32; 8],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BaleDemuxChapter {
    pub struct_size: u32,
    pub reserved0: u32,
    pub start_ns: i64,
    pub end_ns: i64,
    pub uid: u64,
    pub title: *const c_char,
    pub reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BaleDemuxPacket {
    pub struct_size: u32,
    pub track: u32,
    pub pts: i64,
    pub dts: i64,
    pub duration: i64,
    pub pos: i64,
    pub data: *mut u8,
    pub buffer: *mut c_void,
    pub size: u64,
    pub flags: u32,
    pub skip_samples: u32,
    pub discard_padding: u32,
    pub reserved0: u32,
    pub new_extradata: *const u8,
    pub new_extradata_size: u64,
    pub block_additional: *const u8,
    pub block_additional_size: u64,
    pub block_add_id: u64,
    pub reserved: [u32; 6],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BaleDemuxStats {
    pub struct_size: u32,
    pub resyncs: u32,
    pub read_calls: u64,
    pub read_bytes: u64,
    pub direct_bytes: u64,
    pub seeks: u64,
    pub dropped: u64,
    pub reserved: [u32; 4],
}

/// The caller's source.
struct CbSource {
    io: BaleDemuxIo,
    read_at: ReadAtFn,
}

impl Source for CbSource {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> super::io::Result<usize> {
        // SAFETY: the caller's callback contract (bale_demux.h): fills at most `size` bytes of `buf`.
        let n =
            unsafe { (self.read_at)(self.io.opaque, offset, buf.as_mut_ptr(), buf.len() as u64) };
        if n < 0 {
            return Err(Error::Io);
        }
        Ok((n as u64).min(buf.len() as u64) as usize)
    }
    fn size(&self) -> Option<u64> {
        (self.io.size != UNKNOWN_SIZE).then_some(self.io.size)
    }
    fn seekable(&self) -> bool {
        self.io.flags & IO_SEEKABLE != 0
    }
    fn aborted(&mut self) -> bool {
        // SAFETY: the caller's callback contract.
        self.io
            .aborted
            .is_some_and(|f| unsafe { f(self.io.opaque) } != 0)
    }
}

/// The caller's allocator.
struct CbAlloc {
    opaque: *mut c_void,
    alloc: AllocFn,
    release: ReleaseFn,
}

impl PacketAlloc for CbAlloc {
    fn alloc(&mut self, len: usize) -> Option<Mem> {
        let mut token = ptr::null_mut();
        // SAFETY: the caller's callback contract: NULL or len + PADDING writable bytes.
        let p = unsafe { (self.alloc)(self.opaque, len as u64, &mut token) };
        NonNull::new(p).map(|ptr| Mem { ptr, len, token })
    }
    fn release(&mut self, mem: Mem) {
        // SAFETY: the token came from this allocator and was never handed out.
        unsafe { (self.release)(self.opaque, mem.token) }
    }
}

/// The boxed handle behind `void*`.
pub(super) struct HandleBox {
    pub(super) h: Handle,
    pub(super) poisoned: bool,
    /// Side data of the last packet handed out (valid until the next read/seek/reset/destroy).
    side_additional: Option<(u64, Vec<u8>)>,
    side_extradata: Option<Vec<u8>>,
}

/// Runs `f` on a live, unpoisoned handle under catch_unwind.
///
/// # Safety
/// `handle` must be NULL or a pointer returned by `bale_demux_open` and not yet destroyed.
unsafe fn with<R: From<i32>>(handle: *mut c_void, f: impl FnOnce(&mut HandleBox) -> R) -> R {
    if handle.is_null() {
        return R::from(E_ARG);
    }
    // SAFETY: the caller's guarantee; handles are used by one thread at a time.
    let b = unsafe { &mut *(handle as *mut HandleBox) };
    if b.poisoned {
        return R::from(E_DATA);
    }
    match catch_unwind(AssertUnwindSafe(|| f(b))) {
        Ok(r) => r,
        Err(_) => {
            b.poisoned = true;
            R::from(E_DATA)
        }
    }
}

/// Reads the caller's struct_size and checks it against the ABI 1 size.
///
/// # Safety
/// `p` must be NULL or point to at least 4 readable bytes.
unsafe fn size_ok<T>(p: *const T, min: u32) -> bool {
    // SAFETY: checked non-null; every ABI struct starts with its u32 struct_size.
    !p.is_null() && unsafe { ptr::read_unaligned(p as *const u32) } >= min
}

/// Writes the ABI 1 bytes of `val` to `out`, keeping the caller's struct_size.
///
/// # Safety
/// `out` must be valid for writes of `size_of::<T>()` bytes (the caller's struct_size, checked >= ABI 1 size).
unsafe fn write_out<T: Copy>(out: *mut T, mut val: T) {
    // SAFETY: every ABI struct starts with u32 struct_size; out is valid per the contract.
    unsafe {
        let size = ptr::read_unaligned(out as *const u32);
        ptr::write_unaligned(&mut val as *mut T as *mut u32, size);
        ptr::copy_nonoverlapping(
            &val as *const T as *const u8,
            out as *mut u8,
            size_of::<T>(),
        );
    }
}

fn cstr_or_null(s: &Option<std::ffi::CString>) -> *const c_char {
    s.as_ref().map_or(ptr::null(), |c| c.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_demux_abi_version() -> u32 {
    ABI_VERSION
}

/// # Safety
/// `head` must point to `size` readable bytes when `size > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_probe(head: *const u8, size: u64, total_size: u64) -> u32 {
    if head.is_null() || size == 0 {
        return 0;
    }
    catch_unwind(|| {
        // SAFETY: the caller's guarantee.
        let b = unsafe { std::slice::from_raw_parts(head, size.min(isize::MAX as u64) as usize) };
        let total = (total_size != UNKNOWN_SIZE).then_some(total_size);
        super::demuxer::CONTAINERS
            .iter()
            .find(|c| (c.probe)(b, total))
            .map_or(0, |c| c.format)
    })
    .unwrap_or(0)
}

/// # Safety
/// `io`, `alloc` must be valid for their sizes (io->struct_size), `config` NULL or valid, `handle` writable.
/// The callbacks must follow `bale_demux.h` for the handle's lifetime.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_open(
    io: *const BaleDemuxIo,
    alloc: *const BaleDemuxAlloc,
    config: *const BaleDemuxConfig,
    formats: u32,
    handle: *mut *mut c_void,
) -> i32 {
    // SAFETY: each pointer is checked before it is read; the caller guarantees validity.
    unsafe {
        if handle.is_null() || !size_ok(io, IO_SIZE_1) || alloc.is_null() {
            return E_ARG;
        }
        if !config.is_null() && !size_ok(config, CONFIG_SIZE_1) {
            return E_ARG;
        }
        let io = *io;
        let alloc = *alloc;
        let cfg = if config.is_null() {
            BaleDemuxConfig::default()
        } else {
            *config
        };
        let (Some(read_at), Some(af), Some(rf)) = (io.read_at, alloc.alloc, alloc.release) else {
            return E_ARG;
        };
        let def = Limits::default();
        let pick = |v: u32, d: usize| if v == 0 { d } else { v as usize };
        let limits = Limits {
            max_packet_bytes: pick(cfg.max_packet_bytes, def.max_packet_bytes),
            max_header_bytes: pick(cfg.max_header_bytes, def.max_header_bytes),
            max_index_entries: pick(cfg.max_index_entries, def.max_index_entries),
            read_chunk: pick(cfg.read_chunk, def.read_chunk)
                .clamp(MIN_READ_CHUNK as usize, MAX_READ_CHUNK as usize),
            eager_index: cfg.flags & CFG_EAGER_INDEX != 0,
            whole_probe: cfg.flags & CFG_WHOLE_PROBE != 0,
            ..def
        };
        let r = catch_unwind(AssertUnwindSafe(|| {
            let src = Box::new(CbSource { io, read_at });
            let al = Box::new(CbAlloc {
                opaque: alloc.opaque,
                alloc: af,
                release: rf,
            });
            Handle::open(src, al, limits, formats)
        }));
        match r {
            Ok(Ok(h)) => {
                let b = Box::new(HandleBox {
                    h,
                    poisoned: false,
                    side_additional: None,
                    side_extradata: None,
                });
                *handle = Box::into_raw(b) as *mut c_void;
                OK
            }
            Ok(Err(e)) => e.code().min(-1),
            Err(_) => E_DATA,
        }
    }
}

/// # Safety
/// `handle` from bale_demux_open; `out` valid for its struct_size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_format(handle: *mut c_void, out: *mut BaleDemuxFormat) -> i32 {
    // SAFETY: checked here; the caller's guarantees.
    unsafe {
        if !size_ok(out, FORMAT_SIZE_1) {
            return E_ARG;
        }
        with(handle, |b| {
            let start = b.h.starts().1;
            let duration = b.h.format_duration();
            let f = b.h.format();
            let size = b.h.ctx.reader.size();
            let bit_rate = match (size, duration) {
                (Some(s), Some(d)) if d > 0 => {
                    (s as i128 * 8 * 1_000_000 / d as i128).min(i64::MAX as i128) as i64
                }
                _ => 0,
            };
            let v = BaleDemuxFormat {
                struct_size: 0,
                format: f.format,
                name: f.name.as_ptr(),
                nb_tracks: b.h.tracks().len() as u32,
                nb_chapters: b.h.chapters().len() as u32,
                start_time: start,
                duration: duration.unwrap_or(NOPTS),
                bit_rate,
                title: cstr_or_null(&f.title),
                flags: f.flags,
                reserved: [0; 5],
            };
            write_out(out, v);
            OK
        })
    }
}

/// # Safety
/// `handle` from bale_demux_open; `out` valid for its struct_size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_track(
    handle: *mut c_void,
    index: u32,
    out: *mut BaleDemuxTrack,
) -> i32 {
    // SAFETY: checked here; the caller's guarantees.
    unsafe {
        if !size_ok(out, TRACK_SIZE_1) {
            return E_ARG;
        }
        with(handle, |b| {
            if index as usize >= b.h.tracks().len() {
                return E_ARG;
            }
            let i = index as usize;
            let start = b.h.starts().0[i];
            let duration = b.h.durations()[i];
            let size = b.h.timings().size[i];
            let extradata = b.h.extradata(i);
            let (extradata, extradata_size) = if extradata.is_empty() {
                (ptr::null(), 0)
            } else {
                (extradata.as_ptr(), extradata.len() as u64)
            };
            let t = &b.h.tracks()[i];
            let lang = t.language.map(|c| c as c_char);
            let v = BaleDemuxTrack {
                struct_size: 0,
                index,
                kind: t.kind as u32,
                codec: t.codec,
                codec_name: t.codec_name.as_ptr(),
                time_base_num: t.time_base.0,
                time_base_den: t.time_base.1,
                start_time: start,
                duration,
                disposition: t.disposition,
                language: lang,
                title: cstr_or_null(&t.title),
                extradata,
                extradata_size,
                codec_tag: t.codec_tag,
                bit_rate: t.bit_rate,
                sample_rate: t.sample_rate,
                channels: t.channels,
                channel_mask: t.channel_mask,
                bits_per_coded_sample: t.bits_per_coded_sample,
                block_align: t.block_align,
                frame_size: t.frame_size,
                initial_padding: t.initial_padding,
                trailing_padding: t.trailing_padding,
                seek_preroll: t.seek_preroll,
                width: size.map_or(t.width, |s| s.0),
                height: size.map_or(t.height, |s| s.1),
                rotation: t.rotation,
                flags: t.flags,
                file_name: cstr_or_null(&t.file_name),
                mime_type: cstr_or_null(&t.mime_type),
                attachment_size: t.attachment_size,
                reserved: [0; 8],
            };
            write_out(out, v);
            OK
        })
    }
}

/// # Safety
/// `handle` from bale_demux_open; `out` valid for its struct_size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_chapter(
    handle: *mut c_void,
    index: u32,
    out: *mut BaleDemuxChapter,
) -> i32 {
    // SAFETY: checked here; the caller's guarantees.
    unsafe {
        if !size_ok(out, CHAPTER_SIZE_1) {
            return E_ARG;
        }
        with(handle, |b| {
            let Some(c) = b.h.chapters().get(index as usize) else {
                return E_ARG;
            };
            let v = BaleDemuxChapter {
                struct_size: 0,
                reserved0: 0,
                start_ns: c.start_ns,
                end_ns: c.end_ns,
                uid: c.uid,
                title: cstr_or_null(&c.title),
                reserved: [0; 4],
            };
            write_out(out, v);
            OK
        })
    }
}

/// # Safety
/// `handle` from bale_demux_open; `out` valid for its struct_size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_container_video(
    handle: *mut c_void,
    index: u32,
    out: *mut BaleContainerVideo,
) -> i32 {
    // SAFETY: checked here; the caller's guarantees.
    unsafe {
        if !size_ok(out, crate::codecpar::CONTAINER_SIZE_1) {
            return E_ARG;
        }
        with(handle, |b| {
            let Some((mut c, dovi)) = b.h.demux.container_video(index as usize) else {
                return E_ARG;
            };
            if !dovi.is_empty() {
                c.dovi_record = dovi.as_ptr();
                c.dovi_record_size = dovi.len() as u64;
            }
            write_out(out, c);
            OK
        })
    }
}

/// # Safety
/// `handle` from bale_demux_open; `out` valid for its struct_size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_video_params(
    handle: *mut c_void,
    index: u32,
    out: *mut BaleVideoParams,
) -> i32 {
    // SAFETY: checked here; the caller's guarantees.
    unsafe {
        if !size_ok(out, crate::codecpar::PARAMS_SIZE_1) {
            return E_ARG;
        }
        with(handle, |b| {
            let Some((mut c, dovi)) = b.h.demux.container_video(index as usize) else {
                return E_ARG;
            };
            let dovi = dovi.to_vec();
            if !dovi.is_empty() {
                c.dovi_record = dovi.as_ptr();
                c.dovi_record_size = dovi.len() as u64;
            }
            let extradata = b.h.extradata(index as usize).to_vec();
            let frame = b.h.first_keyframe(index as usize).unwrap_or(&[]);
            let mut p = BaleVideoParams {
                struct_size: crate::codecpar::PARAMS_SIZE_1,
                ..Default::default()
            };
            let r = bale_codecpar_video(
                &c,
                if extradata.is_empty() {
                    ptr::null()
                } else {
                    extradata.as_ptr()
                },
                extradata.len() as u64,
                if frame.is_empty() {
                    ptr::null()
                } else {
                    frame.as_ptr()
                },
                frame.len() as u64,
                &mut p,
            );
            if r != crate::codecpar::E_ARG {
                write_out(out, p);
            }
            r
        })
    }
}

/// # Safety
/// `handle` from bale_demux_open; `out` null or writable for out->struct_size bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_audio_params(
    handle: *mut c_void,
    index: u32,
    out: *mut BaleDemuxAudioParams,
) -> i32 {
    // SAFETY: checked here; the caller's guarantees.
    unsafe {
        if !size_ok(out, AUDIO_PARAMS_SIZE_1) {
            return E_ARG;
        }
        with(handle, |b| match b.h.audio_params(index as usize) {
            Some(p) => {
                write_out(out, p.into());
                OK
            }
            None => E_ARG,
        })
    }
}

/// # Safety
/// `handle` from bale_demux_open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_set_discard(
    handle: *mut c_void,
    index: u32,
    discard: u32,
) -> i32 {
    // SAFETY: the caller's guarantee.
    unsafe {
        with(handle, |b| {
            if index as usize >= b.h.tracks().len() || discard > 1 {
                return E_ARG;
            }
            b.h.set_discard(index as usize, discard == 1);
            OK
        })
    }
}

/// # Safety
/// `handle` from bale_demux_open; `out` valid for its struct_size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_read_packet(
    handle: *mut c_void,
    out: *mut BaleDemuxPacket,
) -> i32 {
    // SAFETY: checked here; the caller's guarantees.
    unsafe {
        if !size_ok(out, PACKET_SIZE_1) {
            return E_ARG;
        }
        with(handle, |b| {
            b.side_additional = None;
            b.side_extradata = None;
            match b.h.read_packet() {
                Ok(Some(mut p)) => {
                    let (data, buffer, size) = match p.data.take() {
                        Some(m) => (m.ptr.as_ptr(), m.token, m.len as u64),
                        None => (ptr::null_mut(), ptr::null_mut(), 0),
                    };
                    b.side_additional = p.block_additional.take();
                    b.side_extradata = p.new_extradata.take();
                    let (add, add_size, add_id) = b
                        .side_additional
                        .as_ref()
                        .map_or((ptr::null(), 0, 0), |(id, v)| {
                            (v.as_ptr(), v.len() as u64, *id)
                        });
                    let (nx, nx_size) = b
                        .side_extradata
                        .as_ref()
                        .map_or((ptr::null(), 0), |v| (v.as_ptr(), v.len() as u64));
                    let v = BaleDemuxPacket {
                        struct_size: 0,
                        track: p.track,
                        pts: p.pts,
                        dts: p.dts,
                        duration: p.duration,
                        pos: p.pos,
                        data,
                        buffer,
                        size,
                        flags: p.flags,
                        skip_samples: p.skip_samples,
                        discard_padding: p.discard_padding,
                        reserved0: 0,
                        new_extradata: nx,
                        new_extradata_size: nx_size,
                        block_additional: add,
                        block_additional_size: add_size,
                        block_add_id: add_id,
                        reserved: [0; 6],
                    };
                    write_out(out, v);
                    OK
                }
                Ok(None) => EOF,
                Err(e) => e.code(),
            }
        })
    }
}

/// # Safety
/// `handle` from bale_demux_open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_seek(
    handle: *mut c_void,
    track: i32,
    min_ts: i64,
    ts: i64,
    max_ts: i64,
    flags: u32,
) -> i32 {
    // SAFETY: the caller's guarantee.
    unsafe {
        with(handle, |b| {
            b.side_additional = None;
            b.side_extradata = None;
            let track = match track {
                -1 => None,
                t if t >= 0 => {
                    let Some(info) = b.h.tracks().get(t as usize) else {
                        return E_ARG;
                    };
                    if info.kind == Kind::Attachment || info.flags & TRACK_ATTACHED_PIC != 0 {
                        return E_ARG;
                    }
                    Some(t as usize)
                }
                _ => return E_ARG,
            };
            if min_ts > max_ts {
                return E_ARG;
            }
            let req = SeekRequest {
                track,
                min_ts,
                ts,
                max_ts,
                any: flags & SEEK_ANY != 0,
            };
            match b.h.seek(&req) {
                Ok(()) => OK,
                Err(e) => e.code(),
            }
        })
    }
}

/// # Safety
/// `handle` from bale_demux_open; `buf` writable for `size` bytes when `size > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_read_attachment(
    handle: *mut c_void,
    index: u32,
    offset: u64,
    buf: *mut u8,
    size: u64,
) -> i64 {
    if buf.is_null() && size > 0 {
        return E_ARG as i64;
    }
    // SAFETY: checked here; the caller's guarantees.
    unsafe {
        with(handle, |b| {
            if size == 0 {
                return 0i64;
            }
            let dst = std::slice::from_raw_parts_mut(buf, size.min(isize::MAX as u64) as usize);
            match b
                .h
                .demux
                .read_attachment(&mut b.h.ctx, index as usize, offset, dst)
            {
                Ok(n) => n as i64,
                Err(e) => e.code().min(-1) as i64,
            }
        })
    }
}

/// # Safety
/// `handle` NULL or from bale_demux_open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_reset(handle: *mut c_void) {
    // SAFETY: the caller's guarantee.
    unsafe {
        with(handle, |b| {
            b.side_additional = None;
            b.side_extradata = None;
            b.h.reset();
            OK
        });
    }
}

/// # Safety
/// `handle` from bale_demux_open; `out` valid for its struct_size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_stats(handle: *mut c_void, out: *mut BaleDemuxStats) -> i32 {
    // SAFETY: checked here; the caller's guarantees.
    unsafe {
        if !size_ok(out, STATS_SIZE_1) {
            return E_ARG;
        }
        with(handle, |b| {
            let s = b.h.ctx.reader.stats;
            let v = BaleDemuxStats {
                struct_size: 0,
                resyncs: s.resyncs,
                read_calls: s.read_calls,
                read_bytes: s.read_bytes,
                direct_bytes: s.direct_bytes,
                seeks: s.seeks,
                dropped: s.dropped,
                reserved: [0; 4],
            };
            write_out(out, v);
            OK
        })
    }
}

/// # Safety
/// `handle` NULL or from bale_demux_open; not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_demux_destroy(handle: *mut c_void) {
    if handle.is_null() {
        return;
    }
    // SAFETY: the caller's guarantee: a live handle from bale_demux_open, never used again.
    let mut b = unsafe { Box::from_raw(handle as *mut HandleBox) };
    // Packet memory still queued goes back to the caller's allocator, also after a panic: queues hand each
    // packet out (pop) before releasing it, so a packet is never released twice; a panic mid-way only leaks.
    let _ = catch_unwind(AssertUnwindSafe(|| b.h.close()));
    let _ = catch_unwind(AssertUnwindSafe(move || drop(b)));
}
