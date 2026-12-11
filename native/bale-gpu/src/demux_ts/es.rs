//! Elementary-stream knowledge the demuxer needs: codec identification, audio frame headers (to split
//! PES payloads into frames the way FFmpeg's packets come out), keyframe detection and in-band
//! parameter sets. Written from the codec specifications (ISO/IEC 11172-3, 13818-2/3/7, 14496-3,
//! ATSC A/52, ETSI TS 102 114, public Dolby TrueHD descriptions, H.264/H.265 NAL syntax), not from
//! FFmpeg.

/// Codec of a track, named as FFmpeg names it (`Codec::name`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codec {
    Mpeg1Video,
    Mpeg2Video,
    Mpeg4,
    H264,
    Hevc,
    Vc1,
    Aac,
    AacLatm,
    Ac3,
    Eac3,
    Mp1,
    Mp2,
    Mp3,
    Dts,
    Opus,
    TrueHd,
    PcmBluray,
    Pgs,
    PgsText,
    DvbSub,
    DvbTeletext,
    Data,
}

/// AVMediaType order, as the shared ABI's `BALE_DEMUX_KIND_*`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Video,
    Audio,
    Data,
    Subtitle,
}

impl Codec {
    /// FFmpeg's codec name (`AVCodecDescriptor.name`).
    pub fn name(self) -> &'static str {
        match self {
            Codec::Mpeg1Video => "mpeg1video",
            Codec::Mpeg2Video => "mpeg2video",
            Codec::Mpeg4 => "mpeg4",
            Codec::H264 => "h264",
            Codec::Hevc => "hevc",
            Codec::Vc1 => "vc1",
            Codec::Aac => "aac",
            Codec::AacLatm => "aac_latm",
            Codec::Ac3 => "ac3",
            Codec::Eac3 => "eac3",
            Codec::Mp1 => "mp1",
            Codec::Mp2 => "mp2",
            Codec::Mp3 => "mp3",
            Codec::Dts => "dts",
            Codec::Opus => "opus",
            Codec::TrueHd => "truehd",
            Codec::PcmBluray => "pcm_bluray",
            Codec::Pgs => "hdmv_pgs_subtitle",
            Codec::PgsText => "hdmv_text_subtitle",
            Codec::DvbSub => "dvb_subtitle",
            Codec::DvbTeletext => "dvb_teletext",
            Codec::Data => "bin_data",
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Codec::Mpeg1Video
            | Codec::Mpeg2Video
            | Codec::Mpeg4
            | Codec::H264
            | Codec::Hevc
            | Codec::Vc1 => Kind::Video,
            Codec::Pgs | Codec::PgsText | Codec::DvbSub | Codec::DvbTeletext => Kind::Subtitle,
            Codec::Data => Kind::Data,
            _ => Kind::Audio,
        }
    }

    pub fn is_video(self) -> bool {
        self.kind() == Kind::Video
    }

    pub fn is_av(self) -> bool {
        matches!(self.kind(), Kind::Video | Kind::Audio)
    }

    /// Audio codecs whose PES payload is a sequence of self-delimiting frames (split into packets).
    pub fn framed_audio(self) -> bool {
        matches!(
            self,
            Codec::Aac
                | Codec::AacLatm
                | Codec::Ac3
                | Codec::Eac3
                | Codec::Mp1
                | Codec::Mp2
                | Codec::Mp3
                | Codec::Dts
                | Codec::Opus
                | Codec::TrueHd
        )
    }

    /// Video codecs split into access units across PES boundaries (`au`).
    pub fn au_split(self) -> bool {
        matches!(self, Codec::H264 | Codec::Hevc)
    }
}

/// One audio frame found at the start of a buffer.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub len: usize,
    /// Bytes at its start that aren't the packet's (Opus control header).
    pub head: usize,
    pub samples: u32,
    pub rate: u32,
    pub channels: u32,
    pub key: bool,
    /// For MPEG audio: 1, 2 or 3.
    pub layer: u8,
}

pub enum Probe {
    Frame(Frame),
    NeedMore,
    NoSync,
}

