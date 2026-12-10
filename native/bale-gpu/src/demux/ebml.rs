//! EBML primitives (RFC 8794) over byte slices: element headers, integers, floats, strings, lacing varints,
//! and a child iterator for a master element held in memory.

use super::io::{Error, Reader, Result};

pub const UNKNOWN_SIZE: u64 = u64::MAX;

/// One element header.
#[derive(Clone, Copy, Debug)]
pub struct Header {
    pub id: u32,
    /// Absolute offset of the data (reader-based) or offset in the slice (slice-based).
    pub data: u64,
    /// Data size, UNKNOWN_SIZE if unknown.
    pub size: u64,
}

impl Header {
    pub fn end(&self) -> Option<u64> {
        if self.size == UNKNOWN_SIZE {
            None
        } else {
            self.data.checked_add(self.size)
        }
    }
}

/// Parses an element header at the start of `b`: Ok(None) when `b` is too short to hold it.
/// Returns (id, size, header length).
pub fn parse_header(b: &[u8]) -> Result<Option<(u32, u64, usize)>> {
    let Some(&first) = b.first() else {
        return Ok(None);
    };
    let id_len = first.leading_zeros() as usize + 1;
    if id_len > 4 {
        return Err(Error::Data);
    }
    if b.len() < id_len + 1 {
        return Ok(None);
    }
    let id = b[..id_len].iter().fold(0u32, |a, &x| (a << 8) | x as u32);
    let s0 = b[id_len];
    if s0 == 0 {
        return Err(Error::Data);
    }
    let size_len = s0.leading_zeros() as usize + 1;
    if b.len() < id_len + size_len {
        return Ok(None);
    }
    let mask = (0xFFu16 >> size_len) as u8;
    let mut v = (s0 & mask) as u64;
    let mut all_ones = s0 & mask == mask;
    for &x in &b[id_len + 1..id_len + size_len] {
        v = (v << 8) | x as u64;
        all_ones &= x == 0xFF;
    }
    Ok(Some((
        id,
        if all_ones { UNKNOWN_SIZE } else { v },
        id_len + size_len,
    )))
}

/// Reads an element header at the reader's position. Ok(None) at the end of the source (also for a header cut
/// off by the end).
pub fn read_header(r: &mut Reader) -> Result<Option<Header>> {
    let start = r.pos();
    let b = r.peek(12)?;
    match parse_header(b)? {
        Some((id, size, len)) => {
            r.skip(len as u64)?;
            let data = start + len as u64;
            if size != UNKNOWN_SIZE && data.checked_add(size).is_none() {
                return Err(Error::Data);
            }
            Ok(Some(Header { id, data, size }))
        }
        None => Ok(None),
    }
}

pub fn uint(b: &[u8]) -> u64 {
    b.iter().take(8).fold(0u64, |a, &x| (a << 8) | x as u64)
}

pub fn sint(b: &[u8]) -> i64 {
    if b.is_empty() {
        return 0;
    }
    let n = b.len().min(8);
    let u = uint(&b[..n]);
    let bits = 8 * n as u32;
    if bits == 64 {
        u as i64
    } else {
        ((u << (64 - bits)) as i64) >> (64 - bits)
    }
}

pub fn float(b: &[u8]) -> f64 {
    match b.len() {
        4 => f32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64,
        8 => f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
        _ => 0.0,
    }
}

/// String up to the first NUL, lossy UTF-8.
pub fn string(b: &[u8]) -> String {
    let end = b.iter().position(|&x| x == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// Unsigned varint (lacing sizes, block track number): (value, length).
pub fn vint(b: &[u8]) -> Option<(u64, usize)> {
    let first = *b.first()?;
    if first == 0 {
        return None;
    }
    let len = first.leading_zeros() as usize + 1;
    if b.len() < len {
        return None;
    }
    let mut v = (first as u64) & (0xFF >> len);
    for &x in &b[1..len] {
        v = (v << 8) | x as u64;
    }
    Some((v, len))
}

/// Signed varint of EBML lacing (value minus 2^(7n-1)-1).
pub fn svint(b: &[u8]) -> Option<(i64, usize)> {
    let (v, len) = vint(b)?;
    let bias = (1i64 << (7 * len - 1)) - 1;
    Some((v as i64 - bias, len))
}

/// Children of a master element held in memory: (id, data). Malformed or overrunning children end the
/// iteration with an error item.
pub struct Children<'a> {
    b: &'a [u8],
    pos: usize,
    failed: bool,
}

pub fn children(b: &[u8]) -> Children<'_> {
    Children {
        b,
        pos: 0,
        failed: false,
    }
}

impl<'a> Iterator for Children<'a> {
    type Item = Result<(u32, &'a [u8])>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.pos >= self.b.len() {
            return None;
        }
        let rest = &self.b[self.pos..];
        let r = match parse_header(rest) {
            Ok(Some((id, size, len)))
                if size != UNKNOWN_SIZE && size <= (rest.len() - len) as u64 =>
            {
                let size = size as usize;
                self.pos += len + size;
                Ok((id, &rest[len..len + size]))
            }
            Ok(_) => Err(Error::Data),
            Err(e) => Err(e),
        };
        if r.is_err() {
            self.failed = true;
        }
        Some(r)
    }
}
