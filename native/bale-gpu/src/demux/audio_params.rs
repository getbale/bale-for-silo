//! Audio stream parameters for `bale_demux_audio_params`: what FFmpeg 9.1 (74e43935) leaves in an audio stream's
//! codecpar after avformat_find_stream_info, taken from the container, the extradata and the headers of the
//! track's first frames. Nothing is decoded. A value these do not settle stays `None`: a wrong one would
//! start the wrong decoder or lose Atmos.
//!
//! The headers are read from their specifications (ISO 14496-3 AAC, ATSC A/52 AC-3/E-AC-3, ETSI TS 102 114 DTS,
//! Dolby's TrueHD bitstream description, ISO 11172-3/13818-3 MPEG audio, RFC 9639 FLAC, RFC 7845 Opus, the Vorbis I
//! spec, Apple's ALAC cookie). Which of their values FFmpeg reports was learned from its source and from 9.1's
//! output; no FFmpeg code was copied or translated.

use super::mkv::codec as ids;

/// `BALE_AP_*`: the bits of BaleDemuxAudioParams.valid.
pub const AP_CODEC: u32 = 1 << 0;
pub const AP_PROFILE: u32 = 1 << 1;
pub const AP_SAMPLE_RATE: u32 = 1 << 2;
pub const AP_CHANNELS: u32 = 1 << 3;
pub const AP_CHANNEL_MASK: u32 = 1 << 4;
pub const AP_BITS_PER_RAW_SAMPLE: u32 = 1 << 5;
pub const AP_BITS_PER_CODED_SAMPLE: u32 = 1 << 6;
pub const AP_BIT_RATE: u32 = 1 << 7;
pub const AP_FRAME_SIZE: u32 = 1 << 8;

/// FFmpeg's AV_PROFILE_* numbers.
pub const PROFILE_AAC_HE: i32 = 4;
pub const PROFILE_EAC3_ATMOS: i32 = 30;
pub const PROFILE_TRUEHD_ATMOS: i32 = 30;
pub const PROFILE_DTS: i32 = 20;
pub const PROFILE_DTS_ES: i32 = 30;
pub const PROFILE_DTS_96_24: i32 = 40;
pub const PROFILE_DTS_HD_HRA: i32 = 50;
pub const PROFILE_DTS_HD_MA: i32 = 60;
pub const PROFILE_DTS_HD_MA_X: i32 = 61;
pub const PROFILE_DTS_HD_MA_X_IMAX: i32 = 62;
pub const PROFILE_DTS_EXPRESS: i32 = 70;

// AV_CH_* bits.
const FL: u64 = 1 << 0;
const FR: u64 = 1 << 1;
const FC: u64 = 1 << 2;
const LFE: u64 = 1 << 3;
const BL: u64 = 1 << 4;
const BR: u64 = 1 << 5;
const FLC: u64 = 1 << 6;
const FRC: u64 = 1 << 7;
const BC: u64 = 1 << 8;
const SL: u64 = 1 << 9;
const SR: u64 = 1 << 10;
const TC: u64 = 1 << 11;
const TFL: u64 = 1 << 12;
const TFC: u64 = 1 << 13;
const TFR: u64 = 1 << 14;
const TBL: u64 = 1 << 15;
const TBC: u64 = 1 << 16;
const TBR: u64 = 1 << 17;
const WIDE: u64 = 1 << 31 | 1 << 32;
const DIRECT: u64 = 1 << 33 | 1 << 34;
const LFE2: u64 = 1 << 35;
const MONO: u64 = FC;
const STEREO: u64 = FL | FR;
const FRONT3: u64 = STEREO | FC;
const SIDES: u64 = SL | SR;
const BACKS: u64 = BL | BR;

/// Longest first frame the AAC tail check looks at (the format allows 768 bytes per channel).
const AAC_MAX_FRAME: usize = 64 << 10;

/// What the container says about an audio track.
#[derive(Clone, Copy, Debug, Default)]
pub struct Container<'a> {
    /// `BALE_DEMUX_CODEC_*`, 0 = other (MLP: by name).
    pub codec: u32,
    pub codec_name: &'a str,
    pub codec_tag: u32,
    pub extradata: &'a [u8],
    /// Matroska OutputSamplingFrequency (else SamplingFrequency); 0 = not stated.
    pub sample_rate: u32,
    pub channels: u32,
    pub channel_mask: u64,
    pub bits_per_coded_sample: u32,
}

/// Settled values; None = unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioParams {
    pub codec: Option<u32>,
    pub profile: Option<i32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    /// AV_CH_* bits, 0 = ordered by count only.
    pub channel_mask: Option<u64>,
    pub bits_per_raw_sample: Option<u32>,
    pub bits_per_coded_sample: Option<u32>,
    pub bit_rate: Option<u64>,
    pub frame_size: Option<u32>,
}

impl AudioParams {
    /// Channel count and layout.
    fn layout(&mut self, mask: u64) {
        self.channels = Some(mask.count_ones());
        self.channel_mask = Some(mask);
    }
}

/// `frames`: the track's packets read ahead so far, in order; the first is the one FFmpeg decodes. Empty = no packet
/// in the window: the container's and the extradata's values stand, as in FFmpeg.
pub fn resolve(c: &Container, frames: &[&[u8]]) -> AudioParams {
    let mut p = AudioParams {
        bits_per_coded_sample: Some(c.bits_per_coded_sample).filter(|&b| b != 0),
        ..Default::default()
    };
    let mlp = c.codec == 0 && c.codec_name == "mlp";
    if c.codec == 0 && !mlp {
        return p;
    }
    if !mlp {
        p.codec = Some(c.codec);
    }
    let first = frames.first().copied();
    // Codecs whose headers replace the container's values: without a frame the container's stand.
    match c.codec {
        ids::AAC => {
            let settled = match first {
                Some(f) => aac(c, f, &mut p),
                None => {
                    container_values(c, &mut p);
                    if let Some(a) = Asc::parse(c.extradata) {
                        // Parametric stereo stated (or left open under stated SBR) opens as stereo.
                        let ps = a.sbr == Sbr::Yes && a.ps != Some(false);
                        aac_layout(&a, if ps { 2 } else { a.channels }, &mut p);
                    }
                    Some(())
                }
            };
            if settled.is_none() {
                return AudioParams {
                    codec: p.codec,
                    bits_per_coded_sample: p.bits_per_coded_sample,
                    ..Default::default()
                };
            }
        }
        ids::AC3 | ids::EAC3 => {
            let parsed = first.map(ac3);
            match parsed {
                None => container_values(c, &mut p),
                Some(None) => p.codec = None,
                Some(Some(a)) => {
                    if a.eac3 {
                        p.codec = Some(ids::EAC3);
                    }
                    p.sample_rate = Some(a.sample_rate);
                    p.layout(a.mask);
                    // FFmpeg averages AC-3's rate over the frames it reads; E-AC-3's is the first frame's.
                    if a.eac3
                        || c.codec == ids::EAC3
                        || frames
                            .iter()
                            .all(|f| ac3(f).is_none_or(|x| x.bit_rate == a.bit_rate))
                    {
                        p.bit_rate = Some(a.bit_rate);
                    }
                    p.profile = a.atmos.then_some(PROFILE_EAC3_ATMOS);
                }
            }
        }
        ids::DTS => match first {
            None => container_values(c, &mut p),
            Some(f) => {
                if let Some(d) = dts(f) {
                    p.profile = d.profile;
                    p.sample_rate = Some(d.sample_rate);
                    p.layout(d.mask);
                    p.bits_per_raw_sample = Some(d.bits_per_raw_sample);
                    p.bit_rate = Some(d.bit_rate).filter(|&b| b != 0);
                }
            }
        },
        ids::TRUEHD | 0 => match first {
            None => container_values(c, &mut p),
            // FFmpeg's parser drops everything before the first valid major sync.
            Some(_) => {
                if let Some(s) = frames.iter().find_map(|f| mlp_major_sync(f, !mlp)) {
                    p.profile = s.atmos.then_some(PROFILE_TRUEHD_ATMOS);
                    p.sample_rate = Some(s.sample_rate);
                    if s.mask != 0 {
                        p.layout(s.mask);
                    }
                    p.bits_per_raw_sample = Some(s.bits);
                    p.bit_rate = s.bit_rate;
                    p.frame_size = Some(s.frame_size);
                }
            }
        },
        ids::MP1 | ids::MP2 | ids::MP3 => mpeg_audio(c, frames, &mut p),
        ids::FLAC => flac(c, first, &mut p),
        ids::ALAC => alac(c, &mut p),
        ids::OPUS => opus(c, &mut p),
        ids::VORBIS => vorbis(c, &mut p),
        ids::PCM_S16LE..=ids::PCM_U8 => pcm(c, &mut p),
        _ => {}
    }
    p
}

