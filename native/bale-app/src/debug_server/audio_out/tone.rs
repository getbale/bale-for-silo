//! The tone that `audio-out-test` plays, and how it is fed to the output.

use std::f64::consts::PI;

use super::abi::{CLOSED, Format};

pub const SAMPLE_RATE: u32 = 48_000;
/// -18 dBFS: heard well on a TV, and not loud.
const AMPLITUDE: f64 = 0.125;
const FULL_24: f64 = 8_388_607.0;
const BYTES_PER_SAMPLE: usize = 4;
/// 10 ms.
const CHUNK_FRAMES: usize = 480;

/// ksmedia.h's speakers for 2, 6 (5.1 with back speakers) or 8 (7.1 with side speakers) channels.
pub fn mask(channels: u32) -> u32 {
    match channels {
        2 => 0x3,
        6 => 0x3F,
        _ => 0x63F,
    }
}

/// 24 bits in the upper three bytes of 32. With 8 channels it is the one exclusive format that the console took.
pub fn format(channels: u32) -> Format {
    Format {
        channels,
        sample_rate: SAMPLE_RATE,
        container_bits: 32,
        valid_bits: 24,
        channel_mask: mask(channels),
        ..Format::default()
    }
}

/// A frame's time in 100 ns.
fn pts(frame: u64) -> i64 {
    (frame * 10_000_000 / u64::from(SAMPLE_RATE)) as i64
}

/// Whole frames, the first of which is this one of the tone's: on the left and the right front speaker alone. The phase comes from
/// the frame's number, so that chunks join without a click.
fn fill(samples: &mut [i32], first: u64, hz: u32, channels: usize) {
    for (frame, at) in samples.chunks_exact_mut(channels).zip(first..) {
        // A whole frequency repeats each second, which keeps the phase exact for hours.
        let part = (at % u64::from(SAMPLE_RATE)) as f64;
        let phase = 2.0 * PI * f64::from(hz) * part / f64::from(SAMPLE_RATE);
        let value = (phase.sin() * AMPLITUDE * FULL_24).round_ties_even() as i32;
        frame.fill(0);
        frame[..2].fill(value << 8);
    }
}

/// Feeds in chunks with the time of their first frame, as much as the output takes. Once it is full the caller comes again some
/// milliseconds later, and what is left of a chunk goes with the time of the first frame that wasn't taken.
pub struct Feeder {
    hz: u32,
    channels: usize,
    chunk: Vec<i32>,
    /// The number of the chunk's first frame.
    first: u64,
    taken: usize,
    pub frames: u64,
    pub full_answers: u32,
    pub is_closed: bool,
}

impl Feeder {
    pub fn new(hz: u32, channels: u32) -> Self {
        let channels = channels as usize;
        Self {
            hz,
            channels,
            chunk: vec![0; CHUNK_FRAMES * channels],
            first: 0,
            taken: CHUNK_FRAMES,
            frames: 0,
            full_answers: 0,
            is_closed: false,
        }
    }

    /// Until the output is full or closed. `write` gets bytes with their time, and answers how many it took. How many frames went.
    pub fn feed(&mut self, mut write: impl FnMut(&[u8], i64) -> u32) -> u64 {
        let before = self.frames;
        while !self.is_closed {
            if self.taken == CHUNK_FRAMES {
                fill(&mut self.chunk, self.first, self.hz, self.channels);
                self.taken = 0;
            }
            let rest = &self.chunk[self.taken * self.channels..];
            let bytes: Vec<u8> = rest
                .iter()
                .flat_map(|sample| sample.to_le_bytes())
                .collect();
            let answer = write(&bytes, pts(self.first + self.taken as u64));
            if answer == CLOSED {
                self.is_closed = true;
                break;
            }
            // Less than a frame counts as full.
            let frames = (answer as usize).min(bytes.len()) / (self.channels * BYTES_PER_SAMPLE);
            if frames == 0 {
                self.full_answers += 1;
                break;
            }
            self.taken += frames;
            self.frames += frames as u64;
            if self.taken == CHUNK_FRAMES {
                self.first += CHUNK_FRAMES as u64;
            }
        }
        self.frames - before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_console_takes_the_format() {
        let expected = Format {
            kind: 0,
            channels: 8,
            sample_rate: 48_000,
            container_bits: 32,
            valid_bits: 24,
            channel_mask: 0x63F,
            ..Format::default()
        };
        assert_eq!(format(8), expected);
        let of = |channels| (format(channels).channels, format(channels).channel_mask);
        assert_eq!([of(6), of(2)], [(6, 0x3F), (2, 0x3)]);
    }

    #[test]
    fn the_tone_is_in_front_and_minus_18_dbfs() {
        let mut samples = vec![1; 48_000 * 8];
        fill(&mut samples, 0, 1_000, 8);
        let mut peak = 0;
        for frame in samples.chunks(8) {
            assert_eq!(frame[0], frame[1]);
            assert_eq!(frame[2..], [0; 6]);
            assert_eq!(frame[0] & 0xFF, 0);
            peak = peak.max((frame[0] >> 8).abs());
        }
        assert_eq!(peak, (0.125_f64 * 8_388_607.0).round() as i32);
        // A quarter of the wave.
        assert_eq!(samples[12 * 8] >> 8, peak);
        assert_eq!(samples[0], 0);
    }

    #[test]
    fn chunks_join() {
        let filled = |first, frames: usize, channels| {
            let mut samples = vec![0; frames * channels];
            fill(&mut samples, first, 440, channels);
            samples
        };
        let whole = filled(47_520, 960, 8);
        let parts = [filled(47_520, 480, 8), filled(48_000, 480, 8)];
        assert_eq!(whole, parts.concat());
        let stereo = filled(47_520, 960, 2);
        for (wide, narrow) in whole.chunks(8).zip(stereo.chunks(2)) {
            assert_eq!(wide[..2], *narrow);
        }
        assert_eq!([0, 480, 48_000].map(pts), [0, 100_000, 10_000_000]);
    }

    #[test]
    fn a_full_output_gets_the_rest_later() {
        let mut feeder = Feeder::new(440, 8);
        let feed = |feeder: &mut Feeder, mut room: usize| {
            let mut calls = Vec::new();
            let fed = feeder.feed(|bytes, pts| {
                calls.push((bytes.len() / 32, pts));
                let frames = room.min(bytes.len() / 32);
                room -= frames;
                (frames * 32) as u32
            });
            (fed, calls)
        };
        let calls = vec![(480, 0), (480, 100_000), (480, 200_000), (440, 208_333)];
        assert_eq!(feed(&mut feeder, 1_000), (1_000, calls));
        assert_eq!(feeder.full_answers, 1);
        let calls = vec![(440, 208_333), (480, 300_000)];
        assert_eq!(feed(&mut feeder, 440), (440, calls));
        assert_eq!((feeder.frames, feeder.is_closed), (1_440, false));
    }

    #[test]
    fn a_closed_output_gets_nothing_more() {
        let mut feeder = Feeder::new(440, 8);
        let mut calls = 0;
        let mut closes = |bytes: &[u8], _| {
            calls += 1;
            if calls == 1 {
                bytes.len() as u32
            } else {
                CLOSED
            }
        };
        assert_eq!(feeder.feed(&mut closes), 480);
        assert!(feeder.is_closed);
        assert_eq!(feeder.feed(&mut closes), 0);
        assert_eq!(calls, 2);
        // Less than a frame is no reason to go on.
        let mut feeder = Feeder::new(440, 8);
        assert_eq!(feeder.feed(|_, _| 31), 0);
        assert_eq!(feeder.full_answers, 1);
    }
}
