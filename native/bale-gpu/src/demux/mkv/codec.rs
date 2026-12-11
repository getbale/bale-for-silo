//! Per-codec knowledge the Matroska demuxer needs: FFmpeg's codec names and numbers for a CodecID, extradata in
//! FFmpeg's form, and frame sample counts for tracks without a known block duration. Sample counts come from the
//! codec specifications (ISO 14496-3 AAC, ATSC A/52 AC-3/E-AC-3, ETSI TS 102 114 DTS core, ISO 11172-3/13818-3
//! MPEG audio, RFC 6716 Opus, the Vorbis I spec); names and extradata forms from ffprobe output (behaviour only).

use crate::codecpar::{
    CODEC_AV1, CODEC_H264, CODEC_HEVC, CODEC_MPEG2, CODEC_MPEG4, CODEC_VC1, CODEC_VP8, CODEC_VP9,
    CODEC_WMV3,
};
use std::ffi::CStr;

pub const AAC: u32 = 0x101;
pub const AC3: u32 = 0x102;
pub const EAC3: u32 = 0x103;
pub const DTS: u32 = 0x104;
pub const TRUEHD: u32 = 0x105;
pub const MP3: u32 = 0x106;
pub const MP2: u32 = 0x107;
pub const MP1: u32 = 0x108;
pub const OPUS: u32 = 0x109;
pub const VORBIS: u32 = 0x10A;
pub const FLAC: u32 = 0x10B;
pub const ALAC: u32 = 0x10C;
pub const PCM_S16LE: u32 = 0x10D;
pub const PCM_S16BE: u32 = 0x10E;
pub const PCM_S24LE: u32 = 0x10F;
pub const PCM_S24BE: u32 = 0x110;
pub const PCM_S32LE: u32 = 0x111;
pub const PCM_S32BE: u32 = 0x112;
pub const PCM_F32LE: u32 = 0x113;
pub const PCM_F64LE: u32 = 0x114;
pub const PCM_U8: u32 = 0x115;
pub const SUBRIP: u32 = 0x201;
pub const ASS: u32 = 0x202;
pub const WEBVTT: u32 = 0x203;
pub const DVD_SUBTITLE: u32 = 0x204;
pub const DVB_SUBTITLE: u32 = 0x205;
pub const HDMV_PGS: u32 = 0x206;
pub const MOV_TEXT: u32 = 0x207;
pub const DVB_TELETEXT: u32 = 0x208;
pub const ATTACHMENT: u32 = 0x301;
pub const MJPEG: u32 = 0x302;
pub const PNG: u32 = 0x303;
pub const BIN_DATA: u32 = 0x304;