fn container_values(c: &Container, p: &mut AudioParams) {
    p.sample_rate = Some(c.sample_rate).filter(|&r| r != 0);
    if c.channels != 0 {
        p.channels = Some(c.channels);
        p.channel_mask = Some(c.channel_mask);
    }
}

/// MSB-first bit reader. Reads past the end give zeros and set `over`.
#[derive(Clone)]
struct Bits<'a> {
    b: &'a [u8],
    pos: usize,
    over: bool,
}

impl<'a> Bits<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self {
            b,
            pos: 0,
            over: false,
        }
    }
    fn left(&self) -> usize {
        (self.b.len() * 8).saturating_sub(self.pos)
    }
    /// Up to 32 bits.
    fn get(&mut self, n: u32) -> u32 {
        if n as usize > self.left() {
            self.over = true;
            self.pos = self.b.len() * 8;
            return 0;
        }
        let v = self.peek(n);
        self.pos += n as usize;
        v
    }
    /// Up to 32 bits without moving; bits past the end read as zero.
    fn peek(&self, n: u32) -> u32 {
        let mut v = 0u64;
        let byte = self.pos / 8;
        for i in 0..8 {
            v = v << 8 | self.b.get(byte + i).copied().unwrap_or(0) as u64;
        }
        if n == 0 {
            return 0;
        }
        (v << (self.pos % 8) >> (64 - n)) as u32
    }
    fn flag(&mut self) -> bool {
        self.get(1) != 0
    }
    fn skip(&mut self, n: usize) {
        if n > self.left() {
            self.over = true;
            self.pos = self.b.len() * 8;
        } else {
            self.pos += n;
        }
    }
    /// Moves to an absolute bit position at or after the current one.
    fn seek(&mut self, to: usize) -> Option<()> {
        if self.over || to < self.pos || to > self.b.len() * 8 {
            return None;
        }
        self.pos = to;
        Some(())
    }
    fn ok(&self) -> Option<()> {
        (!self.over).then_some(())
    }
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

// ---- AAC ----------------------------------------------------------------------------------------------------

const AAC_RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sbr {
    /// Stated: none.
    No,
    /// Stated: present.
    Yes,
    /// Not stated: present when the first frame carries it.
    Unstated,
}

#[derive(Clone, Copy, Debug)]
struct Asc {
    object_type: u32,
    rate: u32,
    /// channelConfiguration, 0 = the PCE's channels.
    config: u32,
    channels: u32,
    sbr: Sbr,
    /// The stated SBR output rate, 0 = none stated.
    ext_rate: u32,
    /// Parametric stereo: Some(true/false) = stated or impossible, None = mono that may have it.
    ps: Option<bool>,
    short: bool,
    /// The PCE has an LFE.
    pce_lfe: bool,
}

fn aac_object_type(b: &mut Bits) -> u32 {
    match b.get(5) {
        31 => 32 + b.get(6),
        t => t,
    }
}

fn aac_rate(b: &mut Bits) -> Option<u32> {
    match b.get(4) {
        15 => Some(b.get(24)),
        i => AAC_RATES.get(i as usize).copied(),
    }
}

fn aac_config_channels(config: u32) -> Option<u32> {
    Some(match config {
        1..=6 => config,
        7 | 12 | 14 => 8,
        11 => 7,
        13 => 24,
        _ => return None,
    })
}

impl Asc {
    /// AudioSpecificConfig of the AAC-LC family (Main, LC, SSR, LTP; with SBR/PS on top). None for the rest (error
    /// resilient types, USAC, ...) or a config that does not parse.
    fn parse(asc: &[u8]) -> Option<Self> {
        let mut b = Bits::new(asc);
        let mut object_type = aac_object_type(&mut b);
        let rate = aac_rate(&mut b)?;
        let config = b.get(4);
        let (mut sbr, mut ext_rate, mut ps) = (Sbr::Unstated, 0, None);
        if object_type == 5 || object_type == 29 {
            sbr = Sbr::Yes;
            if object_type == 29 {
                ps = Some(true);
            }
            ext_rate = aac_rate(&mut b)?;
            object_type = aac_object_type(&mut b);
        }
        b.ok()?;
        if !(1..=4).contains(&object_type) || rate == 0 {
            return None;
        }
        let specific = b.clone();
        let short = b.flag();
        if b.flag() {
            b.skip(14);
        }
        b.skip(1);
        let mut pce_lfe = false;
        let channels = if config == 0 {
            let (n, lfe) = pce(&mut b)?;
            pce_lfe = lfe;
            n
        } else {
            aac_config_channels(config)?
        };
        b.ok()?;
        // The backward compatible sync extension may start at any bit (FFmpeg looks for it bit by bit).
        if sbr == Sbr::Unstated {
            let mut s = specific;
            while s.left() > 15 {
                if s.peek(11) != 0x2B7 {
                    s.skip(1);
                    continue;
                }
                s.skip(11);
                if aac_object_type(&mut s) == 5 {
                    if s.flag() {
                        ext_rate = aac_rate(&mut s)?;
                        // Stating the core's own rate states nothing new.
                        sbr = if ext_rate == rate {
                            Sbr::Unstated
                        } else {
                            Sbr::Yes
                        };
                    } else {
                        sbr = Sbr::No;
                    }
                }
                if s.left() > 11 && s.get(11) == 0x548 {
                    ps = Some(s.flag());
                }
                break;
            }
        }
        if sbr == Sbr::No || channels != 1 || (ps.is_none() && object_type != 2) {
            ps = Some(false);
        }
        Some(Self {
            object_type,
            rate,
            config,
            channels,
            sbr,
            ext_rate,
            ps,
            short,
            pce_lfe,
        })
    }

    /// The ADTS header in front of a frame, with the header's length and the frame's.
    fn adts(f: &[u8]) -> Option<(Self, usize, usize, u32)> {
        let mut b = Bits::new(f);
        b.skip(12 + 1 + 2);
        let no_crc = b.flag();
        let object_type = b.get(2) + 1;
        let rate = *AAC_RATES.get(b.get(4) as usize)?;
        b.skip(1);
        let config = b.get(3);
        b.skip(4);
        let len = b.get(13) as usize;
        b.skip(11);
        let blocks = b.get(2);
        b.ok()?;
        let head = if no_crc { 7 } else { 9 };
        if len < head || len > f.len() {
            return None;
        }
        let channels = if config == 0 {
            0
        } else {
            aac_config_channels(config)?
        };
        Some((
            Self {
                object_type,
                rate,
                config,
                channels,
                sbr: Sbr::Unstated,
                ext_rate: 0,
                ps: (channels != 1).then_some(false),
                short: false,
                pce_lfe: false,
            },
            head,
            len,
            blocks,
        ))
    }

    /// The last channel element is an LFE, which never has SBR data behind it.
    fn ends_with_lfe(&self) -> bool {
        match self.config {
            0 => self.pce_lfe,
            6 | 7 | 11..=14 => true,
            _ => false,
        }
    }
}

/// program_config_element behind its element_instance_tag: channels, has an LFE.
fn pce(b: &mut Bits) -> Option<(u32, bool)> {
    b.skip(4 + 2 + 4);
    let n: [u32; 3] = [b.get(4), b.get(4), b.get(4)];
    let lfe = b.get(2);
    let (assoc, cc) = (b.get(3), b.get(4));
    for bits in [4, 4, 3] {
        if b.flag() {
            b.skip(bits);
        }
    }
    let mut channels = lfe;
    for _ in 0..n.iter().sum::<u32>() {
        channels += 1 + b.get(1);
        b.skip(4);
    }
    b.skip((lfe * 4 + assoc * 4 + cc * 5) as usize);
    b.ok()?;
    (channels != 0).then_some((channels, lfe != 0))
}

