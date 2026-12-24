// SPDX-License-Identifier: BSD-2-Clause
//! The tables of the stage's compute pass (shaders/tonemap_blocks_cs.hlsl): ported from rav1g's display
//! pass (crates/rav1g/src/host/display_pass.rs, v0.9.0-alpha.10).
//!
//! Most of a PQ pixel's arithmetic is powers: the EOTF of three channels and the BT.2390 curve of the
//! brightest. Both are functions of one signal, so the CPU evaluates them here once per source peak and
//! SDR white, in f64, and the shader interpolates: a cubic per interval (Hermite, from the function's
//! values and one-sided derivatives at the interval's ends), 16 bytes. They hold cpu.rs's functions to a
//! millionth, which is finer than cpu.rs's own f32 powers and is needed: an out-of-gamut colour's BT.709
//! channels cancel to almost nothing before the 1/2.4 power.
//!
//! What differs from rav1g, whose curve and constants are its own:
//! - The curve is cpu.rs's, with the f32 constants the stage gives its shaders ([`cpu::curve_constants`]).
//!   Their rounding lets the curve reach its clamp at SDR white slightly before the source peak, so a
//!   node lies where it does.
//! - Fewer entries: 254 for PQ and 129 for HLG (rav1g: 354), so that each of a group's 256 threads copies
//!   at most one into group memory.
//! - Near black. rav1g's gain is proportional to a pixel's brightest channel below 1e-6 nits, so its
//!   shader computes that channel below the PQ signal 4e-4 instead of interpolating it. cpu.rs's gain is
//!   the constant 1 / target up to the curve's knee, so there is nothing to compute as long as the knee
//!   lies above that signal. A curve with a lower knee (an SDR white far below what a TV has) gets no
//!   table, and the pixel passes draw it.
use super::cpu;

/// The EOTF's intervals: 32 of 1/1024 up to the signal 1/32, 124 of 1/128 above.
pub const EOTF_N: usize = 156;
const EOTF_FINE: usize = 32;
/// The gain's intervals: over the signal for PQ, over log2 of the nits for HLG.
pub const GAIN_PQ: usize = 96;
pub const GAIN_HLG: usize = 128;
/// The gain's intervals above the clip per unit of its argument (a PQ signal; an octave of nits); those
/// between the knee and the clip get the rest.
const ABOVE_CLIP_PQ: f64 = 100.0;
const ABOVE_CLIP_HLG: f64 = 10.0;
/// rav1g's `PQ_EXACT_BELOW`: the least knee a table is made for, as a PQ signal.
const NEAR_BLACK: f64 = 4e-4;
/// Where HLG's light ends: the OOTF gives a full signal 1000 nits, up to the last f32 bits.
const HLG_END_NITS: f64 = 1000.2;

/// An interval's cubic a + t (b + t (c + t d)), for t = 0..1 across it.
pub type Cubic = [f32; 4];

/// Where the gain at `x` is in its table, as the shader computes it:
/// `low[2] sat((x - low[0]) low[1]) + high[2] sat((x - high[0]) high[1])`. The first run of intervals goes
/// from the knee to the clip, the second from there to the end; below the knee is entry 0's start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub low: [f32; 3],
    pub high: [f32; 3],
}

/// The tables of one mode, source peak and SDR white.
#[derive(Clone, Debug)]
pub struct Tables {
    /// PQ: the EOTF's, then the gain's. HLG: the gain's alone. Each ends with one constant entry, the
    /// value at its end.
    pub entries: Vec<Cubic>,
    pub gain: Place,
}

// ST 2084's constants. cpu.rs's f32 literals round to exactly these.
const M1: f64 = 2610.0 / 16384.0;
const M2: f64 = 2523.0 / 32.0;
const C1: f64 = 3424.0 / 4096.0;
const C2: f64 = 2413.0 / 128.0;
const C3: f64 = 2392.0 / 128.0;