/// (codec number, FFmpeg codec name) for a track. `bits` = BitDepth (PCM), `cp` = CodecPrivate.
pub fn identify(codec_id: &str, cp: &[u8], bits: u64) -> (u32, &'static CStr) {
    match codec_id {
        "V_MPEG4/ISO/AVC" => (CODEC_H264, c"h264"),
        "V_MPEGH/ISO/HEVC" => (CODEC_HEVC, c"hevc"),
        "V_AV1" => (CODEC_AV1, c"av1"),
        "V_VP9" => (CODEC_VP9, c"vp9"),
        "V_VP8" => (CODEC_VP8, c"vp8"),
        "V_MPEG2" => (CODEC_MPEG2, c"mpeg2video"),
        "V_MPEG1" => (0, c"mpeg1video"),
        "V_MPEG4/ISO/ASP" | "V_MPEG4/ISO/SP" | "V_MPEG4/ISO/AP" => (CODEC_MPEG4, c"mpeg4"),
        "V_MPEG4/MS/V3" => (0, c"msmpeg4v3"),
        "V_THEORA" => (0, c"theora"),
        "V_PRORES" => (0, c"prores"),
        "V_MJPEG" => (0, c"mjpeg"),
        "V_MS/VFW/FOURCC" => match cp.get(16..20).unwrap_or(b"????") {
            b"XVID" | b"DIVX" | b"DX50" | b"FMP4" | b"xvid" | b"divx" => (CODEC_MPEG4, c"mpeg4"),
            b"WVC1" => (CODEC_VC1, c"vc1"),
            b"WMV3" => (CODEC_WMV3, c"wmv3"),
            b"H264" | b"AVC1" | b"avc1" => (CODEC_H264, c"h264"),
            b"DIV3" => (0, c"msmpeg4v3"),
            _ => (0, c"V_MS/VFW/FOURCC"),
        },
        id if id.starts_with("A_AAC") => (AAC, c"aac"),
        "A_AC3" => (AC3, c"ac3"),
        "A_EAC3" => (EAC3, c"eac3"),
        id if id.starts_with("A_DTS") => (DTS, c"dts"),
        "A_TRUEHD" => (TRUEHD, c"truehd"),
        "A_MLP" => (0, c"mlp"),
        "A_FLAC" => (FLAC, c"flac"),
        "A_OPUS" => (OPUS, c"opus"),
        "A_VORBIS" => (VORBIS, c"vorbis"),
        "A_MPEG/L3" => (MP3, c"mp3"),
        "A_MPEG/L2" => (MP2, c"mp2"),
        "A_MPEG/L1" => (MP1, c"mp1"),
        "A_ALAC" => (ALAC, c"alac"),
        "A_PCM/INT/LIT" => match bits {
            8 => (PCM_U8, c"pcm_u8"),
            24 => (PCM_S24LE, c"pcm_s24le"),
            32 => (PCM_S32LE, c"pcm_s32le"),
            _ => (PCM_S16LE, c"pcm_s16le"),
        },
        "A_PCM/INT/BIG" => match bits {
            8 => (PCM_U8, c"pcm_u8"),
            24 => (PCM_S24BE, c"pcm_s24be"),
            32 => (PCM_S32BE, c"pcm_s32be"),
            _ => (PCM_S16BE, c"pcm_s16be"),
        },
        "A_PCM/FLOAT/IEEE" => match bits {
            64 => (PCM_F64LE, c"pcm_f64le"),
            _ => (PCM_F32LE, c"pcm_f32le"),
        },
        "A_MS/ACM" => match cp.get(0..2).map(|b| u16::from_le_bytes([b[0], b[1]])) {
            Some(0x2000) => (AC3, c"ac3"),
            Some(0x2001) => (DTS, c"dts"),
            Some(0x0055) => (MP3, c"mp3"),
            Some(0x0050) => (MP2, c"mp2"),
            Some(0x00FF) | Some(0x1610) => (AAC, c"aac"),
            _ => (0, c"A_MS/ACM"),
        },
        "S_TEXT/UTF8" | "S_TEXT/ASCII" => (SUBRIP, c"subrip"),
        "S_TEXT/ASS" | "S_TEXT/SSA" | "S_ASS" | "S_SSA" => (ASS, c"ass"),
        "S_TEXT/WEBVTT" => (WEBVTT, c"webvtt"),
        "S_VOBSUB" => (DVD_SUBTITLE, c"dvd_subtitle"),
        "S_HDMV/PGS" => (HDMV_PGS, c"hdmv_pgs_subtitle"),
        "S_DVBSUB" => (DVB_SUBTITLE, c"dvb_subtitle"),
        "S_HDMV/TEXTST" => (0, c"hdmv_text_subtitle"),
        _ => (0, c"unknown"),
    }
}

/// Extradata as FFmpeg hands it to decoders (AVCodecParameters.extradata).
pub fn extradata(codec_id: &str, cp: &[u8]) -> Vec<u8> {
    match codec_id {
        "V_MS/VFW/FOURCC" => cp.get(40..).map(<[u8]>::to_vec).unwrap_or_default(),
        "A_MS/ACM" => {
            let Some(cb) = cp
                .get(16..18)
                .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
            else {
                return Vec::new();
            };
            cp.get(18..18 + cb).map(<[u8]>::to_vec).unwrap_or_default()
        }
        "A_ALAC" => {
            // The 'alac' atom: size, tag, version/flags, then the cookie.
            let mut v = Vec::with_capacity(12 + cp.len());
            v.extend_from_slice(&((12 + cp.len()) as u32).to_be_bytes());
            v.extend_from_slice(b"alac");
            v.extend_from_slice(&[0, 0, 0, 0]);
            v.extend_from_slice(cp);
            v
        }
        // "fLaC" + metadata blocks; decoders get the 34-byte STREAMINFO body.
        "A_FLAC" if cp.starts_with(b"fLaC") && cp.len() >= 42 && cp[4] & 0x7F == 0 => {
            cp[8..42].to_vec()
        }
        // Codec feature records, not decoder setup: FFmpeg drops them.
        "V_VP8" | "V_VP9" => Vec::new(),
        _ => cp.to_vec(),
    }
}