/// Channels and, for the indexed configurations, FFmpeg's layout of them.
fn aac_layout(a: &Asc, channels: u32, p: &mut AudioParams) {
    p.channels = Some(channels).filter(|&n| n != 0);
    let mask = match a.config {
        1 if channels == 2 => STEREO,
        1 => MONO,
        2 => STEREO,
        3 => FRONT3,
        4 => FRONT3 | BC,
        5 => FRONT3 | BACKS,
        6 => FRONT3 | BACKS | LFE,
        // FFmpeg takes configuration 7 (7.1 wide) as the 7.1 that encoders mean by it.
        7 | 12 => FRONT3 | SIDES | BACKS | LFE,
        11 => FRONT3 | BACKS | BC | LFE,
        14 => FRONT3 | BACKS | LFE | TFL | TFR,
        // A PCE's layout (and 22.2) is FFmpeg's own ordering of its elements.
        _ => 0,
    };
    p.channel_mask = Some(mask).filter(|&m| m != 0 && p.channels == Some(m.count_ones()));
}

/// The first channel-carrying element of a raw_data_block (fill and data elements are skipped).
fn first_element(block: &[u8]) -> Option<u32> {
    let mut b = Bits::new(block);
    for _ in 0..64 {
        let id = b.get(3);
        b.ok()?;
        match id {
            4 => {
                b.skip(4);
                let align = b.flag();
                let mut n = b.get(8);
                if n == 255 {
                    n += b.get(8);
                }
                if align {
                    b.skip(b.pos.wrapping_neg() % 8);
                }
                b.skip(n as usize * 8);
            }
            6 => {
                let mut n = b.get(4);
                if n == 15 {
                    n += b.get(8).wrapping_sub(1);
                }
                b.skip(n as usize * 8);
            }
            id => return Some(id),
        }
    }
    None
}

/// Whether a raw_data_block can have SBR data after its last channel element, found from its end without
/// decoding: SBR sits in a fill element (extension type 13 or 14), and from that element on only fill and data
/// elements may follow up to the END element at the frame's end. None = the frame has no END element where it must
/// be. A frame with SBR data always gives Some(true); a frame without gives it by chance (about 1 in 90).
fn sbr_at_end(block: &[u8]) -> Option<bool> {
    let n = block.iter().rposition(|&x| x != 0)? + 1;
    let block = &block[..n];
    if n > AAC_MAX_FRAME {
        return Some(true);
    }
    let bits = n * 8;
    // END (111), then alignment: its last bit is in the last byte. The alignment bits should be zero but are
    // not relied on, so every place END fits is tried.
    let mut reaches_end = vec![false; bits + 1];
    let mut b = Bits::new(block);
    let mut any = false;
    for e in (bits - 7).max(3)..=bits {
        b.pos = e - 3;
        if b.peek(3) == 7 {
            reaches_end[e - 3] = true;
            any = true;
        }
    }
    if !any {
        return None;
    }
    let mut found = false;
    for at in (0..bits.saturating_sub(7)).rev() {
        b.pos = at;
        b.over = false;
        let next = match b.peek(3) {
            6 => {
                b.skip(3);
                let mut n = b.get(4);
                if n == 15 {
                    n = 14 + b.get(8);
                }
                let sbr = n > 0 && matches!(b.peek(4), 13 | 14);
                b.skip(n as usize * 8);
                let next = b.pos;
                if !b.over && sbr && reaches_end[next] {
                    found = true;
                }
                next
            }
            4 => {
                b.skip(7);
                let align = b.flag();
                let mut n = b.get(8);
                if n == 255 {
                    n += b.get(8);
                }
                if align {
                    b.skip(b.pos.wrapping_neg() % 8);
                }
                b.skip(n as usize * 8);
                b.pos
            }
            _ => continue,
        };
        if !b.over && reaches_end[next] {
            reaches_end[at] = true;
        }
    }
    Some(found)
}

/// FFmpeg takes AAC's values from the first decoded frame, where SBR that the config leaves open doubles the
/// rate. None = nothing is settled (the caller clears every value).
fn aac(c: &Container, frame: &[u8], p: &mut AudioParams) -> Option<()> {
    let (a, block, blocks) = if frame.len() >= 7 && frame[0] == 0xFF && frame[1] & 0xF0 == 0xF0 {
        let (a, head, len, blocks) = Asc::adts(frame)?;
        (a, &frame[head..len], blocks)
    } else {
        (Asc::parse(c.extradata)?, frame, 0)
    };
    let element = first_element(block)?;
    // 0 SCE, 1 CPE, 2 CCE, 3 LFE, 5 PCE, 7 END.
    let mut channels = a.channels;
    let mut ps = a.ps;
    let mut mask_known = true;
    match (a.config, element) {
        (_, 2 | 3) => {}
        // An in-band PCE replaces the channel configuration.
        (_, 5) => channels = 0,
        // FFmpeg plays a CPE in a mono config as stereo.
        (1, 1) => {
            channels = 2;
            ps = Some(false);
        }
        (2, 0) => mask_known = false,
        (_, 0 | 1) => {}
        _ => return None,
    }
    let sbr_seen = if blocks != 0 {
        None
    } else if a.ends_with_lfe() || (a.config == 0 && a.channels == 0) || element == 5 {
        // Nothing can be seen behind an LFE. The MPEG-4 HE-AAC levels allow the SBR core 24 kHz (48 kHz only in
        // level 5, 96 kHz output), so a faster core has none.
        (a.rate > 24000).then_some(false)
    } else {
        sbr_at_end(block)
    };
    let samples = if a.short { 960 } else { 1024 };
    let (rate, double) = match a.sbr {
        Sbr::Yes if a.ext_rate > a.rate => (Some(a.rate.saturating_mul(2)), true),
        Sbr::Yes | Sbr::No => (Some(a.rate), false),
        // Unstated SBR, but with the core's rate stated as the output rate: not doubled.
        Sbr::Unstated if a.ext_rate == a.rate => (Some(a.rate), false),
        Sbr::Unstated => ((sbr_seen == Some(false)).then_some(a.rate), false),
    };
    p.sample_rate = rate;
    p.frame_size = rate.map(|_| if double { samples * 2 } else { samples });
    // Mono with SBR that may carry parametric stereo comes out as stereo.
    let mono_ps = channels == 1 && ps != Some(false);
    let channels = match (mono_ps, a.sbr) {
        (true, Sbr::Yes) => 2,
        (true, Sbr::Unstated) if sbr_seen != Some(false) => 0,
        _ => channels,
    };
    if channels != 0 && element != 5 {
        aac_layout(&a, channels, p);
        if !mask_known {
            p.channel_mask = None;
        }
    }
    p.profile = match (a.sbr, sbr_seen) {
        (Sbr::No, _) | (_, Some(false)) => Some(a.object_type as i32 - 1),
        // With parametric stereo it is HE or HE v2 by the SBR payload.
        (Sbr::Yes, Some(true)) if !mono_ps => Some(PROFILE_AAC_HE),
        _ => None,
    };
    Some(())
}

// ---- AC-3, E-AC-3 -------------------------------------------------------------------------------------------

struct Ac3 {
    eac3: bool,
    sample_rate: u32,
    mask: u64,
    bit_rate: u64,
    atmos: bool,
}

struct Ac3Frame {
    eac3: bool,
    /// Frame type 1: adds channels to the frame before it.
    dependent: bool,
    size: usize,
    sample_rate: u32,
    blocks: u32,
    mask: u64,
    chan_map: u32,
    bit_rate: u64,
    atmos: bool,
    /// The half sample rates, which FFmpeg does not decode.
    reduced: bool,
}

const AC3_KBPS: [u64; 19] = [
    32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640,
];

/// 16 chanmap bits, first bit first.
const EAC3_LOCATIONS: [u64; 16] = [
    FL,
    FC,
    FR,
    SL,
    SR,
    FLC | FRC,
    BACKS,
    BC,
    TC,
    DIRECT,
    WIDE,
    TFL | TFR,
    TFC,
    TBL | TBR,
    LFE2,
    LFE,
];

fn ac3_mask(acmod: u32, lfe: bool) -> u64 {
    let m = match acmod {
        1 => MONO,
        0 | 2 => STEREO,
        3 => FRONT3,
        4 => STEREO | BC,
        5 => FRONT3 | BC,
        6 => STEREO | SIDES,
        _ => FRONT3 | SIDES,
    };
    if lfe { m | LFE } else { m }
}

impl Ac3Frame {
    fn parse(f: &[u8]) -> Option<Self> {
        let mut b = Bits::new(f);
        if b.get(16) != 0x0B77 {
            return None;
        }
        match *f.get(5)? >> 3 {
            0..=10 => Self::ac3(&mut b),
            11..=16 => Self::eac3(&mut b),
            _ => None,
        }
    }