const AC3_RATES: [u32; 3] = [48000, 44100, 32000];
// AC-3 frame sizes in 16-bit words for 48 kHz per frmsizecod/2 (A/52 Table 5.18); 44.1 and 32 kHz
// from the bit rate below.
const AC3_WORDS_48: [u16; 19] = [
    64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 640, 768, 896, 1024, 1152, 1280,
];
const AC3_BITRATES: [u32; 19] = [
    32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640,
];
const AC3_CHANNELS: [u32; 8] = [2, 1, 2, 3, 3, 4, 4, 5];

fn ac3(b: &[u8]) -> Probe {
    if b.len() < 8 {
        return Probe::NeedMore;
    }
    if b[0] != 0x0B || b[1] != 0x77 {
        return Probe::NoSync;
    }
    let bsid = b[5] >> 3;
    if bsid > 16 {
        return Probe::NoSync;
    }
    if bsid > 10 {
        // E-AC-3 (A/52 Annex E): strmtyp(2) substreamid(3) frmsiz(11) fscod(2)
        // numblkscod/fscod2(2) acmod(3) lfeon(1)
        let frmsiz = (((b[2] & 0x07) as usize) << 8) | b[3] as usize;
        let len = (frmsiz + 1) * 2;
        let fscod = b[4] >> 6;
        let (rate, blocks) = if fscod == 3 {
            ([24000, 22050, 16000, 0][((b[4] >> 4) & 3) as usize], 6)
        } else {
            (
                AC3_RATES[fscod as usize],
                [1, 2, 3, 6][((b[4] >> 4) & 3) as usize],
            )
        };
        let acmod = (b[4] >> 1) & 7;
        let lfe = b[4] & 1;
        return Probe::Frame(Frame {
            len,
            head: 0,
            samples: blocks * 256,
            rate,
            channels: AC3_CHANNELS[acmod as usize] + lfe as u32,
            key: true,
            layer: 0,
        });
    }
    let fscod = b[4] >> 6;
    let frmsizecod = (b[4] & 0x3F) as usize;
    if fscod == 3 || frmsizecod >= 38 {
        return Probe::NoSync;
    }
    let words = match fscod {
        0 => AC3_WORDS_48[frmsizecod / 2] as usize,
        1 => (AC3_BITRATES[frmsizecod / 2] as usize * 1000 * 1536 / 44100 / 16) + (frmsizecod & 1),
        // 48 ms a frame: 3 words for every kbit/s.
        _ => AC3_BITRATES[frmsizecod / 2] as usize * 3,
    };
    // acmod and lfeon follow bsid/bsmod with optional fields in between.
    let acmod = b[6] >> 5;
    let mut bit = 3u32; // bits consumed in b[6] after acmod
    if acmod & 1 != 0 && acmod != 1 {
        bit += 2;
    }
    if acmod & 4 != 0 {
        bit += 2;
    }
    if acmod == 2 {
        bit += 2;
    }
    let byte = 6 + (bit / 8) as usize;
    let lfe = (b[byte] >> (7 - (bit % 8))) & 1;
    Probe::Frame(Frame {
        len: words * 2,
        head: 0,
        samples: 1536,
        rate: AC3_RATES[fscod as usize],
        channels: AC3_CHANNELS[acmod as usize] + lfe as u32,
        key: true,
        layer: 0,
    })
}

const AAC_RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

fn adts(b: &[u8]) -> Probe {
    if b.len() < 7 {
        return Probe::NeedMore;
    }
    if b[0] != 0xFF || b[1] & 0xF6 != 0xF0 {
        return Probe::NoSync;
    }
    let sri = ((b[2] >> 2) & 0xF) as usize;
    let chan = (((b[2] & 1) << 2) | (b[3] >> 6)) as u32;
    let len = (((b[3] & 3) as usize) << 11) | ((b[4] as usize) << 3) | (b[5] as usize >> 5);
    let blocks = (b[6] & 3) as u32 + 1;
    if sri >= 13 || len < 7 {
        return Probe::NoSync;
    }
    Probe::Frame(Frame {
        len,
        head: 0,
        samples: 1024 * blocks,
        rate: AAC_RATES[sri],
        channels: if chan == 7 { 8 } else { chan },
        key: true,
        layer: 0,
    })
}

