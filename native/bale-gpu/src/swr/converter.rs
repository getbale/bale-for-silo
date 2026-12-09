//! Audio sample-format conversion, channel rematrixing (swr's default matrix) and rate conversion
//! (rubato `Fft`), streaming per frame.

use super::layout::{BL, BR, FC, LFE, SL, SR, STEREO};
use super::matrix;
use rubato::audioadapter_buffers::direct::SequentialSliceOfVecs;
use rubato::{Fft, FixedSync, Indexing, Resampler, WindowFunction};

/// Maximum FFT input or output chunk size allowed per context (keeps per-context memory well under
/// 1 MiB for 8 ch 192 kHz, and rejects pathological coprime rate ratios).
const MAX_FFT_CHUNK: usize = 16_384;

/// L1-resident block size for same-rate float conversion.
const BLOCK: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fmt {
    U8,
    S16,
    S32,
    F32,
    F64,
}

impl Fmt {
    pub fn bytes(self) -> usize {
        match self {
            Fmt::U8 => 1,
            Fmt::S16 => 2,
            Fmt::S32 | Fmt::F32 => 4,
            Fmt::F64 => 8,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub in_fmt: Fmt,
    pub in_planar: bool,
    pub in_channels: usize,
    pub in_mask: u64,
    pub in_rate: u32,
    pub out_fmt: Fmt,
    pub out_mask: u64,
    pub out_rate: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Unsupported,
}

/// Computes the FFT input block size for `in_rate -> out_rate`: targets ~1024 output frames per
/// block, and keeps the input block size EVEN (rubato's `Fft` centres its filter at
/// `fft_size_in / 2`, so an odd input block shifts output by half an input sample).
/// Returns `None` if the required block exceeds [`MAX_FFT_CHUNK`].
pub fn auto_fft_chunk(in_rate: u32, out_rate: u32) -> Option<usize> {
    let ir = in_rate as u64;
    let or = out_rate as u64;
    if ir == 0 || or == 0 {
        return None;
    }
    let (mut a, mut b) = (ir, or);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let min_in = ir / a;
    let step = if min_in % 2 == 1 {
        min_in.checked_mul(2)?
    } else {
        min_in
    };
    let target_in = 1024u64.checked_mul(ir)?.div_ceil(or);
    let n = target_in.div_ceil(step).checked_mul(step)?;
    let out_chunk = n.checked_mul(or)? / ir;
    if n == 0 || n > MAX_FFT_CHUNK as u64 || out_chunk == 0 || out_chunk > MAX_FFT_CHUNK as u64 {
        return None;
    }
    Some(n as usize)
}

/// Which arithmetic swr would use internally (`swr_init`'s `int_sample_fmt` choice).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Internal {
    S16,
    S32,
    Flt,
}

pub struct Converter {
    p: Params,
    out_channels: usize,
    internal: Internal,
    /// Rows: out channel -> list of `(in_channel, float_coeff, q15_coeff)`.
    rows: Vec<Vec<(usize, f32, i32)>>,
    identity: bool,
    native: Vec<i32>,
    rs: Option<Rs>,
}

struct Rs {
    r: Fft<f32>,
    chunk_in: usize,
    chunk_out: usize,
    /// Planar input FIFO (`in_channels` x `chunk_in`).
    fifo: Vec<Vec<f32>>,
    fill: usize,
    /// Planar resampler output (`in_channels` x `output_frames_max`) and pending slice.
    out: Vec<Vec<f32>>,
    out_pos: usize,
    out_len: usize,
    /// Output frames still to drop at the start (resampler delay).
    trim: usize,
    delay: usize,
    total_in: u64,
    total_out: u64,
}

#[inline]
fn lrintf(x: f32) -> i64 {
    x.round_ties_even() as i64
}

impl Converter {
    pub fn new(p: Params) -> Result<Converter, Error> {
        if p.in_channels == 0 || p.in_channels > 8 {
            return Err(Error::Unsupported);
        }
        if p.in_mask.count_ones() as usize != p.in_channels {
            return Err(Error::Unsupported);
        }
        let out_channels = p.out_mask.count_ones() as usize;
        if out_channels == 0 || out_channels > 8 {
            return Err(Error::Unsupported);
        }
        if !(8000..=384_000).contains(&p.in_rate) || !(8000..=384_000).contains(&p.out_rate) {
            return Err(Error::Unsupported);
        }
        if matches!(p.out_fmt, Fmt::U8 | Fmt::F64) {
            return Err(Error::Unsupported);
        }
        let resample = p.in_rate != p.out_rate;
        if resample && p.out_fmt != Fmt::F32 {
            return Err(Error::Unsupported);
        }
        let rematrix = p.in_mask != p.out_mask;
        let internal = if (p.in_fmt.bytes() <= 2 && p.out_fmt.bytes() <= 2 && !resample)
            || p.in_fmt.bytes() + p.out_fmt.bytes() <= 3
        {
            Internal::S16
        } else if p.in_fmt == Fmt::S32 && p.out_fmt == Fmt::S32 && !rematrix && !resample {
            Internal::S32
        } else {
            Internal::Flt
        };
        // swr normalizes the matrix to a maximum row gain of 1 when the output or internal
        // format is integer, and leaves it as built for float output.
        let normalize = p.out_fmt != Fmt::F32 || internal != Internal::Flt;
        let m = matrix::build(p.in_mask, p.out_mask, normalize).ok_or(Error::Unsupported)?;
        let q15 = matrix::q15_rows(&m);
        let native: Vec<i32> = q15.concat();
        let rows: Vec<Vec<(usize, f32, i32)>> = (0..out_channels)
            .map(|o| {
                (0..p.in_channels)
                    .filter(|&i| m[o][i] != 0.0)
                    .map(|i| {
                        (
                            i,
                            m[o][i] as f32,
                            (m[o][i] as f32 * 32768.0).round_ties_even() as i32,
                        )
                    })
                    .collect()
            })
            .collect();
        let identity = !rematrix;
        let rs = if resample {
            let chunk = auto_fft_chunk(p.in_rate, p.out_rate).ok_or(Error::Unsupported)?;
            let ch = p.in_channels;
            let r = Fft::<f32>::new_custom(
                p.in_rate as usize,
                p.out_rate as usize,
                chunk,
                1,
                ch,
                WindowFunction::BlackmanHarris2,
                FixedSync::Input,
            )
            .map_err(|_| Error::Unsupported)?;
            let chunk_in = r.input_frames_next();
            let omax = r.output_frames_max();
            let delay = r.output_delay();
            let chunk_out = (chunk_in as u64 * p.out_rate as u64 / p.in_rate as u64) as usize;
            Some(Rs {
                r,
                chunk_in,
                chunk_out,
                fifo: vec![vec![0.0; chunk_in]; ch],
                fill: 0,
                out: vec![vec![0.0; omax]; ch],
                out_pos: 0,
                out_len: 0,
                trim: delay,
                delay,
                total_in: 0,
                total_out: 0,
            })
        } else {
            None
        };
        Ok(Converter {
            p,
            out_channels,
            internal,
            rows,
            identity,
            native,
            rs,
        })
    }

