//! Image subtitles (PGS, DVD, DVB) as the film's own packets: the packet ABI (`bale_sub_packets_*` in `lib.rs`) and the track
//! that draws them. HuitzilAV decodes and times them (`huitzil-subtitles`); this hands it the packets and turns its pictures into
//! the overlay's. FFmpegInteropX pushes them on its demux thread with the token of `bitmap`, undecoded. A track lives on the
//! overlay's render thread, where a picture is decoded when its time has come.
//!
//! Everything here is platform-independent; the drawing is in `overlay`.

use std::sync::Arc;

use huitzil_core::{CodecConfig, CodecId, PacketBuf, Rational, TrackKind};
use huitzil_subtitles::{Pixels, Subtitles};

use super::bitmap::{Event, Rect};
use super::{E_INVALIDARG, E_POINTER};

/// Returned by `bale_sub_packets_abi_version`; bumped whenever `bale_sub_packets_push` or its struct changes.
pub const PACKETS_ABI_VERSION: u32 = 1;

/// No subtitle packet comes near it; a size beyond it is a mistake.
const MAX_PACKET_BYTES: usize = 32 << 20;
/// The setup bytes are a few numbers or the text of an `.idx` file.
const MAX_SETUP_BYTES: usize = 1 << 20;

/// One packet of a subtitle stream, as the demuxer read it (BaleSubPackets.h in FFmpegInteropX).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BaleSubPacket {
    /// `size_of::<BaleSubPacket>()`.
    pub struct_size: u32,
    /// 1 PGS, 2 DVD, 3 DVB.
    pub codec: u32,
    pub data: *const u8,
    pub size: usize,
    /// The stream's setup bytes, the same with every packet.
    pub extradata: *const u8,
    pub extradata_size: usize,
    /// Media timeline; `i64::MIN` if the packet has no time.
    pub pts_us: i64,
    /// 0 if unknown.
    pub duration_us: i64,
    /// Decoded video frame size; not positive when unknown.
    pub video_w: i32,
    pub video_h: i32,
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<BaleSubPacket>() == 64);

/// A copied packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    codec: CodecId,
    setup: Vec<u8>,
    data: Vec<u8>,
    pts_us: Option<i64>,
    duration_us: i64,
    video: Option<(u32, u32)>,
}

impl Packet {
    /// Copies what `packet` points to: `E_POINTER` for a missing pointer, `E_INVALIDARG` for another struct, an unknown codec
    /// or a size that no packet has.
    ///
    /// # Safety
    /// `packet` must be null or point to a readable packet whose `data` and `extradata` have as many readable bytes as it says.
    pub unsafe fn copy_from(packet: *const BaleSubPacket) -> Result<Packet, i32> {
        if packet.is_null() {
            return Err(E_POINTER);
        }
        // SAFETY: the caller guarantees a readable packet; nothing is assumed about alignment.
        let raw = unsafe { packet.read_unaligned() };
        if raw.struct_size as usize != size_of::<BaleSubPacket>()
            || raw.size > MAX_PACKET_BYTES
            || raw.extradata_size > MAX_SETUP_BYTES
        {
            return Err(E_INVALIDARG);
        }
        let codec = match raw.codec {
            1 => CodecId::HdmvPgs,
            2 => CodecId::DvdSubtitle,
            3 => CodecId::DvbSubtitle,
            _ => return Err(E_INVALIDARG),
        };
        let size = |w: i32, h: i32| (w > 0 && h > 0).then_some((w as u32, h as u32));
        Ok(Packet {
            codec,
            // SAFETY: forwarded contract.
            setup: unsafe { bytes(raw.extradata, raw.extradata_size) }?,
            // SAFETY: forwarded contract.
            data: unsafe { bytes(raw.data, raw.size) }?,
            pts_us: (raw.pts_us != i64::MIN).then_some(raw.pts_us),
            duration_us: raw.duration_us.max(0),
            video: size(raw.video_w, raw.video_h),
        })
    }

    fn into_huitzil(self) -> huitzil_core::Packet {
        huitzil_core::Packet {
            side_data: Vec::new(),
            track_id: 0,
            pts: self.pts_us,
            dts: self.pts_us,
            duration: self.duration_us,
            keyframe: true,
            pos: 0,
            data: PacketBuf::from_vec(self.data),
            trim_start_samples: 0,
            trim_end_samples: 0,
        }
    }
}

