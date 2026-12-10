//! Byte-stream helpers shared by the codec parsers: NAL unit splitting (Annex B and length-prefixed), emulation
//! prevention removal, SEI message framing, an MSB-first bit reader and the parameter-set hash. Every helper is
//! bounded: [`MAX_UNITS`] units per buffer, [`MAX_SMALL_NAL`] bytes per unescaped parameter set or SEI.

/// NAL units (or MPEG-2 start-code units) looked at per buffer; a keyframe has a few hundred at most.
pub const MAX_UNITS: usize = 4096;
/// Parameter-set and SEI NAL units above this are skipped (real ones are well under 1 KiB, SEI a few KiB).
pub const MAX_SMALL_NAL: usize = 64 * 1024;
/// Bytes of a slice NAL unit read for its header (slice_header fields needed here sit in the first few bytes).
pub const SLICE_HEADER_BYTES: usize = 64;

/// Removes emulation prevention bytes (00 00 03 -> 00 00).
pub fn unescape(nal: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nal.len());
    let mut zeros = 0;
    for &b in nal {
        if zeros >= 2 && b == 3 {
            zeros = 0;
            continue;
        }
        zeros = if b == 0 { zeros + 1 } else { 0 };
        out.push(b);
    }
    out
}

/// Splits an Annex B byte stream at 00 00 01 start codes (a leading zero of a 4-byte start code and trailing
/// zero bytes are dropped from each unit). Also used for MPEG-2 start-code units.
pub fn annexb(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() && starts.len() <= MAX_UNITS {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    starts.truncate(MAX_UNITS);
    let mut out = Vec::with_capacity(starts.len());
    for (k, &s) in starts.iter().enumerate() {
        let mut e = starts.get(k + 1).map_or(data.len(), |&next| next - 3);
        while e > s && data[e - 1] == 0 {
            e -= 1;
        }
        out.push(&data[s..e]);
    }
    out
}

/// Splits length-prefixed NAL units (`n` = 1..=4 bytes, big-endian). Stops at the first length that runs past
/// the buffer, like the wrapper's walker.
pub fn length_prefixed(data: &[u8], n: usize) -> Vec<&[u8]> {
    let mut out = Vec::new();
    if !(1..=4).contains(&n) {
        return out;
    }
    let mut p = 0;
    while p + n <= data.len() && out.len() < MAX_UNITS {
        let len = data[p..p + n]
            .iter()
            .fold(0usize, |a, b| (a << 8) | usize::from(*b));
        p += n;
        if len > data.len() - p {
            break;
        }
        out.push(&data[p..p + len]);
        p += len;
    }
    out
}

/// Splits a packet by its NAL format: length-prefixed when `nal_length_size` is 1..=4, else Annex B.
pub fn split(data: &[u8], nal_length_size: u8) -> Vec<&[u8]> {
    if nal_length_size == 0 {
        annexb(data)
    } else {
        length_prefixed(data, usize::from(nal_length_size))
    }
}

/// SEI messages (payload type, payload) of an unescaped SEI RBSP whose NAL header was removed.
pub fn sei_messages(rbsp: &[u8]) -> Vec<(u32, &[u8])> {
    let mut out = Vec::new();
    let mut p = 0;
    while p < rbsp.len() && !(rbsp[p] == 0x80 && p + 1 == rbsp.len()) {
        let mut t = 0u32;
        while p < rbsp.len() && rbsp[p] == 0xFF {
            t = t.saturating_add(255);
            p += 1;
        }
        let Some(&b) = rbsp.get(p) else { break };
        t = t.saturating_add(u32::from(b));
        p += 1;
        let mut s = 0usize;
        while p < rbsp.len() && rbsp[p] == 0xFF {
            s = s.saturating_add(255);
            p += 1;
        }
        let Some(&b) = rbsp.get(p) else { break };
        s = s.saturating_add(usize::from(b));
        p += 1;
        if s > rbsp.len() - p {
            break;
        }
        out.push((t, &rbsp[p..p + s]));
        p += s;
    }
    out
}

/// 64-bit FNV-1a, continued from `hash` (start with [`FNV_OFFSET`]).
pub fn fnv1a(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

/// FNV-1a offset basis.
pub const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;

/// MSB-first bit reader over a byte slice; every read past the end returns `None`.
pub struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// Starts `bit` bits into `data`.
    pub fn at(data: &'a [u8], bit: usize) -> Self {
        Self { data, pos: bit }
    }

    pub fn bit(&mut self) -> Option<u32> {
        let b = *self.data.get(self.pos / 8)?;
        let v = (b >> (7 - self.pos % 8)) & 1;
        self.pos += 1;
        Some(u32::from(v))
    }

    pub fn flag(&mut self) -> Option<bool> {
        self.bit().map(|b| b == 1)
    }

    /// Reads `n` <= 32 bits.
    pub fn bits(&mut self, n: u32) -> Option<u32> {
        debug_assert!(n <= 32);
        let mut v = 0u64;
        for _ in 0..n {
            v = (v << 1) | u64::from(self.bit()?);
        }
        u32::try_from(v).ok()
    }

    pub fn skip(&mut self, n: usize) -> Option<()> {
        let end = self.pos.checked_add(n)?;
        if end > self.data.len() * 8 {
            return None;
        }
        self.pos = end;
        Some(())
    }

    /// Exp-Golomb ue(v), at most 32 bits of value.
    pub fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        let rest = self.bits(zeros)?;
        rest.checked_add((1u32 << zeros) - 1)
    }

    /// Exp-Golomb se(v).
    pub fn se(&mut self) -> Option<i32> {
        let v = i64::from(self.ue()?);
        let s = if v & 1 == 1 { (v + 1) / 2 } else { -(v / 2) };
        i32::try_from(s).ok()
    }

    /// AV1 uvlc().
    pub fn uvlc(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros >= 32 {
                return Some(u32::MAX);
            }
        }
        let rest = self.bits(zeros)?;
        Some(rest.saturating_add((1u32 << zeros) - 1))
    }
}

/// AV1 leb128() at `*p`, at most 8 bytes; advances `*p`.
pub fn leb128(d: &[u8], p: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..8 {
        let b = *d.get(*p)?;
        *p += 1;
        v |= u64::from(b & 0x7F) << (7 * i);
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}