    pub fn in_channels(&self) -> usize {
        self.p.in_channels
    }

    pub fn in_planar(&self) -> bool {
        self.p.in_planar
    }

    pub fn in_sample_bytes(&self) -> usize {
        self.p.in_fmt.bytes()
    }

    pub fn out_bytes_per_frame(&self) -> usize {
        self.out_channels * self.p.out_fmt.bytes()
    }

    /// Output frames held inside that later converts or flush will write.
    pub fn buffered_out_frames(&self) -> u64 {
        match &self.rs {
            None => 0,
            Some(r) => {
                let expect = (r.total_in as u128 * self.p.out_rate as u128)
                    .div_ceil(self.p.in_rate as u128) as u64;
                expect.saturating_sub(r.total_out)
            }
        }
    }

    /// Upper bound of output frames a call to `convert` with `in_frames` can produce.
    pub fn out_frames_max(&self, in_frames: u32) -> u32 {
        match &self.rs {
            None => in_frames,
            Some(r) => {
                let total_in = (r.fill as u64).saturating_add(in_frames as u64);
                let chunks = (total_in / (r.chunk_in as u64)).saturating_add(1);
                let pending = (r.out_len - r.out_pos) as u64;
                let max_frames = chunks
                    .saturating_mul(r.out[0].len() as u64)
                    .saturating_add(pending);
                max_frames.min(u32::MAX as u64) as u32
            }
        }
    }