/// [`cpu::pq_eotf`] in f64. Not clamped at 1, so that a node which f32 rounding puts just past the end
/// still has its function's slope.
fn pq_to_nits(signal: f64) -> f64 {
    let p = signal.max(0.0).powf(1.0 / M2);
    ((p - C1).max(0.0) / (C2 - C3 * p)).powf(1.0 / M1) * 10000.0
}

/// [`cpu::pq_encode`] in f64, as unclamped.
fn nits_to_pq(nits: f64) -> f64 {
    let p = (nits.max(0.0) / 10000.0).powf(M1);
    ((C1 + C2 * p) / (1.0 + C3 * p)).powf(M2)
}

/// [`cpu::bt2390_scale`] in f64, with the f32 constants of [`cpu::curve_constants`].
#[derive(Clone, Copy, Debug)]
struct Curve {
    peak: f64,
    knee: f64,
    per_rest: f64,
    target: f64,
}

impl Curve {
    fn new(constants: [f32; 4]) -> Self {
        let [peak, knee, per_rest, target] = constants.map(f64::from);
        Self {
            peak,
            knee,
            per_rest,
            target,
        }
    }

    /// A source peak above the target: the curve bends from its knee on. Else it only clamps at the peak.
    fn bends(self) -> bool {
        self.knee < 1.0
    }

    /// The display light of a signal from the knee to the peak, before the clamp at 1.
    fn light(self, signal: f64) -> f64 {
        let t = (signal / self.peak - self.knee) * self.per_rest;
        let t2 = t * t;
        let t3 = t2 * t;
        let mapped = (2.0 * t3 - 3.0 * t2 + 1.0) * self.knee
            + (t3 - 2.0 * t2 + t) * (1.0 - self.knee)
            + (-2.0 * t3 + 3.0 * t2) * (0.5 * (self.knee + 1.0));
        pq_to_nits(mapped * self.peak) / self.target
    }

    /// The signal from which on the light is constant, and that light: where the curve reaches 1, or the
    /// source peak's signal.
    fn clip(self) -> (f64, f64) {
        if !self.bends() {
            return (self.peak, (pq_to_nits(self.peak) / self.target).min(1.0));
        }
        let end = self.light(self.peak);
        if end <= 1.0 {
            return (self.peak, end);
        }
        let (mut below, mut above) = (self.knee * self.peak, self.peak);
        for _ in 0..60 {
            let middle = 0.5 * (below + above);
            if self.light(middle) < 1.0 {
                below = middle;
            } else {
                above = middle;
            }
        }
        (above, 1.0)
    }
}

/// The cubic of `f` on [x0, x1]: second-order differences inside the interval, so a kink at its end
/// doesn't count.
fn cubic(f: &dyn Fn(f64) -> f64, x0: f64, x1: f64) -> Cubic {
    let h = x1 - x0;
    let e = h * 1e-4;
    let (v0, v1) = (f(x0), f(x1));
    let d0 = (-3.0 * v0 + 4.0 * f(x0 + e) - f(x0 + 2.0 * e)) / (2.0 * e) * h;
    let d1 = (3.0 * v1 - 4.0 * f(x1 - e) + f(x1 - 2.0 * e)) / (2.0 * e) * h;
    let c = 3.0 * (v1 - v0) - 2.0 * d0 - d1;
    let d = 2.0 * (v0 - v1) + d0 + d1;
    [v0 as f32, d0 as f32, c as f32, d as f32]
}

fn eotf(entries: &mut Vec<Cubic>) {
    // The shader's place of a signal m: min(1024 m, 128 m + 28), both exact in f32.
    let node = |k: usize| {
        if k < EOTF_FINE {
            k as f64 / 1024.0
        } else {
            (k as f64 - 28.0) / 128.0
        }
    };
    entries.extend((0..EOTF_N).map(|k| cubic(&pq_to_nits, node(k), node(k + 1))));
    entries.push([pq_to_nits(1.0) as f32, 0.0, 0.0, 0.0]);
}