fn latm(b: &[u8]) -> Probe {
    if b.len() < 3 {
        return Probe::NeedMore;
    }
    if b[0] != 0x56 || b[1] & 0xE0 != 0xE0 {
        return Probe::NoSync;
    }
    let len = (((b[1] & 0x1F) as usize) << 8) | b[2] as usize;
    // Rate and channels sit in StreamMuxConfig; they come from the first config seen
    // (`latm_config`).
    Probe::Frame(Frame {
        len: len + 3,
        head: 0,
        samples: 1024,
        rate: 0,
        channels: 0,
        key: true,
        layer: 0,
    })
}

/// AudioSpecificConfig inside the first LATM frame with useSameStreamMux = 0:
/// (asc bytes, rate, channels).
pub fn latm_config(frame: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let body = frame.get(3..)?;
    let mut r = Bits::new(body);
    if r.bit()? != 0 {
        return None; // useSameStreamMux
    }
    if r.bit()? != 0 {
        return None; // audioMuxVersion
    }
    r.bits(1)?; // allStreamsSameTimeFraming
    r.bits(6)?; // numSubFrames
    r.bits(4)?; // numProgram
    r.bits(3)?; // numLayer
    // AudioSpecificConfig: objectType(5) samplingFrequencyIndex(4) channelConfiguration(4)
    // + GASpecificConfig (3 bits)
    let start = r.pos;
    let ot = r.bits(5)?;
    let sri = r.bits(4)? as usize;
    let ch = r.bits(4)?;
    if ot != 2 || sri >= 13 {
        return None;
    }
    r.bits(3)?; // frameLengthFlag, dependsOnCoreCoder, extensionFlag
    let end = r.pos;
    let mut asc = Vec::new();
    let mut br = Bits::new(body);
    br.pos = start;
    let mut n = end - start;
    while n > 0 {
        let take = n.min(8);
        let v = br.bits(take as u32)? << (8 - take);
        asc.push(v as u8);
        n -= take;
    }
    Some((asc, AAC_RATES[sri], ch))
}

const MPA_BITRATES: [[u16; 15]; 5] = [
    [
        0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
    ], // V1 L1
    [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
    ], // V1 L2
    [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ], // V1 L3
    [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256,
    ], // V2 L1
    [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160], // V2 L2/L3
];

fn mpa(b: &[u8]) -> Probe {
    if b.len() < 4 {
        return Probe::NeedMore;
    }
    if b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
        return Probe::NoSync;
    }
    let ver = (b[1] >> 3) & 3; // 3 = MPEG-1, 2 = MPEG-2, 0 = MPEG-2.5
    let layer = 4 - ((b[1] >> 1) & 3);
    let bri = (b[2] >> 4) as usize;
    let sri = ((b[2] >> 2) & 3) as usize;
    if ver == 1 || layer == 4 || bri == 0 || bri == 15 || sri == 3 {
        return Probe::NoSync;
    }
    let base = [44100, 48000, 32000][sri];
    let rate = match ver {
        3 => base,
        2 => base / 2,
        _ => base / 4,
    };
    let pad = ((b[2] >> 1) & 1) as usize;
    let mono = b[3] >> 6 == 3;
    let row = if ver == 3 {
        (layer - 1) as usize
    } else if layer == 1 {
        3
    } else {
        4
    };
    let br = MPA_BITRATES[row][bri] as usize * 1000;
    let (len, samples) = match layer {
        1 => ((12 * br / rate as usize + pad) * 4, 384),
        2 => (144 * br / rate as usize + pad, 1152),
        _ if ver == 3 => (144 * br / rate as usize + pad, 1152),
        _ => (72 * br / rate as usize + pad, 576),
    };
    Probe::Frame(Frame {
        len,
        head: 0,
        samples,
        rate,
        channels: if mono { 1 } else { 2 },
        key: true,
        layer,
    })
}