    pub fn reset(&mut self) {
        if let Some(r) = &mut self.rs {
            r.r.reset();
            r.fill = 0;
            r.out_pos = 0;
            r.out_len = 0;
            r.trim = r.delay;
            r.total_in = 0;
            r.total_out = 0;
        }
    }

    /// Converts `frames` input frames into `output` (room for `out_capacity` frames).
    /// Returns `Ok(frames_written)` or `Err(())` if `out_capacity` is too small.
    pub fn convert(
        &mut self,
        input: &[&[u8]],
        frames: usize,
        output: &mut [u8],
        out_capacity: usize,
    ) -> Result<usize, ()> {
        if frames == 0 {
            return Ok(0);
        }
        if self.rs.is_none() {
            if out_capacity < frames {
                return Err(());
            }
            self.convert_same_rate(input, frames, output);
            return Ok(frames);
        }

        // Check output capacity before mutating resampler state.
        {
            let rs = self.rs.as_ref().ok_or(())?;
            let chunks = rs.fill.saturating_add(frames) / rs.chunk_in;
            let produced_total = chunks.saturating_mul(rs.chunk_out);
            let exact_out = produced_total.saturating_sub(rs.trim);
            let pending = rs.out_len - rs.out_pos;
            if out_capacity < pending.saturating_add(exact_out) {
                return Err(());
            }
        }

        let fb = self.out_bytes_per_frame();
        let mut written = self.drain_pending(output, out_capacity);
        let mut done = 0;
        while done < frames {
            let n = {
                let rs = self.rs.as_mut().ok_or(())?;
                let n = (frames - done).min(rs.chunk_in - rs.fill);
                for (c, fifo_ch) in rs.fifo.iter_mut().enumerate().take(self.p.in_channels) {
                    let dst = &mut fifo_ch[rs.fill..rs.fill + n];
                    read_f32(
                        self.p.in_fmt,
                        self.p.in_planar,
                        self.p.in_channels,
                        input,
                        c,
                        done,
                        dst,
                    );
                }
                rs.fill += n;
                rs.total_in += n as u64;
                n
            };
            done += n;
            let ready = self.rs.as_ref().is_some_and(|rs| rs.fill == rs.chunk_in);
            if ready {
                written += self.run_full_chunk(&mut output[written * fb..]);
            }
        }
        Ok(written)
    }

    /// Emits remaining output at end of stream (may be called repeatedly until it returns 0).
    /// Total output over a stream equals `ceil(total_in * out_rate / in_rate)`.
    pub fn flush(&mut self, output: &mut [u8], out_capacity: usize) -> usize {
        if self.rs.is_none() || out_capacity == 0 {
            return 0;
        }
        let fb = self.out_bytes_per_frame();
        let mut written = 0;
        while written < out_capacity {
            let drained = self.drain_pending(&mut output[written * fb..], out_capacity - written);
            written += drained;
            if written >= out_capacity {
                break;
            }
            let (fill, limit) = {
                let Some(rs) = self.rs.as_ref() else {
                    break;
                };
                let target = (rs.total_in as u128 * self.p.out_rate as u128)
                    .div_ceil(self.p.in_rate as u128) as u64;
                if rs.total_out >= target {
                    break;
                }
                (rs.fill, (target - rs.total_out) as usize)
            };
            if !self.run_partial_chunk_into_pending(fill, limit) {
                break;
            }
        }
        written
    }