/// # Safety
/// `data` has `size` readable bytes, or `size` is 0.
unsafe fn bytes(data: *const u8, size: usize) -> Result<Vec<u8>, i32> {
    match (size, data.is_null()) {
        (0, _) => Ok(Vec::new()),
        (_, true) => Err(E_POINTER),
        // SAFETY: not null, and the caller guarantees `size` bytes.
        _ => Ok(unsafe { std::slice::from_raw_parts(data, size) }.to_vec()),
    }
}

/// Counts in microseconds.
fn track(codec: CodecId, setup: Vec<u8>) -> huitzil_core::Track {
    huitzil_core::Track {
        block_addition_mappings: Vec::new(),
        id: 0,
        kind: TrackKind::Subtitle,
        time_base: Rational::new(1, 1_000_000),
        codec: CodecConfig {
            codec,
            extradata: setup,
            video: None,
            audio: None,
            nal_format: None,
        },
        language: None,
        default: false,
        duration: None,
        name: None,
        forced: false,
        hearing_impaired: false,
        visual_impaired: false,
        original: false,
        commentary: false,
        codec_delay_ns: None,
        seek_preroll_ns: None,
    }
}

/// What the packets of one subtitle stream show.
#[derive(Default)]
pub struct PacketTrack {
    drawer: Option<Subtitles>,
    video: Option<(u32, u32)>,
    /// Packets since the last [`PacketTrack::forget`].
    count: u32,
    shown: Option<Arc<Event>>,
}

impl PacketTrack {
    /// A seek: nothing is shown until the next packets.
    pub fn forget(&mut self) {
        if let Some(drawer) = &mut self.drawer {
            drawer.reset();
        }
        self.count = 0;
        self.shown = None;
    }

    /// Another stream, or none.
    pub fn end(&mut self) {
        *self = Self::default();
    }

    pub fn push(&mut self, mut packet: Packet) {
        self.video = packet.video.or(self.video);
        self.count = self.count.saturating_add(1);
        if self.drawer.is_none() {
            let track = track(packet.codec, std::mem::take(&mut packet.setup));
            self.drawer = Subtitles::new(&track).ok();
        }
        if let Some(drawer) = &mut self.drawer {
            // A damaged packet is left out, and so is one too many: 32 MiB are waiting then.
            let _ = drawer.push(&packet.into_huitzil());
        }
    }

    pub fn len(&self) -> u32 {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The picture at `now_ms`, the same allocation for as long as it stays.
    pub fn visible(&mut self, now_ms: i64) -> Option<Arc<Event>> {
        let drawer = self.drawer.as_mut()?;
        let due = drawer.next_change();
        // The size is only for text.
        match drawer.draw(now_ms.saturating_mul(1000), (0, 0)) {
            Ok(picture) if !picture.changed => {}
            Ok(picture) => {
                let since = due.map_or(now_ms, |due| ms(due).min(now_ms));
                let event = event(&picture, since, self.video);
                #[cfg(feature = "debug-probes")]
                super::bitmap_log::with(|log| log.record(&event, super::S_OK));
                self.shown = (!event.rects.is_empty()).then(|| Arc::new(event));
            }
            // A damaged packet clears the screen until the next subtitle.
            Err(_) => self.shown = None,
        }
        self.shown.clone()
    }

    /// The first moment after the last [`PacketTrack::visible`] at which the picture can change; `None` when nothing that came
    /// so far changes it any more.
    pub fn next_boundary(&self) -> Option<i64> {
        self.drawer.as_ref()?.next_change().map(ms)
    }
}

/// The first whole millisecond at which `us` has been reached.
fn ms(us: i64) -> i64 {
    us.saturating_add(999).div_euclid(1000)
}

fn event(picture: &huitzil_subtitles::Picture, start_ms: i64, video: Option<(u32, u32)>) -> Event {
    let (w, h) = picture.canvas;
    let rects = picture.images.iter().filter_map(|image| {
        let Pixels::Rgba(pixels) = &image.pixels else {
            // Letters, which these formats don't have.
            return None;
        };
        let pixels = Arc::clone(pixels);
        let mut rect = Rect::from_rgba(image.x, image.y, image.width, image.height, pixels)?;
        rect.forced = image.forced;
        Some(rect)
    });
    Event {
        start_ms,
        end_ms: None,
        canvas: (w > 0 && h > 0).then_some((w, h)),
        video,
        rects: rects.collect(),
    }
}

#[cfg(test)]
#[path = "packets_tests.rs"]
mod tests;