const DTS_RATES: [u32; 16] = [
    0, 8000, 16000, 32000, 0, 0, 11025, 22050, 44100, 0, 0, 12000, 24000, 48000, 0, 0,
];
const DTS_CHANNELS: [u32; 16] = [1, 2, 2, 2, 2, 3, 3, 4, 4, 5, 6, 6, 6, 7, 8, 8];

fn dts(b: &[u8]) -> Probe {
    if b.len() < 12 {
        return Probe::NeedMore;
    }
    if b[0..4] != [0x7F, 0xFE, 0x80, 0x01] {
        return Probe::NoSync;
    }
    let mut r = Bits::new(&b[4..]);
    // frame type(1) deficit sample count(5) crc present(1)
    r.bits(7);
    let nblks = r.bits(7).unwrap_or(0) + 1;
    let fsize = r.bits(14).unwrap_or(0) as usize + 1;
    let amode = r.bits(6).unwrap_or(0) as usize;
    let sfreq = r.bits(4).unwrap_or(0) as usize;
    // rate(5) fixed/dynf/timef/auxf/hdcd(5) ext_audio_id(3) ext_audio(1) aspf(1)
    r.bits(15);
    let lfe = r.bits(2).unwrap_or(0);
    if fsize < 96 {
        return Probe::NoSync;
    }
    let mut len = fsize;
    // A DTS-HD extension substream (sync 0x64582025) right after the core belongs to the same frame.
    if b.len() >= fsize + 12 && b[fsize..fsize + 4] == [0x64, 0x58, 0x20, 0x25] {
        let e = &b[fsize..];
        let blownup = (e[5] >> 5) & 1;
        let ext = if blownup == 1 {
            (((e[6] as usize & 0x01) << 19)
                | ((e[7] as usize) << 11)
                | ((e[8] as usize) << 3)
                | (e[9] as usize >> 5))
                + 1
        } else {
            (((e[6] as usize & 0x1F) << 11) | ((e[7] as usize) << 3) | (e[8] as usize >> 5)) + 1
        };
        len += ext;
    }
    Probe::Frame(Frame {
        len,
        head: 0,
        samples: nblks * 32,
        rate: DTS_RATES[sfreq],
        channels: DTS_CHANNELS.get(amode).copied().unwrap_or(2) + u32::from(lfe != 0),
        key: true,
        layer: 0,
    })
}

fn truehd(b: &[u8]) -> Probe {
    if b.len() < 4 {
        return Probe::NeedMore;
    }
    let len = ((((b[0] & 0x0F) as usize) << 8) | b[1] as usize) * 2;
    if len < 4 {
        return Probe::NoSync;
    }
    let mut f = Frame {
        len,
        head: 0,
        samples: 40,
        rate: 48000,
        channels: 0,
        key: false,
        layer: 0,
    };
    if b.len() >= 32 && b[4..8] == [0xF8, 0x72, 0x6F, 0xBA] {
        f.key = true;
        let r = b[8] >> 4;
        f.rate = if r & 8 != 0 {
            44100 << (r & 7)
        } else {
            48000 << (r & 7)
        };
        f.samples = 40 << (r & 7);
        // format_info (bytes 8-11): rate(4) 6ch_type(1) 8ch_type(1) reserved(2) 2ch_mod(2)
        // 6ch_mod(2) 6ch_assignment(5) 8ch_mod(2) 8ch_assignment(13). Channels: the 8-channel
        // presentation if it assigns any, else the 6-channel one.
        let fi = u32::from_be_bytes([b[8], b[9], b[10], b[11]]);
        let ch6 = (fi >> 15) & 0x1F;
        let ch8 = fi & 0x1FFF;
        let count6 = [2u32, 1, 1, 2, 2];
        let count8 = [2u32, 1, 1, 2, 2, 2, 2, 1, 1, 2, 2, 1, 1];
        let c6: u32 = (0..5)
            .filter(|i| ch6 & (1 << i) != 0)
            .map(|i| count6[i])
            .sum();
        let c8: u32 = (0..13)
            .filter(|i| ch8 & (1 << i) != 0)
            .map(|i| count8[i])
            .sum();
        f.channels = if c8 > 0 { c8 } else { c6 };
    } else if b.len() < 8 {
        return Probe::NeedMore;
    }
    Probe::Frame(f)
}

