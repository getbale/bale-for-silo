//! IO shared by every container: the caller's positional source, a buffered reader over it, the caller's packet
//! allocator, the limits and the counters.
//!
//! The reader keeps one header buffer of `read_chunk` bytes. Element headers and small payloads are served from
//! it; payloads of half the buffer or more are read straight into packet memory. On a forward-only source the
//! reader never asks for an offset below the end of its last read: a request that would need one fails with
//! [`Error::Seek`] instead. A forward gap (skipped payload) is passed to the source as a higher offset; skipping is
//! the source's job (the ABI says so), so a skipped payload costs no allocation here.

use std::ffi::c_void;
use std::ptr::NonNull;

/// Zeroed bytes after every packet's data (libavcodec's AV_INPUT_BUFFER_PADDING_SIZE).
pub const PADDING: usize = 64;

/// Errors of the demux layer; [`Error::code`] gives the ABI result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Bad argument (handle, index, struct size).
    Arg,
    /// Malformed data.
    Data,
    /// The source's read failed.
    Io,
    /// A valid feature this ABI does not handle (encryption, unknown compression).
    Unsupported,
    /// The allocator returned NULL.
    NoMem,
    /// A size above a configured limit.
    Limit,
    /// The operation needs a backward read on a forward-only source.
    Seek,
    /// The caller's abort callback said stop.
    Aborted,
    /// End of data. Internal: read_packet reports it as EOF, open as Data.
    Eof,
}

impl Error {
    /// The ABI result code (`BALE_DEMUX_E_*`; Eof maps to `BALE_DEMUX_EOF`).
    pub fn code(self) -> i32 {
        match self {
            Error::Arg => -1,
            Error::Data => -2,
            Error::Io => -3,
            Error::Unsupported => -4,
            Error::NoMem => -5,
            Error::Limit => -6,
            Error::Seek => -7,
            Error::Aborted => -8,
            Error::Eof => 1,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// A positional byte source (the ABI's `BaleDemuxIo`).
pub trait Source {
    /// Fills `buf` from absolute `offset`; returns the bytes read: `buf.len()`, or fewer only at the end of the
    /// source; 0 at or past the end. On a forward-only source `offset` is never below the end of the previous
    /// read; a forward gap is the source's to skip.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize>;
    /// Total size, None when unknown.
    fn size(&self) -> Option<u64>;
    /// False for a forward-only source.
    fn seekable(&self) -> bool;
    /// True when the caller wants the current operation to stop (checked before every read).
    fn aborted(&mut self) -> bool {
        false
    }
}

/// Packet memory from the caller: at least `len + PADDING` writable bytes, and the caller's token for them.
#[derive(Debug)]
pub struct Mem {
    pub ptr: NonNull<u8>,
    /// Payload bytes (the padding follows).
    pub len: usize,
    pub token: *mut c_void,
}

impl Mem {
    /// The payload and its padding.
    pub fn buf_mut(&mut self) -> &mut [u8] {
        // SAFETY: the allocator contract gives len + PADDING writable bytes at ptr, owned by this Mem.
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len + PADDING) }
    }
    /// The payload.
    pub fn data(&self) -> &[u8] {
        // SAFETY: as above, and the payload was written before any read.
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }
}

/// The caller's packet allocator (the ABI's `BaleDemuxAlloc`). Memory handed out in a packet belongs to the
/// caller; `release` is called only for memory never handed out.
pub trait PacketAlloc {
    /// `len + PADDING` bytes, or None.
    fn alloc(&mut self, len: usize) -> Option<Mem>;
    fn release(&mut self, mem: Mem);
}

/// Bounds for malformed input (none of them is preallocated).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_packet_bytes: usize,
    /// All header elements read at open together (Tracks, Info, Chapters, SeekHead, CodecPrivate).
    pub max_header_bytes: usize,
    pub max_index_entries: usize,
    pub read_chunk: usize,
    /// Read the seek index at open.
    pub eager_index: bool,
    /// Read ahead for the timings as far as FFmpeg does, also for what only a comparison with it needs
    /// (`BALE_DEMUX_CFG_WHOLE_PROBE`).
    pub whole_probe: bool,
    /// Matroska without Cues: bytes a seek walks block headers past the scanned cluster looking for the
    /// keyframes around the target (not configurable through the ABI).
    pub max_key_walk_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_packet_bytes: 32 << 20,
            max_header_bytes: 16 << 20,
            max_index_entries: 1 << 20,
            read_chunk: 64 << 10,
            eager_index: false,
            whole_probe: false,
            max_key_walk_bytes: 64 << 20,
        }
    }
}

