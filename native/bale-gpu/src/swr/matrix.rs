//! Port of FFmpeg `libswresample/rematrix.c` (`swr_build_matrix2` and Q15 row quantization)
//! for the channels FL FR FC LFE BL BR FLC FRC BC SL SR, with default center/surround mix -3 dB
//! and LFE mix 0. FFmpeg's `libswresample` is distributed under LGPL-2.1-or-later.

use super::layout::{BC, BL, BR, FC, FL, FLC, FR, FRC, LFE, SL, SR, STEREO};
use std::f64::consts::FRAC_1_SQRT_2 as S;

/// Returns `matrix[out_idx][in_idx]` in layout order, or `None` for unsupported channels.
pub fn build(inm: u64, outm: u64, normalize: bool) -> Option<Vec<Vec<f64>>> {
    const KNOWN: u64 = FL | FR | FC | LFE | BL | BR | FLC | FRC | BC | SL | SR;
    if inm & !KNOWN != 0 || outm & !KNOWN != 0 {
        return None;
    }
    let (center_mix, surround_mix, lfe_mix) = (S, S, 0.0);
    let mut m = [[0.0f64; 64]; 64];
    let b = |x: u64| x.trailing_zeros() as usize;
    for (i, row) in m.iter_mut().enumerate() {
        if inm & outm & (1u64 << i) != 0 {
            row[i] = 1.0;
        }
    }
    let un = inm & !outm;
    let (fl, fr, fc, lfe, bl, br, flc, frc, bc, sl, sr) = (
        b(FL),
        b(FR),
        b(FC),
        b(LFE),
        b(BL),
        b(BR),
        b(FLC),
        b(FRC),
        b(BC),
        b(SL),
        b(SR),
    );
    if un & FC != 0 {
        if outm & STEREO == STEREO {
            let g = if inm & STEREO != 0 { center_mix } else { S };
            m[fl][fc] += g;
            m[fr][fc] += g;
        } else {
            return None;
        }
    }
    if un & STEREO != 0 {
        if outm & FC != 0 {
            m[fc][fl] += S;
            m[fc][fr] += S;
            if inm & FC != 0 {
                m[fc][fc] = center_mix * 2f64.sqrt();
            }
        } else {
            return None;
        }
    }
    if un & BC != 0 {
        if outm & BL != 0 {
            m[bl][bc] += S;
            m[br][bc] += S;
        } else if outm & SL != 0 {
            m[sl][bc] += S;
            m[sr][bc] += S;
        } else if outm & FL != 0 {
            m[fl][bc] += surround_mix * S;
            m[fr][bc] += surround_mix * S;
        } else if outm & FC != 0 {
            m[fc][bc] += surround_mix * S;
        } else {
            return None;
        }
    }
    if un & BL != 0 {
        if outm & BC != 0 {
            m[bc][bl] += S;
            m[bc][br] += S;
        } else if outm & SL != 0 {
            let g = if inm & SL != 0 { S } else { 1.0 };
            m[sl][bl] += g;
            m[sr][br] += g;
        } else if outm & FL != 0 {
            m[fl][bl] += surround_mix;
            m[fr][br] += surround_mix;
        } else if outm & FC != 0 {
            m[fc][bl] += surround_mix * S;
            m[fc][br] += surround_mix * S;
        } else {
            return None;
        }
    }
    if un & SL != 0 {
        if outm & BL != 0 {
            let g = if inm & BL != 0 { S } else { 1.0 };
            m[bl][sl] += g;
            m[br][sr] += g;
        } else if outm & BC != 0 {
            m[bc][sl] += S;
            m[bc][sr] += S;
        } else if outm & FL != 0 {
            m[fl][sl] += surround_mix;
            m[fr][sr] += surround_mix;
        } else if outm & FC != 0 {
            m[fc][sl] += surround_mix * S;
            m[fc][sr] += surround_mix * S;
        } else {
            return None;
        }
    }
    if un & FLC != 0 {
        if outm & FL != 0 {
            m[fl][flc] += 1.0;
            m[fr][frc] += 1.0;
        } else if outm & FC != 0 {
            m[fc][flc] += S;
            m[fc][frc] += S;
        } else {
            return None;
        }
    }
    if un & LFE != 0 {
        if outm & FC != 0 {
            m[fc][lfe] += lfe_mix;
        } else if outm & FL != 0 {
            m[fl][lfe] += lfe_mix * S;
            m[fr][lfe] += lfe_mix * S;
        }
    }
    // Compact to layout order; normalize by the largest row sum (maxval 1 for integer paths).
    let outs: Vec<usize> = (0..64).filter(|i| (outm >> i) & 1 == 1).collect();
    let ins: Vec<usize> = (0..64).filter(|i| (inm >> i) & 1 == 1).collect();
    let mut r: Vec<Vec<f64>> = outs
        .iter()
        .map(|&o| ins.iter().map(|&i| m[o][i]).collect())
        .collect();
    if normalize {
        let maxc = r
            .iter()
            .map(|row| row.iter().map(|x| x.abs()).sum::<f64>())
            .fold(0.0, f64::max);
        if maxc > 1.0 {
            r.iter_mut().flatten().for_each(|x| *x /= maxc);
        }
    }
    Some(r)
}

/// swr's S16 native matrix: Q15 with error diffusion along each row (`rematrix.c`).
pub fn q15_rows(m: &[Vec<f64>]) -> Vec<Vec<i32>> {
    m.iter()
        .map(|row| {
            let mut rem = 0.0f64;
            row.iter()
                .map(|&c| {
                    let target = c * 32768.0 + rem;
                    let v = (target as f32).round_ties_even() as i32;
                    rem += target - v as f64;
                    v
                })
                .collect()
        })
        .collect()
}