    fn ac3(b: &mut Bits) -> Option<Self> {
        b.skip(16);
        let fscod = b.get(2);
        let code = b.get(6) as usize;
        let bsid = b.get(5);
        b.skip(3);
        let acmod = b.get(3);
        if acmod & 1 != 0 && acmod != 1 {
            b.skip(2);
        }
        if acmod & 4 != 0 {
            b.skip(2);
        }
        if acmod == 2 {
            b.skip(2);
        }
        let lfe = b.flag();
        b.ok()?;
        let rate = *[48000u32, 44100, 32000].get(fscod as usize)?;
        let kbps = *AC3_KBPS.get(code / 2)?;
        // 16-bit words in 1536 samples; 44.1 kHz rounds down and the odd code adds a word.
        let mut words = kbps * 1000 * 1536 / (rate as u64 * 16);
        if fscod == 1 {
            words += (code & 1) as u64;
        }
        let shift = bsid.saturating_sub(8);
        Some(Self {
            eac3: false,
            dependent: false,
            size: words as usize * 2,
            sample_rate: rate >> shift,
            blocks: 6,
            mask: ac3_mask(acmod, lfe),
            chan_map: 0,
            bit_rate: (kbps * 1000) >> shift,
            atmos: false,
            reduced: false,
        })
    }

    fn eac3(b: &mut Bits) -> Option<Self> {
        let kind = b.get(2);
        let substream = b.get(3);
        let size = (b.get(11) as usize + 1) * 2;
        let fscod = b.get(2);
        let code = b.get(2) as usize;
        let reduced = fscod == 3;
        let (rate, blocks) = if reduced {
            (*[24000u32, 22050, 16000].get(code)?, 6)
        } else {
            (
                [48000u32, 44100, 32000][fscod as usize],
                [1u32, 2, 3, 6][code],
            )
        };
        let acmod = b.get(3);
        let lfe = b.flag();
        if kind == 3 || substream != 0 {
            return None;
        }
        b.skip(5);
        let twice = if acmod == 0 { 2 } else { 1 };
        for _ in 0..twice {
            b.skip(5);
            if b.flag() {
                b.skip(8);
            }
        }
        let chan_map = if kind == 1 && b.flag() { b.get(16) } else { 0 };
        // mixmdate
        if b.flag() {
            if acmod > 2 {
                b.skip(2);
                if acmod & 1 != 0 {
                    b.skip(6);
                }
                if acmod & 4 != 0 {
                    b.skip(6);
                }
            }
            if lfe && b.flag() {
                b.skip(5);
            }
            if kind == 0 {
                for _ in 0..twice + 1 {
                    if b.flag() {
                        b.skip(6);
                    }
                }
                match b.get(2) {
                    1 => b.skip(5),
                    2 => b.skip(12),
                    3 => {
                        let n = b.get(5) as usize + 2;
                        b.skip(n * 8);
                    }
                    _ => {}
                }
                if acmod < 2 {
                    for _ in 0..twice {
                        if b.flag() {
                            b.skip(14);
                        }
                    }
                }
                if b.flag() {
                    for _ in 0..blocks {
                        if blocks == 1 || b.flag() {
                            b.skip(5);
                        }
                    }
                }
            }
        }
        // infomdate
        if b.flag() {
            b.skip(5);
            if acmod == 2 {
                b.skip(4);
            }
            if acmod >= 6 {
                b.skip(2);
            }
            for _ in 0..twice {
                if b.flag() {
                    b.skip(8);
                }
            }
            if !reduced {
                b.skip(1);
            }
        }
        if kind == 0 && blocks != 6 {
            b.skip(1);
        }
        if kind == 2 && (blocks == 6 || b.flag()) {
            b.skip(6);
        }
        // addbsi: ETSI TS 103 420's flag_ec3_extension_type_a (JOC, i.e. Atmos) is the first byte's last bit.
        let mut atmos = false;
        if b.flag() {
            b.skip(6 + 7);
            atmos = b.flag();
        }
        b.ok()?;
        Some(Self {
            eac3: true,
            dependent: kind == 1,
            size,
            sample_rate: rate,
            blocks,
            mask: ac3_mask(acmod, lfe),
            chan_map,
            bit_rate: 8 * size as u64 * rate as u64 / (blocks as u64 * 256),
            atmos,
            reduced,
        })
    }
}

/// One packet: an independent frame and the dependent ones behind it, whose channels FFmpeg adds.
fn ac3(packet: &[u8]) -> Option<Ac3> {
    let swapped: Vec<u8>;
    let mut rest = packet;
    if rest.starts_with(&[0x77, 0x0B]) {
        swapped = rest
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|w| [w[1], w[0]])
            .collect();
        rest = &swapped;
    }
    let mut cur = Ac3Frame::parse(rest).filter(|f| !f.dependent)?;
    let mut mask = cur.mask;
    let mut bit_rate = cur.bit_rate;
    loop {
        if cur.reduced || cur.size > rest.len() {
            return None;
        }
        rest = &rest[cur.size..];
        // FFmpeg ignores up to 16 bytes behind a frame; more must be another frame.
        if rest.len() <= 16 {
            break;
        }
        let next = Ac3Frame::parse(rest)?;
        if !next.dependent || next.blocks != cur.blocks || next.sample_rate != cur.sample_rate {
            break;
        }
        // The layout is the frame before plus the mapped channels; the rate the last two frames'.
        mask = cur.mask;
        for (i, &m) in EAC3_LOCATIONS.iter().enumerate() {
            if next.chan_map & (0x8000 >> i) != 0 {
                mask |= m;
            }
        }
        bit_rate = cur.bit_rate + next.bit_rate;
        cur = next;
    }
    if mask.count_ones() > 16 {
        return None;
    }
    Some(Ac3 {
        eac3: cur.eac3,
        sample_rate: cur.sample_rate,
        mask,
        bit_rate,
        atmos: cur.atmos,
    })
}

// ---- TrueHD, MLP --------------------------------------------------------------------------------------------

struct MajorSync {
    atmos: bool,
    sample_rate: u32,
    mask: u64,
    bits: u32,
    /// None when the stream's rate varies.
    bit_rate: Option<u64>,
    frame_size: u32,
}

/// CRC-16 with polynomial x^16+x^5+x^3+x^2+1 (0x002D), no reflection.
fn mlp_crc(b: &[u8]) -> u16 {
    b.iter().fold(0u16, |mut c, &x| {
        c ^= (x as u16) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 {
                c << 1 ^ 0x2D
            } else {
                c << 1
            };
        }
        c
    })
}

fn truehd_mask(bits: u32) -> u64 {
    const CH: [u64; 13] = [
        STEREO,
        FC,
        LFE,
        SIDES,
        TFL | TFR,
        FLC | FRC,
        BACKS,
        BC,
        TC,
        DIRECT,
        WIDE,
        TFC,
        LFE2,
    ];
    CH.iter()
        .enumerate()
        .filter(|(i, _)| bits >> i & 1 != 0)
        .fold(0, |m, (_, &c)| m | c)
}

fn mlp_mask(arrangement: u32) -> u64 {
    let (q, b4) = (STEREO | BACKS, STEREO | BC);
    match arrangement {
        0 => MONO,
        1 => STEREO,
        2 => b4,
        3 => q,
        4 => STEREO | LFE,
        5 => b4 | LFE,
        6 | 18 => q | LFE,
        7 => FRONT3,
        8 | 13 => FRONT3 | BC,
        9 | 14 | 19 => FRONT3 | BACKS,
        10 | 15 => FRONT3 | LFE,
        11 | 16 => FRONT3 | BC | LFE,
        12 | 17 | 20 => FRONT3 | BACKS | LFE,
        _ => 0,
    }
}