/// Probe for an audio frame of `codec` at the start of `b`.
pub fn audio_frame(codec: Codec, b: &[u8]) -> Probe {
    match codec {
        Codec::Aac => adts(b),
        Codec::AacLatm => latm(b),
        Codec::Ac3 | Codec::Eac3 => ac3(b),
        Codec::Mp1 | Codec::Mp2 | Codec::Mp3 => mpa(b),
        Codec::Dts => dts(b),
        Codec::Opus => opus(b),
        Codec::TrueHd => truehd(b),
        _ => Probe::NoSync,
    }
}

/// One Opus access unit behind its control header (the Opus-in-TS specification at opus-codec.org): an 11-bit
/// prefix of 0x3FF, flags for start trim, end trim and an extension, 2 reserved bits; the size, a sum of bytes up to
/// and including the first below 255; then what the flags announce.
fn opus(b: &[u8]) -> Probe {
    let (Some(&b0), Some(&flags)) = (b.first(), b.get(1)) else {
        return Probe::NeedMore;
    };
    if b0 != 0x7F || flags & 0xE0 != 0xE0 {
        return Probe::NoSync;
    }
    let mut at = 2;
    let mut size = 0;
    loop {
        let Some(&x) = b.get(at) else {
            return Probe::NeedMore;
        };
        at += 1;
        size += x as usize;
        if x != 255 {
            break;
        }
    }
    at += if flags & 0x10 != 0 { 2 } else { 0 };
    at += if flags & 0x08 != 0 { 2 } else { 0 };
    if flags & 0x04 != 0 {
        let Some(&x) = b.get(at) else {
            return Probe::NeedMore;
        };
        at += 1 + x as usize;
    }
    if size == 0 {
        return Probe::NoSync;
    }
    if b.len() < at + size {
        return Probe::NeedMore;
    }
    match opus_samples(&b[at..at + size]) {
        Some(samples) => Probe::Frame(Frame {
            len: at + size,
            head: at,
            samples,
            rate: 48000,
            channels: 0,
            key: true,
            layer: 0,
        }),
        None => Probe::NoSync,
    }
}

/// Samples at 48 kHz in an Opus packet (RFC 6716 3.1: the configuration, then the frame count).
fn opus_samples(packet: &[u8]) -> Option<u32> {
    let toc = *packet.first()?;
    let frame = match toc >> 3 {
        c @ 0..=11 => [480, 960, 1920, 2880][c as usize % 4],
        c @ 12..=15 => [480, 960][c as usize % 2],
        c => [120, 240, 480, 960][c as usize % 4],
    };
    Some(match toc & 3 {
        0 => frame,
        1 | 2 => 2 * frame,
        _ => frame * (*packet.get(1)? & 0x3F) as u32,
    })
}

/// (OpusHead, channels) for the channel_config_code of the Opus descriptor in the PMT; None for the codes that need
/// more than the code (0x80 on). 0 is dual mono; from 3 channels on, RFC 7845's mapping family 1 (5.1.1.2).
pub fn opus_head(code: u8) -> Option<(Vec<u8>, u32)> {
    // (streams, coupled streams, channel mapping) for 3 to 8 channels.
    const VORBIS: [(u8, u8, &[u8]); 6] = [
        (2, 1, &[0, 2, 1]),
        (2, 2, &[0, 1, 2, 3]),
        (3, 2, &[0, 4, 1, 2, 3]),
        (4, 2, &[0, 4, 1, 2, 3, 5]),
        (4, 3, &[0, 4, 1, 2, 3, 5, 6]),
        (5, 3, &[0, 6, 1, 2, 3, 4, 5, 7]),
    ];
    let channels = if code == 0 { 2 } else { code };
    let mapping: Vec<u8> = match code {
        // Family 255: two streams, none coupled.
        0 => vec![255, 2, 0, 0, 1],
        1 | 2 => vec![0],
        3..=8 => {
            let (n, m, map) = VORBIS[code as usize - 3];
            [&[1, n, m], map].concat()
        }
        _ => return None,
    };
    let mut x = b"OpusHead\x01".to_vec();
    x.push(channels);
    // Pre-skip 0, 48 kHz, gain 0.
    x.extend([0, 0, 0x80, 0xBB, 0, 0, 0, 0]);
    x.extend(mapping);
    Some((x, channels as u32))
}