    fn drain_pending(&mut self, output: &mut [u8], out_capacity: usize) -> usize {
        let Some(rs) = self.rs.as_mut() else {
            return 0;
        };
        let avail = rs.out_len.saturating_sub(rs.out_pos);
        if avail == 0 || out_capacity == 0 {
            return 0;
        }
        let n = avail.min(out_capacity);
        let oc = self.out_channels;
        write_mixed(
            &self.rows,
            self.identity,
            &rs.out,
            rs.out_pos,
            n,
            Fmt::F32,
            oc,
            &mut output[..n * oc * 4],
        );
        rs.out_pos += n;
        rs.total_out += n as u64;
        n
    }

    /// Resamples a full FIFO chunk and writes directly to `output`.
    fn run_full_chunk(&mut self, output: &mut [u8]) -> usize {
        let ch = self.p.in_channels;
        let Some(rs) = self.rs.as_mut() else {
            return 0;
        };
        let Ok(inp) = SequentialSliceOfVecs::new(&rs.fifo, ch, rs.chunk_in) else {
            return 0;
        };
        let olen = rs.out[0].len();
        let Ok(mut outp) = SequentialSliceOfVecs::new_mut(&mut rs.out, ch, olen) else {
            return 0;
        };
        let Ok((_, produced)) = rs.r.process_into_buffer(&inp, &mut outp, None) else {
            return 0;
        };
        rs.fill = 0;
        let skip = rs.trim.min(produced);
        rs.trim -= skip;
        let count = produced - skip;
        rs.total_out += count as u64;
        if count > 0 {
            let oc = self.out_channels;
            write_mixed(
                &self.rows,
                self.identity,
                &rs.out,
                skip,
                count,
                Fmt::F32,
                oc,
                &mut output[..count * oc * 4],
            );
        }
        count
    }

    /// Resamples a partial flush chunk into `rs.out[out_pos..out_len]`. Returns `false` if no
    /// progress can be made.
    fn run_partial_chunk_into_pending(&mut self, fill: usize, limit: usize) -> bool {
        let ch = self.p.in_channels;
        let Some(rs) = self.rs.as_mut() else {
            return false;
        };
        let idx = Indexing::new().partial_len(fill);
        let Ok(inp) = SequentialSliceOfVecs::new(&rs.fifo, ch, rs.chunk_in) else {
            return false;
        };
        let olen = rs.out[0].len();
        let Ok(mut outp) = SequentialSliceOfVecs::new_mut(&mut rs.out, ch, olen) else {
            return false;
        };
        let Ok((_, produced)) = rs.r.process_into_buffer(&inp, &mut outp, Some(&idx)) else {
            return false;
        };
        rs.fill = 0;
        if produced == 0 {
            return false;
        }
        let skip = rs.trim.min(produced);
        rs.trim -= skip;
        let count = (produced - skip).min(limit);
        rs.out_pos = skip;
        rs.out_len = skip + count;
        true
    }

    /// swr's S16P rematrix (`rematrix.c` + `rematrix_template.c`), with one deliberate difference
    /// per the C ABI contract: integer output clips to `[-32768, 32767]` instead of wrapping around.
    fn s16_rematrix(&self, input: &[&[u8]], frames: usize, output: &mut [u8]) {
        let p = &self.p;
        let oc = self.out_channels;
        let ni = p.in_channels;
        let s16 = |i: usize, f: usize| -> i64 {
            let r = read_raw(p.in_fmt, p.in_planar, ni, input, i, f);
            if p.in_fmt == Fmt::U8 {
                (r - 0x80) << 8
            } else {
                r
            }
        };
        let put = |output: &mut [u8], f: usize, o: usize, v: i64| {
            let at = (f * oc + o) * 2;
            let clamped = v.clamp(-32768, 32767) as i16;
            output[at..at + 2].copy_from_slice(&clamped.to_le_bytes());
        };
        if self.identity {
            for f in 0..frames {
                for o in 0..oc {
                    put(output, f, o, s16(o, f));
                }
            }
            return;
        }
        let n = &self.native;
        let r = |x: i64| ((x + 16384) >> 15).clamp(-32768, 32767);
        let six = p.out_mask == STEREO
            && (p.in_mask == STEREO | FC | LFE | SL | SR
                || p.in_mask == STEREO | FC | LFE | BL | BR);
        let eight = p.out_mask == STEREO && p.in_mask == STEREO | FC | LFE | BL | BR | SL | SR;
        if six || eight {
            let k = ni;
            for f in 0..frames {
                let x = |i| s16(i, f);
                let t = x(2) * n[2] as i64 + x(3) * n[3] as i64;
                let (mut a, mut b) = (
                    t + x(0) * n[0] as i64 + x(4) * n[4] as i64,
                    t + x(1) * n[k + 1] as i64 + x(5) * n[k + 5] as i64,
                );
                if eight {
                    a += x(6) * n[6] as i64;
                    b += x(7) * n[k + 7] as i64;
                }
                put(output, f, 0, r(a));
                put(output, f, 1, r(b));
            }
            return;
        }
        for (o, row) in self.rows.iter().enumerate() {
            for f in 0..frames {
                let v = match row.len() {
                    0 => 0,
                    1 if row[0].1 == 1.0 => s16(row[0].0, f),
                    1 => r(s16(row[0].0, f) * n[o * ni + row[0].0] as i64),
                    2 => r(s16(row[0].0, f) * n[o * ni + row[0].0] as i64
                        + s16(row[1].0, f) * n[o * ni + row[1].0] as i64),
                    _ => {
                        let mut acc: i64 = 0;
                        for &(i, _, q) in row {
                            acc += s16(i, f) * q as i64;
                        }
                        r(acc)
                    }
                };
                put(output, f, o, v);
            }
        }
    }