/// The major sync of an access unit (behind its 4-byte header).
fn mlp_major_sync(au: &[u8], truehd: bool) -> Option<MajorSync> {
    let s = au.get(4..)?;
    let sync = be32(s, 0)?;
    if sync != if truehd { 0xF872_6FBA } else { 0xF872_6FBB } || s.len() < 28 {
        return None;
    }
    let mut size = 28;
    if truehd && s[25] & 1 != 0 {
        size += 2 + (s[26] >> 4) as usize * 2;
    }
    let head = s.get(..size)?;
    let word = |at: usize| u16::from_be_bytes([head[at], head[at + 1]]);
    if mlp_crc(&head[..size - 4]) ^ word(size - 4) != word(size - 2) {
        return None;
    }
    let mut b = Bits::new(head);
    b.skip(32);
    let rate = |code: u32| {
        (code != 15).then(|| (if code & 8 != 0 { 44100u32 } else { 48000 }) << (code & 7))
    };
    let (code, bits, thd1, thd2, mlp);
    if truehd {
        bits = 24;
        code = b.get(4);
        b.skip(8);
        thd1 = truehd_mask(b.get(5));
        b.skip(2);
        thd2 = truehd_mask(b.get(13));
        mlp = 0;
    } else {
        let depth = |q: u32| [16u32, 20, 24].get(q as usize).copied().unwrap_or(0);
        bits = depth(b.get(4));
        let second = depth(b.get(4));
        code = b.get(4);
        let code2 = b.get(4);
        if bits == 0 || second > bits || rate(code2).is_some_and(|r| Some(r) != rate(code)) {
            return None;
        }
        b.skip(11);
        (thd1, thd2, mlp) = (0, 0, mlp_mask(b.get(5)));
    }
    let sample_rate = rate(code).filter(|&r| r <= 192_000)?;
    b.skip(48);
    let vbr = b.flag();
    let peak = b.get(15) as u64;
    let substreams = b.get(4);
    b.skip(4);
    let info = b.get(8);
    b.ok()?;
    if substreams == 0 || substreams > if truehd { 4 } else { 2 } {
        return None;
    }
    let mask = if !truehd {
        mlp
    } else {
        // The presentation of the last substream FFmpeg decodes (at most the third).
        match substreams {
            1 => match (thd1.count_ones(), thd2.count_ones()) {
                (2, 2) => STEREO,
                (1, 1) => MONO,
                _ => 0,
            },
            2 => thd2,
            _ if thd2 != 0 => thd2,
            _ => thd1,
        }
    };
    Some(MajorSync {
        atmos: truehd && substreams == 4 && info & 0x80 != 0,
        sample_rate,
        mask,
        bits,
        bit_rate: (!vbr)
            .then_some((peak * sample_rate as u64 + 8) >> 4)
            .filter(|&r| r != 0),
        frame_size: 40 << (code & 7),
    })
}

// ---- DTS ----------------------------------------------------------------------------------------------------

struct Dts {
    profile: Option<i32>,
    sample_rate: u32,
    mask: u64,
    bits_per_raw_sample: u32,
    bit_rate: u64,
}

const SYNC_CORE: u32 = 0x7FFE_8001;
const SYNC_EXSS: u32 = 0x6458_2025;
const SYNC_XCH: u32 = 0x5A5A_5A5A;
const SYNC_XXCH: u32 = 0x4700_4A03;
const SYNC_X96: u32 = 0x1D95_F262;
const SYNC_XBR: u32 = 0x655E_315E;
const SYNC_LBR: u32 = 0x0A80_1921;
const SYNC_XLL: u32 = 0x41A2_9547;

/// Extension substream coding components.
const EXSS_CORE: u32 = 0x010;
const EXSS_XBR: u32 = 0x020;
const EXSS_XXCH: u32 = 0x040;
const EXSS_X96: u32 = 0x080;
const EXSS_LBR: u32 = 0x100;
const EXSS_XLL: u32 = 0x200;
const EXSS_RESERVED: u32 = 0xC00;

/// Extension substream sampling frequencies.
const DTS_RATES: [u32; 16] = [
    8000, 16000, 32000, 64000, 128_000, 22050, 44100, 88200, 176_400, 352_800, 12000, 24000, 48000,
    96000, 192_000, 384_000,
];
/// Core sampling frequencies, 0 = invalid.
const DTS_CORE_RATES: [u32; 16] = [
    0, 8000, 16000, 32000, 0, 0, 11025, 22050, 44100, 0, 0, 12000, 24000, 48000, 96000, 192_000,
];
/// Core bit rates in kbit/s x 10; 0 = open, variable or lossless.
const DTS_CORE_RATE_TABLE: [u32; 32] = [
    320, 560, 640, 960, 1120, 1280, 1920, 2240, 2560, 3200, 3840, 4480, 5120, 5760, 6400, 7680,
    8960, 10240, 11520, 12800, 13440, 14080, 14112, 14720, 15360, 19200, 20480, 30720, 38400, 0, 0,
    0,
];

// DTS speaker mask bits.
const D_C: u32 = 1;
const D_LR: u32 = 6;
const D_SS: u32 = 0x18;
const D_LFE: u32 = 0x20;
const D_CS: u32 = 0x40;
const D_LRW: u32 = 0x60000;

/// The AV_CH_* bits FFmpeg gives a DTS speaker mask.
fn dts_mask(mask: u32) -> u64 {
    const SPEAKER: [u64; 28] = [
        FC, FL, FR, SL, SR, LFE, BC, BL, BR, SL, SR, FLC, FRC, TFL, TFC, TFR, LFE, FLC, FRC, TC,
        TFL, TFR, TBC, TBL, TBR, BC, BL, BR,
    ];
    let wide = mask & !D_LFE == D_C | D_LR | D_SS | D_LRW;
    let mut m = 0;
    for (i, &s) in SPEAKER.iter().enumerate() {
        if mask >> i & 1 != 0 {
            m |= match i {
                3 if wide => BL,
                4 if wide => BR,
                _ => s,
            };
        }
    }
    m
}

struct DtsCore {
    size: usize,
    rate: u32,
    mask: u32,
    bit_rate: u64,
    /// Samples per channel in the frame.
    samples: u32,
    ext: Option<u32>,
}

fn dts_core(f: &[u8]) -> Option<DtsCore> {
    let mut b = Bits::new(f);
    if b.get(32) != SYNC_CORE {
        return None;
    }
    b.skip(1);
    if b.get(5) != 31 {
        return None;
    }
    let crc = b.flag();
    let blocks = b.get(7) + 1;
    let size = b.get(14) as usize + 1;
    let amode = b.get(6);
    let rate = DTS_CORE_RATES[b.get(4) as usize];
    let bit_rate = DTS_CORE_RATE_TABLE[b.get(5) as usize] as u64 * 100;
    let reserved = b.flag();
    b.skip(4);
    let ext_type = b.get(3);
    let ext = b.flag();
    b.skip(1);
    let lfe = b.get(2);
    b.skip(1 + if crc { 16 } else { 0 } + 1 + 4 + 2);
    let pcm_resolution = b.get(3);
    b.ok()?;
    if !blocks.is_multiple_of(8)
        || size < 96
        || size > f.len()
        || rate == 0
        || reserved
        || lfe == 3
        || matches!(pcm_resolution, 4 | 7)
    {
        return None;
    }
    let mut mask = match amode {
        0 => D_C,
        1..=4 => D_LR,
        5 => D_C | D_LR,
        6 => D_LR | D_CS,
        7 => D_C | D_LR | D_CS,
        8 => D_LR | D_SS,
        9 => D_C | D_LR | D_SS,
        _ => return None,
    };
    if lfe != 0 {
        mask |= D_LFE;
    }
    Some(DtsCore {
        size,
        rate,
        mask,
        bit_rate,
        samples: blocks * 32,
        ext: ext.then_some(ext_type),
    })
}

/// CRC-16/CCITT-FALSE.
fn dts_crc(b: &[u8]) -> u16 {
    b.iter().fold(0xFFFF, |mut c: u16, &x| {
        c ^= (x as u16) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 {
                c << 1 ^ 0x1021
            } else {
                c << 1
            };
        }
        c
    })
}

/// An XXCH frame's speaker mask together with the core's.
fn dts_xxch(x: &[u8], core: u32) -> Option<u32> {
    let mut b = Bits::new(x);
    if b.get(32) != SYNC_XXCH {
        return None;
    }
    let size = b.get(6) as usize + 1;
    b.skip(1);
    let nbits = b.get(5) + 1;
    let sets = b.get(2) + 1;
    b.skip(14);
    if nbits <= 6 || sets > 1 {
        return None;
    }
    let core_mask = b.get(nbits);
    // The core's surrounds may be renamed to side surrounds.
    let mut want = core;
    for (s, ss) in [(0x08, 0x200), (0x10, 0x400)] {
        if want & s != 0 && core_mask & ss != 0 {
            want = want & !s | ss;
        }
    }
    b.seek(size * 8)?;
    b.skip(7);
    let channels = b.get(3) + 1;
    let extra = b.get(nbits - 6) << 6;
    b.ok()?;
    (core_mask == want && extra.count_ones() == channels && core_mask & extra == 0)
        .then_some(core_mask | extra)
}

/// The core frame's own extension (channel extensions, 96 kHz), found by its sync word from the frame's end.
enum CoreExt {
    None,
    Mask(u32),
    X96,
}