/// The layout in a FLAC CodecPrivate's Vorbis comment WAVEFORMATEXTENSIBLE_CHANNEL_MASK, 0 = none.
pub fn flac_channel_mask(cp: &[u8]) -> u64 {
    fn le(b: &[u8], at: usize) -> Option<usize> {
        let s = b.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
    }
    fn comment(b: &[u8]) -> Option<u64> {
        let mut at = 4 + le(b, 0)?;
        let count = le(b, at)?;
        at += 4;
        for _ in 0..count {
            let n = le(b, at)?;
            let entry = b.get(at + 4..(at + 4).checked_add(n)?)?;
            at += 4 + n;
            let Some(eq) = entry.iter().position(|&c| c == b'=') else {
                continue;
            };
            if entry[..eq].eq_ignore_ascii_case(b"WAVEFORMATEXTENSIBLE_CHANNEL_MASK") {
                let v = std::str::from_utf8(&entry[eq + 1..]).ok()?.trim();
                return match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
                    Some(hex) => u64::from_str_radix(hex, 16).ok(),
                    None => v.parse().ok(),
                };
            }
        }
        None
    }
    if cp.len() < 42 || cp[4] & 0x7F != 0 {
        return 0;
    }
    let mut at = 42;
    while let Some(h) = cp.get(at..at + 4) {
        let n = u32::from_be_bytes([0, h[1], h[2], h[3]]) as usize;
        let Some(body) = cp.get(at + 4..at + 4 + n) else {
            break;
        };
        if h[0] & 0x7F == 4
            && let Some(mask) = comment(body)
        {
            return if mask & !0x3FFFF == 0 { mask } else { 0 };
        }
        at += 4 + n;
    }
    0
}

/// VFW biCompression / ACM wFormatTag, as FFmpeg's codec_tag.
pub fn codec_tag(codec_id: &str, cp: &[u8]) -> u32 {
    match codec_id {
        "V_MS/VFW/FOURCC" => cp
            .get(16..20)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        "A_MS/ACM" => cp
            .get(0..2)
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as u32),
        _ => 0,
    }
}