    /// One pass: read, rematrix, convert, interleave. Mirrors swr's arithmetic per internal format.
    fn convert_same_rate(&self, input: &[&[u8]], frames: usize, output: &mut [u8]) {
        let p = &self.p;
        let oc = self.out_channels;
        let ob = p.out_fmt.bytes();
        match self.internal {
            Internal::S32 => {
                if !p.in_planar {
                    let bytes = frames * oc * 4;
                    output[..bytes].copy_from_slice(&input[0][..bytes]);
                } else {
                    for f in 0..frames {
                        for (c, plane) in input.iter().enumerate().take(oc) {
                            let at = (f * oc + c) * 4;
                            output[at..at + 4].copy_from_slice(&plane[f * 4..f * 4 + 4]);
                        }
                    }
                }
            }
            Internal::S16 => self.s16_rematrix(input, frames, output),
            Internal::Flt => {
                let mut scratch = [[0.0f32; BLOCK]; 8];
                let fb = oc * ob;
                let mut f0 = 0;
                while f0 < frames {
                    let n = BLOCK.min(frames - f0);
                    for (c, plane) in scratch.iter_mut().enumerate().take(p.in_channels) {
                        read_f32(
                            p.in_fmt,
                            p.in_planar,
                            p.in_channels,
                            input,
                            c,
                            f0,
                            &mut plane[..n],
                        );
                    }
                    let out = &mut output[f0 * fb..(f0 + n) * fb];
                    write_mixed(
                        &self.rows,
                        self.identity,
                        &scratch,
                        0,
                        n,
                        p.out_fmt,
                        oc,
                        out,
                    );
                    f0 += n;
                }
            }
        }
    }
}

/// Mix planar f32 `src[..][off..off+n]` through `rows` into interleaved `out` (swr's order of
/// float operations: 1.0 rows copy, single rows multiply, others accumulate from 0 in input order).
#[allow(clippy::too_many_arguments)]
fn write_mixed<S: AsRef<[f32]>>(
    rows: &[Vec<(usize, f32, i32)>],
    identity: bool,
    src: &[S],
    off: usize,
    n: usize,
    fmt: Fmt,
    oc: usize,
    out: &mut [u8],
) {
    let ob = fmt.bytes();
    for (o, row) in rows.iter().enumerate() {
        let mut tmp = [0.0f32; BLOCK];
        let mut k0 = 0;
        while k0 < n {
            let m = BLOCK.min(n - k0);
            let t = &mut tmp[..m];
            if identity {
                t.copy_from_slice(&src[o].as_ref()[off + k0..off + k0 + m]);
            } else if row.is_empty() {
                t.fill(0.0);
            } else if row.len() == 1 && row[0].1 == 1.0 {
                t.copy_from_slice(&src[row[0].0].as_ref()[off + k0..off + k0 + m]);
            } else if row.len() == 1 {
                let (i, c, _) = row[0];
                for (d, x) in t.iter_mut().zip(&src[i].as_ref()[off + k0..]) {
                    *d = x * c;
                }
            } else {
                t.fill(0.0);
                for &(i, c, _) in row {
                    for (d, x) in t.iter_mut().zip(&src[i].as_ref()[off + k0..]) {
                        *d += x * c;
                    }
                }
            }
            let base = &mut out[k0 * oc * ob..(k0 + m) * oc * ob];
            match fmt {
                Fmt::F32 => {
                    for (fr, v) in base.chunks_exact_mut(oc * 4).zip(t.iter()) {
                        fr[o * 4..o * 4 + 4].copy_from_slice(&v.to_le_bytes());
                    }
                }
                Fmt::S16 => {
                    for (fr, v) in base.chunks_exact_mut(oc * 2).zip(t.iter()) {
                        let s = lrintf(v * 32768.0).clamp(-32768, 32767) as i16;
                        fr[o * 2..o * 2 + 2].copy_from_slice(&s.to_le_bytes());
                    }
                }
                Fmt::S32 => {
                    for (fr, v) in base.chunks_exact_mut(oc * 4).zip(t.iter()) {
                        let x = lrintf(v * 2_147_483_648.0).clamp(i32::MIN as i64, i32::MAX as i64)
                            as i32;
                        fr[o * 4..o * 4 + 4].copy_from_slice(&x.to_le_bytes());
                    }
                }
                Fmt::U8 | Fmt::F64 => {}
            }
            k0 += m;
        }
    }
}

#[inline]
fn sample_bytes<'a>(
    fmt: Fmt,
    planar: bool,
    ch: usize,
    input: &'a [&'a [u8]],
    c: usize,
    f: usize,
) -> &'a [u8] {
    let b = fmt.bytes();
    if planar {
        &input[c][f * b..f * b + b]
    } else {
        let at = (f * ch + c) * b;
        &input[0][at..at + b]
    }
}