fn dts_core_ext(f: &[u8], core: &DtsCore) -> Option<CoreExt> {
    let Some(kind) = core.ext else {
        return Some(CoreExt::None);
    };
    let f = &f[..core.size];
    // Behind the core header at the earliest.
    for at in (4..f.len() / 4).rev().map(|w| w * 4) {
        let word = be32(f, at)?;
        let next = be32(f, at + 4).unwrap_or(0);
        let left = f.len() - at;
        match kind {
            0 if word == SYNC_XCH => {
                let size = (next >> 22) as usize + 1;
                if size >= 96 && (size == left || size == left + 1) && next >> 15 & 0x7F == 8 {
                    return Some(if core.mask & D_CS != 0 {
                        CoreExt::None
                    } else {
                        CoreExt::Mask(core.mask | D_CS)
                    });
                }
            }
            2 if word == SYNC_X96 => {
                let size = (next >> 20) as usize + 1;
                if size >= 96 && size == left {
                    return Some(CoreExt::X96);
                }
            }
            6 if word == SYNC_XXCH => {
                let size = (next >> 26) as usize + 1;
                if size >= 11 && size <= left && dts_crc(&f[at + 4..at + size]) == 0 {
                    // A frame that is there but does not parse: not settled.
                    return Some(CoreExt::Mask(dts_xxch(&f[at..], core.mask)?));
                }
            }
            _ => {}
        }
    }
    Some(CoreExt::None)
}

#[derive(Default)]
struct Exss {
    mask: u32,
    /// (offset, size) in the substream.
    xbr: (usize, usize),
    xxch: (usize, usize),
    x96: (usize, usize),
    lbr: (usize, usize),
    xll: (usize, usize),
    one_to_one: bool,
}

/// DTS speaker pair mask: a pair bit counts twice.
fn pair_count(mask: u32) -> u32 {
    (mask & 0xFFFF | (mask & 0xAE66) << 16).count_ones()
}

fn dts_exss(x: &[u8]) -> Option<Exss> {
    let mut b = Bits::new(x);
    b.skip(32 + 8);
    let index = b.get(2);
    let wide = b.flag();
    let header = b.get(if wide { 12 } else { 8 }) as usize + 1;
    let size_bits = if wide { 20 } else { 16 };
    let total = b.get(size_bits) as usize + 1;
    if total > x.len() {
        return None;
    }
    let fixed = b.flag();
    let mut mix: Vec<u32> = Vec::new();
    let mut mix_present = false;
    if fixed {
        b.skip(5);
        if b.flag() {
            b.skip(36);
        }
        // FFmpeg reads one presentation of one asset.
        if b.get(3) != 0 || b.get(3) != 0 {
            return None;
        }
        let active = b.get(index + 1);
        b.skip(active.count_ones() as usize * 8);
        mix_present = b.flag();
        if mix_present {
            b.skip(2);
            let n = (b.get(2) + 1) * 4;
            for _ in 0..b.get(2) + 1 {
                mix.push(pair_count(b.get(n)));
            }
        }
    }
    let asset = b.get(size_bits) as usize + 1;
    if header + asset > total {
        return None;
    }
    // Asset descriptor.
    let start = b.pos;
    let descriptor = b.get(9) as usize + 1;
    b.skip(3);
    let mut e = Exss::default();
    let (mut stereo, mut six, mut channels) = (false, false, 0);
    if fixed {
        for n in [4, 24] {
            if b.flag() {
                b.skip(n);
            }
        }
        if b.flag() {
            let n = b.get(10) as usize + 1;
            b.skip(n * 8);
        }
        b.skip(5 + 4);
        channels = b.get(8) + 1;
        e.one_to_one = b.flag();
        if e.one_to_one {
            stereo = channels > 2 && b.flag();
            six = channels > 6 && b.flag();
            let mut n = 0;
            if b.flag() {
                n = (b.get(2) + 1) * 4;
                b.skip(n as usize);
            }
            let sets = b.get(3);
            if sets != 0 && n == 0 {
                return None;
            }
            let speakers: Vec<u32> = (0..sets).map(|_| pair_count(b.get(n))).collect();
            for s in speakers {
                let n = b.get(5) + 1;
                for _ in 0..s {
                    let remap = b.get(n);
                    b.skip(remap.count_ones() as usize * 5);
                }
            }
        } else {
            b.skip(3);
        }
    }
    let drc = b.flag();
    if drc {
        b.skip(8);
    }
    if b.flag() {
        b.skip(5);
    }
    if drc && stereo {
        b.skip(8);
    }
    if mix_present && b.flag() {
        b.skip(1 + 6);
        let custom = b.get(2) == 3;
        b.skip(if custom { 8 } else { 3 });
        if b.flag() {
            b.skip(6 * mix.iter().sum::<u32>() as usize);
        } else {
            b.skip(6 * mix.len());
        }
        let n = channels + if six { 6 } else { 0 } + if stereo { 2 } else { 0 };
        for &out in &mix {
            if out == 0 || out > 32 {
                return None;
            }
            for _ in 0..n {
                let map = b.get(out);
                b.skip(map.count_ones() as usize * 6);
            }
        }
    }
    let mut sizes = [0usize; 6]; // core, XBR, XXCH, X96, LBR, XLL
    let lbr = |b: &mut Bits| {
        let n = b.get(14) as usize + 1;
        if b.flag() {
            b.skip(2);
        }
        n
    };
    let xll = |b: &mut Bits| {
        let n = b.get(size_bits) as usize + 1;
        if b.flag() {
            b.skip(4);
            let delay = b.get(5) as usize + 1;
            b.skip(delay + size_bits as usize);
        }
        n
    };
    match b.get(2) {
        0 => {
            e.mask = b.get(12);
            if e.mask & EXSS_CORE != 0 {
                sizes[0] = lbr(&mut b);
            }
            if e.mask & EXSS_XBR != 0 {
                sizes[1] = b.get(14) as usize + 1;
            }
            if e.mask & EXSS_XXCH != 0 {
                sizes[2] = b.get(14) as usize + 1;
            }
            if e.mask & EXSS_X96 != 0 {
                sizes[3] = b.get(12) as usize + 1;
            }
            if e.mask & EXSS_LBR != 0 {
                sizes[4] = lbr(&mut b);
            }
            if e.mask & EXSS_XLL != 0 {
                sizes[5] = xll(&mut b);
            }
            b.skip((e.mask & EXSS_RESERVED).count_ones() as usize * 16);
        }
        1 => {
            e.mask = EXSS_XLL;
            sizes[5] = xll(&mut b);
        }
        2 => {
            e.mask = EXSS_LBR;
            sizes[4] = lbr(&mut b);
        }
        _ => {}
    }
    b.seek(start + descriptor * 8)?;
    b.seek(header * 8)?;
    let mut at = header;
    let mut out = [(0, 0); 6];
    for (o, &s) in out.iter_mut().zip(&sizes) {
        *o = (at, s);
        at += s;
    }
    if at > header + asset {
        return None;
    }
    [_, e.xbr, e.xxch, e.x96, e.lbr, e.xll] = out;
    Some(e)
}

/// Lossless extension (DTS-HD MA): mask, rate, storage bits and the sync word behind the last band.
struct Xll {
    mask: u32,
    rate: u32,
    band_rate: u32,
    samples: u32,
    bits: u32,
    /// Some channels are coded as a difference to the core.
    residual: bool,
    tail: u32,
}

