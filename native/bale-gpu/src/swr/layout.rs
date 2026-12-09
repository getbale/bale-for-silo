//! FFmpeg native channel masks (`AV_CH_*` / WAVEFORMATEXTENSIBLE bit positions).

pub const FL: u64 = 0x1;
pub const FR: u64 = 0x2;
pub const FC: u64 = 0x4;
pub const LFE: u64 = 0x8;
pub const BL: u64 = 0x10;
pub const BR: u64 = 0x20;
pub const FLC: u64 = 0x40;
pub const FRC: u64 = 0x80;
pub const BC: u64 = 0x100;
pub const SL: u64 = 0x200;
pub const SR: u64 = 0x400;
pub const STEREO: u64 = FL | FR;

/// `(ffmpeg_name, mask)` for the standard layouts Bale sees.
#[cfg(test)]
pub const LAYOUTS: &[(&str, u64)] = &[
    ("mono", FC),
    ("stereo", STEREO),
    ("2.1", STEREO | LFE),
    ("3.0", STEREO | FC),
    ("quad", STEREO | BL | BR),
    ("5.0", STEREO | FC | BL | BR),
    ("5.0(side)", STEREO | FC | SL | SR),
    ("5.1", STEREO | FC | LFE | BL | BR),
    ("5.1(side)", STEREO | FC | LFE | SL | SR),
    ("6.1", STEREO | FC | LFE | BC | SL | SR),
    ("7.1", STEREO | FC | LFE | BL | BR | SL | SR),
];

#[cfg(test)]
pub fn by_name(name: &str) -> Option<u64> {
    LAYOUTS.iter().find(|l| l.0 == name).map(|l| l.1)
}
