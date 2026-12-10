//! Buffered positional reads over a [`Source`]: the transport-packet loop peeks one 188/192-byte
//! unit at a time out of a 64 KiB buffer (one `read_at` per 64 KiB on a straight read; 16 KiB while
//! a seek bisects, so a probe does not pull a whole buffer it does not need).

use super::{Error, Source, Stats};

pub const READ_BUFFER: usize = 64 * 1024;
pub const SEEK_CHUNK: usize = 16 * 1024;

pub struct Reader<S> {
    pub src: S,
    buf: Vec<u8>,
    buf_start: u64,
    buf_len: usize,
    pos: u64,
    last_end: u64,
    /// Largest single read.
    pub chunk: usize,
    pub stats: Stats,
}

impl<S: Source> Reader<S> {
    pub fn new(src: S) -> Self {
        Self {
            src,
            buf: vec![0; READ_BUFFER],
            buf_start: 0,
            buf_len: 0,
            pos: 0,
            last_end: 0,
            chunk: READ_BUFFER,
            stats: Stats::default(),
        }
    }

    pub fn size(&self) -> Option<u64> {
        self.src.size()
    }

    pub fn seekable(&self) -> bool {
        self.src.seekable()
    }

    /// Moves the read position. A forward-only source cannot go below what the buffer holds.
    pub fn seek(&mut self, pos: u64) -> Result<(), Error> {
        if !self.src.seekable() && pos < self.buf_start {
            return Err(Error::Seek);
        }
        self.pos = pos;
        Ok(())
    }

    fn raw_read(&mut self, offset: u64, from: usize, to: usize) -> Result<usize, Error> {
        if !self.src.seekable() && offset < self.last_end {
            return Err(Error::Seek);
        }
        self.stats.read_calls += 1;
        if offset != self.last_end {
            self.stats.seeks += 1;
        }
        let n = self
            .src
            .read_at(offset, &mut self.buf[from..to])
            .map_err(Error::Io)?
            .min(to - from);
        self.stats.read_bytes += n as u64;
        self.last_end = offset + n as u64;
        Ok(n)
    }

    /// Makes at least `need` bytes at the position available (fewer only at the end of data).
    fn fill(&mut self, need: usize) -> Result<usize, Error> {
        let end = self.buf_start + self.buf_len as u64;
        if self.pos >= self.buf_start && self.pos < end {
            let off = (self.pos - self.buf_start) as usize;
            let avail = self.buf_len - off;
            if avail >= need {
                return Ok(avail);
            }
            // Keep the tail, read more after it.
            self.buf.copy_within(off..self.buf_len, 0);
            self.buf_start = self.pos;
            self.buf_len = avail;
        } else {
            self.buf_start = self.pos;
            self.buf_len = 0;
        }
        while self.buf_len < need {
            let at = self.buf_start + self.buf_len as u64;
            let want = (need - self.buf_len)
                .max(self.chunk)
                .min(self.buf.len() - self.buf_len);
            let n = self.raw_read(at, self.buf_len, self.buf_len + want)?;
            if n == 0 {
                break;
            }
            self.buf_len += n;
        }
        Ok(self.buf_len)
    }

    /// Up to `n` bytes (n <= READ_BUFFER) at the position; fewer only at the end of data.
    pub fn peek(&mut self, n: usize) -> Result<&[u8], Error> {
        let avail = self.fill(n)?;
        let off = (self.pos - self.buf_start) as usize;
        Ok(&self.buf[off..off + avail.min(n)])
    }
}