fn dts_xll(x: &[u8], one_to_one: bool) -> Option<Xll> {
    let mut b = Bits::new(x);
    if b.get(32) != SYNC_XLL || b.get(4) != 0 {
        return None;
    }
    let header = b.get(8) as usize + 1;
    let n = b.get(5) + 1;
    let size = b.get(n) as usize + 1;
    let sets = b.get(4) + 1;
    let segments_log2 = b.get(4);
    let samples_log2 = b.get(4);
    let segment_bits = b.get(5) + 1;
    b.skip(3);
    let mask_bits = b.get(5) + 1;
    b.seek(header * 8)?;
    if sets > 3 || segments_log2 > 10 || !(1..=9).contains(&samples_log2) || size > x.len() {
        return None;
    }
    let mut out: Option<Xll> = None;
    let mut bands = 1;
    let mut before = 0; // channels of the sets before in the hierarchy
    for set in 0..sets {
        let at = b.pos;
        let len = b.get(10) as usize + 1;
        let channels = b.get(4) + 1;
        if channels > 8 {
            return None;
        }
        let residual = b.get(channels) != (1 << channels) - 1;
        let pcm = b.get(5) + 1;
        let bits = b.get(5) + 1;
        let rate = DTS_RATES[b.get(4) as usize];
        if !matches!(bits, 16 | 20 | 24) || pcm > bits || rate > 192_000 || b.get(4) != 0 {
            return None;
        }
        let mask = if one_to_one {
            let primary = b.flag();
            if primary != (set == 0) {
                return None;
            }
            let downmix = b.flag();
            if downmix {
                b.skip(1);
            }
            let mut rows = before;
            if downmix && primary {
                rows = *[1, 2, 2, 3, 3, 4, 4].get(b.get(3) as usize)?;
            }
            let hierarchy = b.flag();
            if !hierarchy && sets != 1 {
                return None;
            }
            if downmix {
                let per_row = channels + if primary { 0 } else { 1 };
                b.skip((rows * per_row * 9) as usize);
            }
            if hierarchy {
                before += channels;
            }
            if !b.flag() {
                return None;
            }
            let mask = b.get(mask_bits);
            if mask.count_ones() != channels {
                return None;
            }
            mask
        } else {
            if channels != 2 || sets != 1 || b.flag() {
                return None;
            }
            D_LR
        };
        if rate > 96000 {
            if b.flag() {
                return None;
            }
            bands = 2;
        }
        match &mut out {
            None => {
                out = Some(Xll {
                    mask,
                    rate,
                    band_rate: rate / bands,
                    samples: 1 << (segments_log2 + samples_log2),
                    bits,
                    residual,
                    tail: 0,
                });
            }
            Some(o) => {
                if o.rate != rate || o.bits != bits {
                    return None;
                }
                o.mask |= mask;
                o.residual |= residual;
            }
        }
        b.seek(at + len * 8)?;
    }
    // NAVI: the size of every band, segment and channel set; they end where a DTS:X extension may start.
    let count = bands << segments_log2 as usize;
    let count = count * sets;
    if count > 1024 {
        return None;
    }
    let mut data = 0usize;
    for _ in 0..count {
        data += b.get(segment_bits) as usize + 1;
    }
    b.skip(b.pos.wrapping_neg() % 8);
    b.skip(16);
    b.ok()?;
    let end = (b.pos / 8).checked_add(data)?;
    if end > size {
        return None;
    }
    let mut out = out?;
    let aligned = end.next_multiple_of(4);
    if size > aligned {
        out.tail = be32(x, aligned).unwrap_or(0);
    }
    Some(out)
}

/// DTS Express (LBR).
fn dts_lbr(x: &[u8]) -> Option<Dts> {
    let le16 = |at: usize| Some(u16::from_le_bytes([*x.get(at)?, *x.get(at + 1)?]) as u32);
    // Only a frame with the decoder setup says anything.
    if be32(x, 0)? != SYNC_LBR || *x.get(4)? != 2 {
        return None;
    }
    let rate = *DTS_RATES.get(*x.get(5)? as usize)?;
    let mask = le16(6)?;
    let version = le16(8)?;
    let flags = *x.get(10)?;
    let high = *x.get(11)? as u32;
    let bit_rate = le16(14)? | (high & 0xF0) << 12;
    // Not settled: what FFmpeg refuses (multichannel downmix, other versions, a missing front) or stereo downmix.
    if rate > 48000 || mask & 7 == 0 || version & 0xFF00 != 0x800 || flags & 0x60 != 0 {
        return None;
    }
    let mut m = match mask & 7 {
        1 => MONO,
        2 => STEREO,
        3 => FRONT3,
        4 => SIDES,
        5 => FC | SIDES,
        6 => STEREO | SIDES,
        _ => FRONT3 | SIDES,
    };
    if flags & 2 != 0 && rate == 48000 {
        m |= LFE;
    }
    Some(Dts {
        profile: Some(PROFILE_DTS_EXPRESS),
        sample_rate: rate,
        mask: m,
        bits_per_raw_sample: 0,
        bit_rate: bit_rate as u64,
    })
}

/// One DTS packet: a core frame, an extension substream, or both.
fn dts(f: &[u8]) -> Option<Dts> {
    let mut rest = f;
    let core = match be32(f, 0)? {
        SYNC_CORE => {
            let c = dts_core(f)?;
            let at = c.size.next_multiple_of(4);
            rest = if f.len() > at + 4 { &f[at..] } else { &[] };
            Some(c)
        }
        SYNC_EXSS => None,
        // Little endian and 14-bit cores do not occur in these containers.
        _ => return None,
    };
    let exss = if be32(rest, 0) == Some(SYNC_EXSS) {
        dts_exss(rest)?
    } else {
        Exss::default()
    };
    let part = |(at, n): (usize, usize)| rest.get(at..at + n);
    if exss.mask & EXSS_LBR != 0 {
        return dts_lbr(part(exss.lbr)?);
    }
    if exss.mask & EXSS_XLL != 0 {
        let x = dts_xll(part(exss.xll)?, exss.one_to_one)?;
        if x.residual {
            // FFmpeg decodes the difference only on a core of the same length and rate (48 kHz under 96 kHz too).
            let c = core.as_ref()?;
            let double = x.band_rate == 96000 && c.rate == 48000;
            if !(double || c.rate == x.band_rate)
                || x.samples != if double { c.samples * 2 } else { c.samples }
            {
                return None;
            }
        }
        let profile = match x.tail {
            0x0200_0850 => PROFILE_DTS_HD_MA_X,
            t if t >> 1 == 0xF140_00D0 >> 1 => PROFILE_DTS_HD_MA_X_IMAX,
            _ => PROFILE_DTS_HD_MA,
        };
        return Some(Dts {
            // Without a core, FFmpeg's parser writes MA over DTS:X again if it reads another frame.
            profile: (core.is_some() || profile == PROFILE_DTS_HD_MA).then_some(profile),
            sample_rate: x.rate,
            mask: dts_mask(x.mask),
            bits_per_raw_sample: x.bits,
            bit_rate: 0,
        });
    }
    let core = core?;
    let ext = dts_core_ext(f, &core)?;
    let mut d = Dts {
        profile: Some(PROFILE_DTS),
        sample_rate: core.rate,
        mask: 0,
        bits_per_raw_sample: 0,
        bit_rate: core.bit_rate,
    };
    let mut mask = core.mask;
    let mut x96 = false;
    match ext {
        CoreExt::None => {}
        CoreExt::Mask(m) => {
            mask = m;
            d.profile = Some(PROFILE_DTS_ES);
        }
        CoreExt::X96 => {
            x96 = true;
            d.profile = Some(PROFILE_DTS_96_24);
        }
    }
    let sync = |at: (usize, usize), want: u32| part(at).and_then(|x| be32(x, 0)) == Some(want);
    if exss.mask & EXSS_XXCH != 0 {
        mask = dts_xxch(part(exss.xxch)?, core.mask)?;
        d.profile = Some(PROFILE_DTS_HD_HRA);
    }
    if exss.mask & EXSS_XBR != 0 {
        if !sync(exss.xbr, SYNC_XBR) {
            return None;
        }
        d.profile = Some(PROFILE_DTS_HD_HRA);
    }
    if exss.mask & EXSS_X96 != 0 {
        if !sync(exss.x96, SYNC_X96) {
            return None;
        }
        x96 = true;
        d.profile = Some(PROFILE_DTS_HD_HRA);
    }
    if d.profile == Some(PROFILE_DTS_HD_HRA) {
        d.bit_rate = 0;
    }
    if x96 {
        d.sample_rate *= 2;
    }
    d.mask = dts_mask(mask);
    Some(d)
}

// ---- MPEG audio ---------------------------------------------------------------------------------------------

struct Mpa {
    layer: u32,
    rate: u32,
    channels: u32,
    bit_rate: u64,
    samples: u32,
}