/// The gain's `n` intervals and their end, over PQ's signal or (`hlg`) log2 of the nits.
fn gain(entries: &mut Vec<Cubic>, curve: Curve, n: usize, hlg: bool) -> Place {
    let (end, density) = if hlg {
        (HLG_END_NITS.log2(), ABOVE_CLIP_HLG)
    } else {
        (1.0, ABOVE_CLIP_PQ)
    };
    let argument = |signal: f64| {
        if hlg {
            pq_to_nits(signal).log2()
        } else {
            signal
        }
    };
    let nits = |x: f64| if hlg { x.exp2() } else { pq_to_nits(x) };
    let signal = |x: f64| if hlg { nits_to_pq(x.exp2()) } else { x };

    let (clip, top) = curve.clip();
    let clip_at = argument(clip);
    let knee_at = argument(curve.knee * curve.peak);
    let bends = curve.bends() && knee_at < end;
    let high_start = clip_at.min(end);
    // Without a bend there is one constant interval below the clip, wherever it starts.
    let low_start = if bends { knee_at } else { high_start - 1.0 };
    let above = if high_start < end {
        (((end - high_start) * density).ceil() as usize).clamp(1, n - 1)
    } else {
        0
    };
    let above = if bends { above } else { above.max(n - 1) };
    let below = n - above;

    let (x0, x1) = (low_start as f32, high_start as f32);
    let k1 = (1.0 / (high_start - low_start)) as f32;
    let k2 = if high_start < end {
        (1.0 / (end - high_start)) as f32
    } else {
        0.0
    };
    // The nodes are those of the rounded constants: where the shader's place is a whole number.
    let node =
        |x: f32, k: f32, i: usize, of: usize| f64::from(x) + i as f64 / (of as f64 * f64::from(k));
    let bent = |x: f64| curve.light(signal(x)) / nits(x);
    let clipped = |x: f64| top / nits(x);
    let mut last = 1.0 / curve.target;
    for i in 0..below {
        if bends {
            let (from, to) = (node(x0, k1, i, below), node(x0, k1, i + 1, below));
            entries.push(cubic(&bent, from, to));
            last = bent(to);
        } else {
            entries.push([last as f32, 0.0, 0.0, 0.0]);
        }
    }
    for i in 0..above {
        if k2 > 0.0 {
            let (from, to) = (node(x1, k2, i, above), node(x1, k2, i + 1, above));
            entries.push(cubic(&clipped, from, to));
            last = clipped(to);
        } else {
            entries.push([last as f32, 0.0, 0.0, 0.0]);
        }
    }
    entries.push([last as f32, 0.0, 0.0, 0.0]);
    Place {
        low: [x0, k1, below as f32],
        high: [x1, k2, above as f32],
    }
}

/// Whether there are tables for BT.2390's `constants` ([`cpu::curve_constants`]): not for a curve whose knee is
/// so close to black that none holds it (see the module's notes), nor for one that isn't a number.
pub fn cover([peak, knee, _, target]: [f32; 4]) -> bool {
    f64::from(knee) * f64::from(peak) >= NEAR_BLACK && peak > 0.0 && target > 0.0
}