/// Fixed counters (`BaleDemuxStats`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub resyncs: u32,
    pub read_calls: u64,
    pub read_bytes: u64,
    pub direct_bytes: u64,
    pub seeks: u64,
    pub dropped: u64,
}

/// Buffered reader over a [`Source`]. Positions are absolute byte offsets.
pub struct Reader {
    src: Box<dyn Source>,
    buf: Vec<u8>,
    buf_start: u64,
    buf_len: usize,
    pos: u64,
    /// End of the last read_at (the forward-only floor).
    last_end: u64,
    any_read: bool,
    pub stats: Stats,
}

impl Reader {
    pub fn new(src: Box<dyn Source>, chunk: usize) -> Self {
        Self {
            src,
            buf: vec![0; chunk],
            buf_start: 0,
            buf_len: 0,
            pos: 0,
            last_end: 0,
            any_read: false,
            stats: Stats::default(),
        }
    }

    pub fn pos(&self) -> u64 {
        self.pos
    }
    pub fn size(&self) -> Option<u64> {
        self.src.size()
    }
    pub fn seekable(&self) -> bool {
        self.src.seekable()
    }
    pub fn chunk(&self) -> usize {
        self.buf.len()
    }

    /// True when `pos` can be read without going below the forward-only floor.
    pub fn can_reach(&self, pos: u64) -> bool {
        self.src.seekable() || pos >= self.last_end || self.in_buf(pos)
    }

    /// `pos` when reachable, else the first reachable byte after it: the buffer start when pos lies before a
    /// buffered range, else the end of what was read (forward-only sources only).
    pub fn nearest_reachable(&self, pos: u64) -> u64 {
        if self.can_reach(pos) {
            pos
        } else if self.buf_len > 0 && pos < self.buf_start + self.buf_len as u64 {
            self.buf_start.max(pos)
        } else {
            self.last_end
        }
    }

    fn in_buf(&self, pos: u64) -> bool {
        pos >= self.buf_start && pos < self.buf_start + self.buf_len as u64
    }

    /// Moves the read position. Forward-only: refuses a position that would need a backward read.
    pub fn seek(&mut self, pos: u64) -> Result<()> {
        if !self.can_reach(pos) {
            return Err(Error::Seek);
        }
        self.pos = pos;
        Ok(())
    }

    /// Skips `n` bytes (no read; a forward gap for the source).
    pub fn skip(&mut self, n: u64) -> Result<()> {
        self.pos = self.pos.checked_add(n).ok_or(Error::Data)?;
        Ok(())
    }

    fn raw_read(&mut self, offset: u64, dst: &mut [u8], direct: bool) -> Result<usize> {
        if !self.src.seekable() && self.any_read && offset < self.last_end {
            return Err(Error::Seek);
        }
        if self.src.aborted() {
            return Err(Error::Aborted);
        }
        self.stats.read_calls += 1;
        if self.any_read && offset != self.last_end {
            self.stats.seeks += 1;
        }
        let n = self.src.read_at(offset, dst)?;
        let n = n.min(dst.len());
        self.any_read = true;
        self.stats.read_bytes += n as u64;
        if direct {
            self.stats.direct_bytes += n as u64;
        }
        self.last_end = offset + n as u64;
        Ok(n)
    }

    /// Makes at least `need` (<= chunk) bytes at pos available; fewer only at the end of the source.
    fn fill(&mut self, need: usize) -> Result<usize> {
        let need = need.min(self.buf.len());
        if self.in_buf(self.pos) {
            let off = (self.pos - self.buf_start) as usize;
            let avail = self.buf_len - off;
            if avail >= need {
                return Ok(avail);
            }
            // Keep the tail, read more after it (always forward: the tail ends at last_end or before).
            self.buf.copy_within(off..self.buf_len, 0);
            self.buf_start = self.pos;
            self.buf_len = avail;
        } else {
            if !self.can_reach(self.pos) {
                return Err(Error::Seek);
            }
            self.buf_start = self.pos;
            self.buf_len = 0;
        }
        while self.buf_len < need {
            let at = self.buf_start + self.buf_len as u64;
            let mut tmp = std::mem::take(&mut self.buf);
            let r = self.raw_read(at, &mut tmp[self.buf_len..], false);
            self.buf = tmp;
            let n = r?;
            if n == 0 {
                break;
            }
            self.buf_len += n;
        }
        Ok(self.buf_len)
    }