fn mpa_header(f: &[u8]) -> Option<Mpa> {
    const KBPS: [[u16; 14]; 5] = [
        [
            32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
        ],
        [
            32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
        ],
        [
            32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ],
        [
            32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256,
        ],
        [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    ];
    // FFmpeg's decoder skips zero bytes in front.
    let at = f.iter().position(|&x| x != 0)?;
    let h = be32(f, at)?;
    let (version, layer_code) = (h >> 19 & 3, h >> 17 & 3);
    if h >> 21 != 0x7FF || version == 1 || layer_code == 0 {
        return None;
    }
    let layer = 4 - layer_code;
    let lsf = version != 3;
    let table = match (lsf, layer) {
        (false, l) => l as usize - 1,
        (true, 1) => 3,
        (true, _) => 4,
    };
    // Index 0 (free format) is not decoded.
    let bit_rate = *KBPS[table].get((h >> 12 & 15).checked_sub(1)? as usize)? as u64 * 1000;
    let shift = match version {
        3 => 0,
        2 => 1,
        _ => 2,
    };
    let rate = [44100u32, 48000, 32000].get((h >> 10 & 3) as usize)? >> shift;
    Some(Mpa {
        layer,
        rate,
        channels: if h >> 6 & 3 == 3 { 1 } else { 2 },
        bit_rate,
        samples: match layer {
            1 => 384,
            3 if lsf => 576,
            _ => 1152,
        },
    })
}

fn mpeg_audio(c: &Container, frames: &[&[u8]], p: &mut AudioParams) {
    let Some(first) = frames.first() else {
        container_values(c, p);
        return;
    };
    let h = mpa_header(first);
    let codec = h.as_ref().map(|h| ids::MP1 + 1 - h.layer);
    let Some(h) = h.filter(|_| {
        // FFmpeg follows a layer other than the container's from the second frame on.
        codec == Some(c.codec)
            || frames
                .get(1)
                .and_then(|f| mpa_header(f))
                .is_some_and(|n| codec == Some(ids::MP1 + 1 - n.layer))
    }) else {
        p.codec = None;
        return;
    };
    p.codec = codec;
    p.sample_rate = Some(h.rate);
    p.layout(if h.channels == 1 { MONO } else { STEREO });
    p.frame_size = Some(h.samples);
    // FFmpeg averages the rate over the frames it reads.
    if frames
        .iter()
        .all(|f| mpa_header(f).is_none_or(|n| n.bit_rate == h.bit_rate))
    {
        p.bit_rate = Some(h.bit_rate);
    }
}

// ---- FLAC, ALAC, Opus, Vorbis, PCM ------------------------------------------------------------------------

/// The channel layouts RFC 9639 and the Vorbis I spec name by count; `sides`/`backs` differ between them.
fn count_layout(n: u32, five: u64, seven: u64) -> u64 {
    match n {
        1 => MONO,
        2 => STEREO,
        3 => FRONT3,
        4 => STEREO | BACKS,
        5 => FRONT3 | five,
        6 => FRONT3 | five | LFE,
        7 => FRONT3 | seven | BC | LFE,
        8 => FRONT3 | SIDES | BACKS | LFE,
        _ => 0,
    }
}

fn flac(c: &Container, first: Option<&[u8]>, p: &mut AudioParams) {
    let x = c.extradata;
    let x = if x.starts_with(b"fLaC") {
        x.get(8..)
    } else {
        Some(x)
    };
    let mut b = Bits::new(x.unwrap_or(&[]));
    b.skip(16);
    let max_block = b.get(16);
    b.skip(48);
    let rate = b.get(20);
    let channels = b.get(3) + 1;
    let bits = b.get(5) + 1;
    b.skip(36 + 128);
    if b.over || max_block < 16 || bits < 4 {
        return;
    }
    // The first frame's own header wins in FFmpeg; one that disagrees is not settled here.
    let (mut same_rate, mut same_channels) = (true, true);
    if let Some(f) = first {
        let mut b = Bits::new(f);
        if b.get(15) == 0x7FFC {
            b.skip(1);
            let block = b.get(4);
            let code = b.get(4);
            let ch = b.get(4);
            let size = b.get(3);
            b.skip(1);
            let lead = (b.peek(8) as u8).leading_ones();
            b.skip(if lead == 0 { 8 } else { lead as usize * 8 });
            b.skip(match block {
                6 => 8,
                7 => 16,
                _ => 0,
            });
            let own = match code {
                0 => rate,
                12 => b.get(8) * 1000,
                13 => b.get(16),
                14 => b.get(16) * 10,
                15 => 0,
                i => [
                    0, 88200, 176_400, 192_000, 8000, 16000, 22050, 24000, 32000, 44100, 48000,
                    96000,
                ][i as usize],
            };
            let own_channels = if ch < 8 { ch + 1 } else { 2 };
            let own_bits = [0, 8, 12, 0, 16, 20, 24, 32][size as usize];
            if own_bits != 0 && own_bits != bits {
                return;
            }
            same_rate = own == rate && !b.over;
            same_channels = own_channels == channels;
        }
    }
    p.bits_per_raw_sample = Some(bits);
    p.sample_rate = Some(rate).filter(|&r| same_rate && r != 0);
    if same_channels {
        if c.channel_mask.count_ones() == channels {
            p.layout(c.channel_mask);
        } else {
            p.layout(count_layout(channels, SIDES, SIDES));
        }
    }
}

fn alac(c: &Container, p: &mut AudioParams) {
    // 12 bytes of atom header, then the cookie.
    let x = c.extradata;
    let (Some(samples), Some(rate), true) = (be32(x, 12), be32(x, 32), x.len() >= 36) else {
        return;
    };
    let (bits, mut channels) = (x[17] as u32, x[21] as u32);
    if channels == 0 {
        channels = c.channels;
    }
    if samples == 0
        || samples > 1 << 24
        || !matches!(bits, 16 | 20 | 24 | 32)
        || !(1..=8).contains(&channels)
    {
        return;
    }
    p.bits_per_raw_sample = Some(bits);
    p.sample_rate = Some(rate).filter(|&r| r != 0);
    p.layout(match channels {
        4 => FRONT3 | BC,
        7 => FRONT3 | BACKS | BC | LFE,
        8 => FRONT3 | BACKS | FLC | FRC | LFE,
        n => count_layout(n, BACKS, BACKS),
    });
}

fn opus(c: &Container, p: &mut AudioParams) {
    let x = c.extradata;
    let channels;
    let map;
    if x.is_empty() {
        if c.channels > 2 {
            return;
        }
        (channels, map) = (if c.channels == 1 { 1 } else { 2 }, 0);
    } else if x.len() < 19 || x[8] > 15 || x[9] == 0 {
        return;
    } else {
        (channels, map) = (x[9] as u32, x[18]);
    }
    match map {
        0 if channels <= 2 => p.layout(if channels == 1 { MONO } else { STEREO }),
        1 if channels <= 8 && x.len() >= 21 + channels as usize => {
            p.layout(count_layout(channels, BACKS, SIDES));
        }
        // Ambisonics and unordered channels.
        2 | 255 if x.len() >= 21 + channels as usize => {
            p.channels = Some(channels);
            p.channel_mask = (map == 255).then_some(0);
        }
        _ => return,
    }
    p.sample_rate = Some(48000);
}

/// The identification header: the first of the three Xiph-laced packets, or behind a 16-bit length.
fn vorbis(c: &Container, p: &mut AudioParams) {
    let x = c.extradata;
    let id = if x.first() == Some(&2) {
        // Two lacing sizes (runs of 255).
        let mut at = 1;
        for _ in 0..2 {
            let Some(n) = x.get(at..).and_then(|s| s.iter().position(|&b| b != 255)) else {
                return;
            };
            at += n + 1;
        }
        x.get(at..)
    } else if x.starts_with(&[0, 30]) {
        x.get(2..)
    } else {
        return;
    };
    let Some(id) = id.and_then(|i| i.get(..30)) else {
        return;
    };
    if !id.starts_with(b"\x01vorbis\0\0\0\0") {
        return;
    }
    let channels = id[11] as u32;
    let rate = u32::from_le_bytes([id[12], id[13], id[14], id[15]]);
    if channels == 0 || rate == 0 {
        return;
    }
    p.sample_rate = Some(rate);
    p.channels = Some(channels);
    p.channel_mask = Some(count_layout(channels, BACKS, SIDES));
}

fn pcm(c: &Container, p: &mut AudioParams) {
    container_values(c, p);
    // WAVEFORMATEXTENSIBLE has a channel mask of its own.
    if c.codec_tag == 0xFFFE {
        p.channel_mask = None;
    }
    let bits = match c.codec {
        ids::PCM_U8 => 8,
        ids::PCM_S16LE | ids::PCM_S16BE => 16,
        ids::PCM_S24LE | ids::PCM_S24BE => 24,
        ids::PCM_F64LE => 64,
        _ => 32,
    };
    p.bits_per_coded_sample = Some(bits);
    p.bits_per_raw_sample = Some(match c.codec {
        ids::PCM_S24LE | ids::PCM_S24BE => 24,
        ids::PCM_S32LE | ids::PCM_S32BE => 32,
        _ => 0,
    });
    if let (Some(r), Some(n)) = (p.sample_rate, p.channels) {
        p.bit_rate = Some(r as u64 * n as u64 * bits as u64);
    }
}

#[cfg(test)]
mod tests;