/// Blu-ray LPCM PES header (4 bytes): (rate, channels, bits per sample).
pub fn pcm_bluray_header(b: &[u8]) -> Option<(u32, u32, u32)> {
    if b.len() < 4 {
        return None;
    }
    let assign = b[2] >> 4;
    let rate = match b[2] & 0x0F {
        1 => 48000,
        4 => 96000,
        5 => 192000,
        _ => return None,
    };
    let bits = match b[3] >> 6 {
        1 => 16,
        2 => 20,
        3 => 24,
        _ => return None,
    };
    let ch = [0, 1, 0, 2, 3, 3, 4, 4, 5, 6, 7, 8, 0, 0, 0, 0][assign as usize];
    if ch == 0 {
        return None; // reserved assignment (research fuzz run 2: a division by zero channels)
    }
    Some((rate, ch, bits))
}

// ---------------------------------------------------------------- video

/// Positions of the 3-byte start codes `00 00 01` in `b` (the index of the first zero), in order.
pub fn start_codes(b: &[u8]) -> impl Iterator<Item = usize> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        while i + 3 <= b.len() {
            // Skip fast over bytes that cannot end a start code.
            if b[i + 2] > 1 {
                i += 3;
                continue;
            }
            if b[i] == 0 && b[i + 1] == 0 && b[i + 2] == 1 {
                let at = i;
                i += 3;
                return Some(at);
            }
            i += 1;
        }
        None
    })
}

/// Keyframe as FFmpeg flags it (measured): H.264 IDR slice or recovery point ([`h264_key`]), HEVC IRAP, MPEG-1/2 I
/// picture.
/// FFmpeg's H.264 parser key frames (9.1, measured): up to the first slice of the access unit, an IDR slice,
/// or a slice after an SEI with a recovery point (payload type 6). (FFmpeg also flags I pictures of streams
/// with at most one reference frame, from the SPS/PPS; not done here.)
fn h264_key(b: &[u8]) -> bool {
    let mut recovery = false;
    let starts: Vec<usize> = start_codes(b).take(64).collect();
    for (k, &s) in starts.iter().enumerate() {
        match b.get(s + 3).map(|x| x & 0x1F) {
            Some(5) => return true,
            Some(1 | 2) => return recovery,
            Some(6) if !recovery => {
                let end = starts.get(k + 1).copied().unwrap_or(b.len());
                recovery = sei_has(&b[(s + 4).min(end)..end], 6);
            }
            _ => {}
        }
    }
    false
}

/// Whether an H.264 SEI NAL payload (after the NAL header, emulation prevention still in) carries a message of
/// `kind`. Reads the message headers only, bounded by the payload.
fn sei_has(raw: &[u8], kind: u32) -> bool {
    // Remove emulation prevention bytes (00 00 03) from the part read.
    let mut rbsp = Vec::with_capacity(raw.len().min(4096));
    let mut zeros = 0;
    for &x in raw.iter().take(4096) {
        if zeros >= 2 && x == 3 {
            zeros = 0;
            continue;
        }
        zeros = if x == 0 { zeros + 1 } else { 0 };
        rbsp.push(x);
    }
    let mut i = 0;
    // A message needs at least its type and size bytes before the rbsp trailing bits (0x80).
    while i + 1 < rbsp.len() && rbsp[i] != 0x80 {
        let read = |i: &mut usize| -> Option<u32> {
            let mut v = 0u32;
            loop {
                let x = *rbsp.get(*i)?;
                *i += 1;
                v = v.saturating_add(x as u32);
                if x != 0xFF {
                    return Some(v);
                }
            }
        };
        let (Some(t), Some(n)) = (read(&mut i), read(&mut i)) else {
            return false;
        };
        if t == kind {
            return true;
        }
        i = i.saturating_add(n as usize);
    }
    false
}