/// Raw integer value (u8 unsigned, s16/s32 signed).
#[inline]
fn read_raw(fmt: Fmt, planar: bool, ch: usize, input: &[&[u8]], c: usize, f: usize) -> i64 {
    let s = sample_bytes(fmt, planar, ch, input, c, f);
    match fmt {
        Fmt::U8 => s[0] as i64,
        Fmt::S16 => i16::from_le_bytes([s[0], s[1]]) as i64,
        Fmt::S32 => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as i64,
        Fmt::F32 | Fmt::F64 => 0,
    }
}

/// swr's conversions to float (`audioconvert.c`), format dispatch outside the loop.
#[inline]
fn read_f32(
    fmt: Fmt,
    planar: bool,
    ch: usize,
    input: &[&[u8]],
    c: usize,
    f0: usize,
    dst: &mut [f32],
) {
    let b = fmt.bytes();
    let (buf, stride, start) = if planar {
        (input[c], b, f0 * b)
    } else {
        (input[0], ch * b, (f0 * ch + c) * b)
    };
    let src = &buf[start..];
    macro_rules! conv {
        ($n:expr, $e:expr) => {
            for (d, s) in dst.iter_mut().zip(src.chunks(stride)) {
                if let Ok(arr) = s[..$n].try_into() {
                    *d = $e(arr);
                }
            }
        };
    }
    match fmt {
        Fmt::U8 => conv!(1, |s: [u8; 1]| (s[0] as i32 - 0x80) as f32 * (1.0 / 128.0)),
        Fmt::S16 => conv!(2, |s| i16::from_le_bytes(s) as f32 * (1.0 / 32768.0)),
        Fmt::S32 => conv!(4, |s| i32::from_le_bytes(s) as f32
            * (1.0 / 2_147_483_648.0)),
        Fmt::F32 => conv!(4, f32::from_le_bytes),
        Fmt::F64 => conv!(8, |s| f64::from_le_bytes(s) as f32),
    }
}