    /// Up to `n` (<= chunk) bytes at pos without consuming them; fewer only at the end of the source.
    pub fn peek(&mut self, n: usize) -> Result<&[u8]> {
        let avail = self.fill(n)?;
        let off = (self.pos - self.buf_start) as usize;
        Ok(&self.buf[off..off + avail.min(n)])
    }

    /// Every buffered byte from pos on, at least `n` (<= chunk); fewer only at the end of the source.
    pub fn peek_buffered(&mut self, n: usize) -> Result<&[u8]> {
        let avail = self.fill(n)?;
        let off = (self.pos - self.buf_start) as usize;
        Ok(&self.buf[off..off + avail])
    }

    /// Reads exactly `dst.len()` bytes at pos; Eof if the source ends first.
    pub fn read_exact(&mut self, dst: &mut [u8]) -> Result<()> {
        let mut done = 0;
        if self.in_buf(self.pos) {
            let off = (self.pos - self.buf_start) as usize;
            let take = (self.buf_len - off).min(dst.len());
            dst[..take].copy_from_slice(&self.buf[off..off + take]);
            done = take;
            self.pos += take as u64;
        }
        let rest = dst.len() - done;
        if rest == 0 {
            return Ok(());
        }
        if rest >= self.buf.len() / 2 {
            // Large payload: straight into the destination (one copy per byte). The buffer (all before pos
            // now) is dropped, so buffered bytes always end where the source was last read: a forward-only
            // source can then refill from any buffered position without reading backwards.
            self.buf_len = 0;
            while done < dst.len() {
                let pos = self.pos;
                let n = self.raw_read(pos, &mut dst[done..], true)?;
                if n == 0 {
                    return Err(Error::Eof);
                }
                done += n;
                self.pos += n as u64;
            }
            return Ok(());
        }
        let avail = self.fill(rest)?;
        if avail < rest {
            return Err(Error::Eof);
        }
        let off = (self.pos - self.buf_start) as usize;
        dst[done..].copy_from_slice(&self.buf[off..off + rest]);
        self.pos += rest as u64;
        Ok(())
    }

    /// Reads `n` bytes into a new Vec (headers only; callers bound n).
    pub fn read_vec(&mut self, n: usize) -> Result<Vec<u8>> {
        let mut v = vec![0; n];
        self.read_exact(&mut v)?;
        Ok(v)
    }

    /// Reads at an absolute offset without moving pos or the buffer (attachments). Seekable sources only;
    /// a forward-only source is served only from the buffer.
    pub fn read_detached(&mut self, offset: u64, dst: &mut [u8]) -> Result<usize> {
        if self.in_buf(offset) && offset + dst.len() as u64 <= self.buf_start + self.buf_len as u64
        {
            let off = (offset - self.buf_start) as usize;
            dst.copy_from_slice(&self.buf[off..off + dst.len()]);
            return Ok(dst.len());
        }
        if !self.src.seekable() {
            return Err(Error::Seek);
        }
        let mut done = 0;
        while done < dst.len() {
            let n = self.raw_read(offset + done as u64, &mut dst[done..], true)?;
            if n == 0 {
                break;
            }
            done += n;
        }
        Ok(done)
    }

    /// Positional read for a demuxer that buffers on its own (MPEG-TS): served from the header buffer where it
    /// holds the bytes, the rest from the source. Never below the forward-only floor ([`Error::Seek`]); fewer
    /// bytes only at the end of the source. Does not move pos or the buffer.
    pub fn read_through(&mut self, offset: u64, dst: &mut [u8]) -> Result<usize> {
        let mut done = 0;
        if self.in_buf(offset) {
            let off = (offset - self.buf_start) as usize;
            let take = (self.buf_len - off).min(dst.len());
            dst[..take].copy_from_slice(&self.buf[off..off + take]);
            done = take;
        }
        while done < dst.len() {
            let n = self.raw_read(offset + done as u64, &mut dst[done..], false)?;
            if n == 0 {
                break;
            }
            done += n;
        }
        Ok(done)
    }

    /// Drops the buffered bytes (after an IO error: they may be partial).
    pub fn drop_buffer(&mut self) {
        self.buf_len = 0;
    }
}