/// The tables of `mode` (cpu::MODE_PQ or MODE_HLG) for a curve [`cover`] takes; else None.
pub fn tables(mode: u32, constants: [f32; 4]) -> Option<Tables> {
    if mode == cpu::MODE_SDR || !cover(constants) {
        return None;
    }
    let curve = Curve::new(constants);
    let hlg = mode == cpu::MODE_HLG;
    let mut entries = Vec::with_capacity(EOTF_N + 1 + GAIN_HLG + 1);
    if !hlg {
        eotf(&mut entries);
    }
    let n = if hlg { GAIN_HLG } else { GAIN_PQ };
    let gain = gain(&mut entries, curve, n, hlg);
    Some(Tables { entries, gain })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shader's arithmetic, in f32: its places and its cubic.
    fn at(entries: &[Cubic], place: f32) -> f32 {
        let i = place as usize;
        let t = place - place.floor();
        let [a, b, c, d] = entries[i];
        a + t * (b + t * (c + t * d))
    }
    fn eotf_at(tables: &Tables, signal: f32) -> f32 {
        let place = (signal * 1024.0).min(signal * 128.0 + 28.0);
        at(&tables.entries, place.min(EOTF_N as f32))
    }
    fn gain_at(tables: &Tables, first: usize, x: f32) -> f32 {
        let part = |[start, per, count]: [f32; 3]| count * ((x - start) * per).clamp(0.0, 1.0);
        let place = part(tables.gain.low) + part(tables.gain.high);
        at(&tables.entries[first..], place)
    }

    const PEAKS: [f32; 19] = [
        100.0, 101.0, 150.0, 200.0, 203.0, 204.0, 250.0, 400.0, 600.0, 1000.0, 1184.0, 1500.0,
        2000.0, 4000.0, 4057.0, 6000.0, 9500.0, 9999.0, 10000.0,
    ];
    const WHITES: [f32; 12] = [
        48.0, 49.26, 55.0, 60.0, 80.0, 100.0, 120.0, 150.0, 203.0, 250.0, 300.0, 400.0,
    ];

    /// cpu.rs's scale of a signal without the rounding of its operations: with its own constants.
    fn scale(curve: Curve, signal: f64, nits: f64) -> f64 {
        let s = (signal / curve.peak).min(1.0);
        if s < curve.knee {
            1.0 / curve.target
        } else if curve.bends() {
            curve.light(s * curve.peak).clamp(0.0, 1.0) / nits.max(1e-6)
        } else {
            (pq_to_nits(curve.peak) / curve.target).clamp(0.0, 1.0) / nits.max(1e-6)
        }
    }

    /// Relative, or absolute near zero: `floor` is where near zero begins.
    fn off(got: f32, want: f64, floor: f64) -> f64 {
        (f64::from(got) - want).abs() / want.max(floor)
    }

    /// The f64 functions here are cpu.rs's: it stays within the rounding of its own f32 powers of them,
    /// which PQ's exponent of 78.84 makes up to 5.9e-5 of the light (measured here). That is why the tables
    /// are held to the functions and not to cpu.rs's results.
    #[test]
    fn the_functions_are_those_of_the_reference() {
        let mut worst = [0.0f64; 3];
        for n in 0..=100_000u32 {
            let signal = n as f32 / 100_000.0;
            let nits = pq_to_nits(f64::from(signal));
            worst[0] = worst[0].max(off(cpu::pq_eotf(signal), nits, 1e-3));
            let nits = nits as f32;
            worst[1] = worst[1].max(off(cpu::pq_encode(nits), nits_to_pq(f64::from(nits)), 1e-3));
        }
        for peak in PEAKS {
            for white in WHITES {
                let constants = cpu::curve_constants(peak, white, 1);
                let curve = Curve::new(constants);
                // A peak above the target by its rounding alone: cpu.rs's knee is 1, its 1 / (1 - knee)
                // infinite, and a signal at the peak gives no number. The tables take it for a curve
                // that doesn't bend.
                if !constants[2].is_finite() {
                    assert_eq!((peak, white), (100.0, 49.26));
                    continue;
                }
                for n in 1..=2_000u32 {
                    let signal = n as f32 / 2_000.0;
                    let nits = pq_to_nits(f64::from(signal));
                    let light = f64::from(cpu::bt2390_scale(signal, nits as f32, constants)) * nits;
                    let want = scale(curve, f64::from(signal), nits) * nits;
                    worst[2] = worst[2].max((light - want).abs() / want.max(1e-3));
                }
            }
        }
        assert!(
            worst[0] < 1e-4 && worst[1] < 3e-5 && worst[2] < 1e-4,
            "{worst:?}"
        );
    }

    /// The PQ tables, in the shader's f32 arithmetic, against cpu.rs's functions without their rounding:
    /// the EOTF within 1e-6 of the light (below 1 nit within 1e-6 nits), and the gain within 1e-6 of
    /// itself, or for light below 1 % of SDR white within 1e-8 of that white.
    #[test]
    fn pq_tables_hold_the_functions_to_a_millionth() {
        let signals = |from: f32, to: f32, n: u32| {
            (0..=n).map(move |i| from + (to - from) * (i as f32 / n as f32))
        };
        let table = tables(cpu::MODE_PQ, cpu::curve_constants(1000.0, 100.0, 1)).unwrap();
        for signal in signals(0.0, 1.0, 1_000_000).chain(signals(0.0, 0.05, 200_000)) {
            let off = off(eotf_at(&table, signal), pq_to_nits(f64::from(signal)), 1.0);
            assert!(off <= 1e-6, "EOTF at {signal}: {off:e}");
        }
        for peak in PEAKS {
            for white in WHITES {
                let constants = cpu::curve_constants(peak, white, 1);
                let curve = Curve::new(constants);
                let table = tables(cpu::MODE_PQ, constants).unwrap();
                assert_eq!(table.entries.len(), EOTF_N + 1 + GAIN_PQ + 1);
                assert!(table.entries.iter().flatten().all(|v| v.is_finite()));
                let knee = (curve.knee * curve.peak) as f32;
                for signal in signals(0.0, 1.0, 20_000)
                    .chain(signals((knee - 1e-3).max(0.0), constants[0], 20_000))
                    .chain(signals(constants[0], 1.0, 5_000))
                {
                    // Without a knee the gain may step at the peak, and which side one of the two signals
                    // next to it takes is a matter of rounding.
                    if !curve.bends() && (signal - constants[0]).abs() < 2e-7 {
                        continue;
                    }
                    let nits = pq_to_nits(f64::from(signal));
                    let want = scale(curve, f64::from(signal), nits);
                    let got = gain_at(&table, EOTF_N + 1, signal);
                    let off = (f64::from(got) - want).abs() * nits / (want * nits).max(1e-2);
                    assert!(
                        off <= 1e-6,
                        "peak {peak}, white {white}: gain at {signal}: {got} for {want}, {off:e}"
                    );
                }
            }
        }
    }

    /// HLG's gain over log2 of the nits, likewise, from a millionth of a nit to the end of HLG's light.
    #[test]
    fn hlg_tables_hold_the_gain_to_a_millionth() {
        for peak in PEAKS {
            for white in WHITES {
                let constants = cpu::curve_constants(peak, white, 1);
                let curve = Curve::new(constants);
                let table = tables(cpu::MODE_HLG, constants).unwrap();
                assert_eq!(table.entries.len(), GAIN_HLG + 1);
                assert!(table.entries.iter().flatten().all(|v| v.is_finite()));
                let clip = pq_to_nits(curve.peak).log2();
                for n in 0..=40_000 {
                    let x = (-20.0 + (HLG_END_NITS.log2() + 20.0) * f64::from(n) / 40_000.0) as f32;
                    if !curve.bends() && (f64::from(x) - clip).abs() < 2e-6 {
                        continue;
                    }
                    let nits = f64::from(x).exp2();
                    let want = scale(curve, nits_to_pq(nits), nits);
                    let got = gain_at(&table, 0, x);
                    let off = (f64::from(got) - want).abs() * nits / (want * nits).max(1e-2);
                    assert!(
                        off <= 1e-6,
                        "peak {peak}, white {white}: gain at {nits} nits: {got} for {want}, {off:e}"
                    );
                }
            }
        }
    }

    /// A white far below what a TV has puts the knee into black, where the gain follows 1 / nits: no table.
    /// Nor has SDR one, or a curve that isn't a number.
    #[test]
    fn a_knee_in_black_has_no_table() {
        for mode in [cpu::MODE_PQ, cpu::MODE_HLG] {
            let has = |peak, white| tables(mode, cpu::curve_constants(peak, white, 1)).is_some();
            assert!(has(1000.0, 48.0) && has(10_000.0, 48.0) && has(4000.0, 80.0));
            assert!(!has(10_000.0, 40.0) && !has(1000.0, 10.0) && !has(4000.0, 1.0));
            assert!(tables(mode, [f32::NAN; 4]).is_none());
        }
        assert!(tables(cpu::MODE_SDR, cpu::curve_constants(1000.0, 100.0, 1)).is_none());
    }
}