/// VobSub canvas size from the .idx text ("size: WxH").
pub fn vobsub_size(cp: &[u8]) -> Option<(u32, u32)> {
    let text = String::from_utf8_lossy(cp);
    let v = text.lines().find_map(|l| l.trim().strip_prefix("size:"))?;
    let (w, h) = v.trim().split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// Samples per frame when fixed (codecpar.frame_size), 0 otherwise.
pub fn fixed_frame_size(codec_id: &str, cp: &[u8]) -> u32 {
    match codec_id {
        id if id.starts_with("A_AAC") => aac_frame(cp),
        "A_AC3" => 1536,
        _ => 0,
    }
}

fn aac_frame(cp: &[u8]) -> u32 {
    // AudioSpecificConfig: objectType(5) freqIndex(4) channelConfig(4) frameLengthFlag(1).
    let short = cp.len() >= 2 && cp[0] >> 3 != 31 && cp[1] & 0x04 != 0;
    if short { 960 } else { 1024 }
}

/// Samples in one coded frame from its own header (or AAC's AudioSpecificConfig).
pub fn frame_samples(codec_id: &str, cp: &[u8], pkt: &[u8]) -> Option<u32> {
    match codec_id {
        id if id.starts_with("A_AAC") => Some(aac_frame(cp)),
        "A_AC3" => Some(1536),
        "A_EAC3" => {
            if pkt.len() < 5 || pkt[0] != 0x0B || pkt[1] != 0x77 {
                return None;
            }
            let fscod = pkt[4] >> 6;
            let blocks = if fscod == 3 {
                6
            } else {
                [1, 2, 3, 6][((pkt[4] >> 4) & 3) as usize]
            };
            Some(blocks * 256)
        }
        id if id.starts_with("A_DTS") => {
            if pkt.len() < 6 || pkt[..4] != [0x7F, 0xFE, 0x80, 0x01] {
                return None;
            }
            let nblks = (((pkt[4] & 1) as u32) << 6) | (pkt[5] >> 2) as u32;
            Some((nblks + 1) * 32)
        }
        "A_MPEG/L3" | "A_MPEG/L2" | "A_MPEG/L1" => {
            if pkt.len() < 4 || pkt[0] != 0xFF || pkt[1] & 0xE0 != 0xE0 {
                return None;
            }
            let mpeg1 = (pkt[1] >> 3) & 3 == 3;
            match (pkt[1] >> 1) & 3 {
                3 => Some(384),
                2 => Some(1152),
                1 => Some(if mpeg1 { 1152 } else { 576 }),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Opus packet duration in 48 kHz samples from its TOC (RFC 6716 3.1).
pub fn opus_samples(pkt: &[u8]) -> Option<u32> {
    let toc = *pkt.first()?;
    let config = toc >> 3;
    let frame = match config {
        0..=11 => [480, 960, 1920, 2880][(config % 4) as usize],
        12..=15 => [480, 960][(config % 2) as usize],
        _ => [120, 240, 480, 960][(config % 4) as usize],
    };
    let count = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => (*pkt.get(1)? & 0x3F) as u32,
    };
    Some(frame * count)
}

/// Vorbis packet durations from the mode block flags (spec 4.3.1) and the previous block size.
#[derive(Clone, Debug)]
pub struct VorbisDur {
    bs: [u32; 2],
    mode_bits: u32,
    mode_long: Vec<bool>,
    prev: Option<u32>,
}

impl VorbisDur {
    pub fn from_codec_private(cp: &[u8]) -> Option<Self> {
        // Xiph lacing: count-1, then the sizes of the first two headers.
        if *cp.first()? != 2 {
            return None;
        }
        let mut p = 1;
        let mut sizes = [0usize; 2];
        for s in &mut sizes {
            loop {
                let b = *cp.get(p)?;
                p += 1;
                *s = s.checked_add(b as usize)?;
                if b != 255 {
                    break;
                }
            }
        }
        let ident = cp.get(p..p.checked_add(sizes[0])?)?;
        let setup = cp.get(p.checked_add(sizes[0])?.checked_add(sizes[1])?..)?;
        let ih = lewton::header::read_header_ident(ident).ok()?;
        let sh = lewton::header::read_header_setup(
            setup,
            ih.audio_channels,
            (ih.blocksize_0, ih.blocksize_1),
        )
        .ok()?;
        // lewton keeps the mode list private: ask it for the sample count of synthetic packets carrying mode
        // numbers 0..63 in 6 bits. It reads ilog(modes - 1) of those bits, so the answers repeat with that
        // period; numbers at or past the mode count fail. Short blocks give bs0/2.
        let bs = [
            1u32 << ih.blocksize_0.min(13),
            1u32 << ih.blocksize_1.min(13),
        ];
        let answers: Vec<Option<bool>> = (0..64u32)
            .map(|m| {
                let v: u32 = (m << 1) | (0b11 << 7);
                let pkt = v.to_le_bytes();
                match std::panic::catch_unwind(|| {
                    lewton::audio::get_decoded_sample_count(&ih, &sh, &pkt)
                }) {
                    Ok(Ok(n)) => Some(n as u32 != bs[0] / 2 || bs[0] == bs[1]),
                    _ => None,
                }
            })
            .collect();
        answers.first().copied().flatten()?;
        let mode_bits =
            (0..=6u32).find(|&w| (0..64usize).all(|m| answers[m] == answers[m % (1 << w)]))?;
        let mode_long: Vec<bool> = answers[..1 << mode_bits].iter().map_while(|x| *x).collect();
        Some(Self {
            bs,
            mode_bits,
            mode_long,
            prev: None,
        })
    }

    /// (previous block + this block) / 4. The first packet after a reset counts as if the previous block had
    /// its own size (FFmpeg's convention, measured; the spec says it yields nothing).
    pub fn samples(&mut self, pkt: &[u8]) -> Option<u32> {
        let b = *pkt.first()?;
        if b & 1 != 0 {
            return None;
        }
        let mode = if self.mode_bits == 0 {
            0
        } else {
            ((b >> 1) as u32) & ((1 << self.mode_bits) - 1)
        };
        let long = *self.mode_long.get(mode as usize)?;
        let cur = self.bs[long as usize];
        let out = (self.prev.unwrap_or(cur) + cur) / 4;
        self.prev = Some(cur);
        Some(out)
    }

    pub fn reset(&mut self) {
        self.prev = None;
    }
}

/// Whether a TrueHD/MLP access unit carries a major sync (format sync 0xF8726FBA TrueHD or 0xF8726FBB MLP
/// after the 4-byte access unit header).
pub fn mlp_major_sync(au: &[u8]) -> bool {
    au.get(4..8)
        .is_some_and(|s| s[..3] == [0xF8, 0x72, 0x6F] && s[3] & 0xFE == 0xBA)
}

/// Whether the first VOP (start code 00 00 01 B6) in an MPEG-4 Part 2 frame is a B-VOP (vop_coding_type 2), the
/// picture type FFmpeg's mpeg4video parser reports for the frame. Scans the frame, bounded by its size.
pub fn mpeg4_first_vop_is_b(data: &[u8]) -> bool {
    data.windows(5)
        .find(|w| w[..4] == [0, 0, 1, 0xB6])
        .is_some_and(|w| w[4] >> 6 == 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vop_type_and_major_sync() {
        assert!(mpeg4_first_vop_is_b(&[0, 0, 1, 0xB6, 0x80]));
        assert!(!mpeg4_first_vop_is_b(&[0, 0, 1, 0xB6, 0x40]));
        // The first VOP decides (packed bitstream: P then B).
        assert!(!mpeg4_first_vop_is_b(&[
            0, 0, 1, 0xB6, 0x40, 0, 0, 1, 0xB6, 0x80
        ]));
        assert!(!mpeg4_first_vop_is_b(&[0, 0, 1, 0xB6]));
        assert!(mlp_major_sync(&[0, 0, 0, 0, 0xF8, 0x72, 0x6F, 0xBA, 1]));
        assert!(!mlp_major_sync(&[0, 0, 0, 0, 0xF8, 0x72, 0x6F, 0xBC]));
    }

    #[test]
    fn opus_toc_durations() {
        assert_eq!(opus_samples(&[0xFC]), Some(960)); // config 31 (CELT 20 ms), one frame
        assert_eq!(opus_samples(&[0x03, 0x03]), Some(480 * 3));
        assert_eq!(opus_samples(&[]), None);
    }

    #[test]
    fn codec_names_and_extradata_forms() {
        assert_eq!(identify("A_PCM/INT/LIT", &[], 24).1, c"pcm_s24le");
        assert_eq!(
            identify("V_MS/VFW/FOURCC", &[0; 40], 0).1,
            c"V_MS/VFW/FOURCC"
        );
        let mut flac = b"fLaC".to_vec();
        flac.extend_from_slice(&[0x80, 0, 0, 34]);
        flac.extend(0..34u8);
        assert_eq!(extradata("A_FLAC", &flac), (0..34u8).collect::<Vec<_>>());
        assert_eq!(extradata("A_ALAC", &[1, 2]).len(), 14);
        assert!(extradata("V_VP9", &[1, 2]).is_empty());
        assert_eq!(vobsub_size(b"# x\nsize: 720x480\n"), Some((720, 480)));
    }
}