/// Whether a TrueHD/MLP access unit carries a major sync (0xF8726FBA TrueHD, 0xF8726FBB MLP after the 4-byte
/// access unit header).
pub fn mlp_major_sync(au: &[u8]) -> bool {
    au.get(4..8)
        .is_some_and(|s| s[..3] == [0xF8, 0x72, 0x6F] && s[3] & 0xFE == 0xBA)
}

pub fn video_key(codec: Codec, b: &[u8]) -> bool {
    match codec {
        Codec::H264 => h264_key(b),
        // IRAP pictures (types 16-23), FFmpeg's HEVC parser key frames.
        Codec::Hevc => start_codes(b).any(|s| {
            b.get(s + 3)
                .map(|x| (x >> 1) & 0x3F)
                .is_some_and(|t| (16..=23).contains(&t))
        }),
        Codec::Mpeg1Video | Codec::Mpeg2Video => {
            for s in start_codes(b) {
                if b.get(s + 3) == Some(&0) {
                    return b.get(s + 5).is_some_and(|x| (x >> 3) & 7 == 1);
                }
            }
            false
        }
        _ => true,
    }
}

/// In-band parameter sets of an access unit, in bitstream order, as FFmpeg reports TS H.264/HEVC
/// extradata (measured): each NAL behind a 4-byte start code, its body running up to the next
/// 3-byte start code (so a zero_byte of the next start code stays at its end).
pub fn parameter_sets(codec: Codec, b: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut it = start_codes(b).peekable();
    while let Some(s) = it.next() {
        let h = s + 3;
        let end = it.peek().copied().unwrap_or(b.len());
        let Some(&x) = b.get(h) else { continue };
        let is_ps = match codec {
            Codec::H264 => matches!(x & 0x1F, 7 | 8),
            Codec::Hevc => (32..=34).contains(&((x >> 1) & 0x3F)),
            _ => return None,
        };
        if is_ps {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&b[h..end]);
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

/// MPEG-1/2 sequence header (+ extensions): (width, height, frame rate num, den, extradata).
pub fn mpeg12_sequence(b: &[u8]) -> Option<(u32, u32, u32, u32, Vec<u8>)> {
    let i = start_codes(b).find(|&s| b.get(s + 3) == Some(&0xB3) && s + 12 <= b.len())?;
    let w = ((b[i + 4] as u32) << 4) | (b[i + 5] as u32 >> 4);
    let h = (((b[i + 5] & 0x0F) as u32) << 8) | b[i + 6] as u32;
    let frc = (b[i + 7] & 0x0F) as usize;
    let (num, den) = [
        (0, 1),
        (24000, 1001),
        (24, 1),
        (25, 1),
        (30000, 1001),
        (30, 1),
        (50, 1),
        (60000, 1001),
        (60, 1),
    ]
    .get(frc)
    .copied()
    .unwrap_or((0, 1));
    // Extradata: the sequence header up to the next start code that is neither a sequence
    // extension (measured: sequence and sequence display extensions belong to it) nor another
    // sequence header.
    let tail = &b[i + 12..];
    let end = start_codes(tail)
        .find(|&s| s + 4 <= tail.len() && !matches!(tail[s + 3], 0xB5 | 0xB3))
        .map_or(b.len(), |s| i + 12 + s);
    Some((w, h, num, den, b[i..end].to_vec()))
}

// ---------------------------------------------------------------- bits

pub struct Bits<'a> {
    b: &'a [u8],
    pub pos: usize,
}

impl<'a> Bits<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Self { b, pos: 0 }
    }

    pub fn bit(&mut self) -> Option<u32> {
        let byte = *self.b.get(self.pos / 8)?;
        let v = (byte >> (7 - self.pos % 8)) & 1;
        self.pos += 1;
        Some(v as u32)
    }

    pub fn bits(&mut self, n: u32) -> Option<u32> {
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | self.bit()?;
        }
        Some(v)
    }
}
