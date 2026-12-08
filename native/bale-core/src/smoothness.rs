//! Playback smoothness meter (owner, 2026-11-22): renderer drops plus frames lost while the clock
//! waits for data.
//!
//! Ported from `src/Bale.Core/Playback/PlaybackSmoothnessMeter.cs` (docs/rust-port.md, slice 15).

use std::collections::VecDeque;

use crate::dotnet::{dotnet_max, dotnet_min};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum SmoothnessEvent {
    Play = 0,
    Playing = 1,
    Waiting = 2,
    BufferingStarted = 3,
    BufferingEnded = 4,
    Pause = 5,
    Seeking = 6,
    Seeked = 7,
    Ended = 8,
}

impl SmoothnessEvent {
    pub fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Play),
            1 => Some(Self::Playing),
            2 => Some(Self::Waiting),
            3 => Some(Self::BufferingStarted),
            4 => Some(Self::BufferingEnded),
            5 => Some(Self::Pause),
            6 => Some(Self::Seeking),
            7 => Some(Self::Seeked),
            8 => Some(Self::Ended),
            _ => None,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NativePlaybackStall {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub network: u8,
    pub _pad: [u8; 7],
}

impl NativePlaybackStall {
    fn duration_seconds(self) -> f64 {
        self.end_seconds - self.start_seconds
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NativeSmoothnessSnapshot {
    pub dropped_frames: u64,
    pub missed_frames: f64,
    pub missed_percent: f64,
    pub stalls: i64,
    pub stalled_seconds: f64,
    pub longest_stall_seconds: f64,
    pub recent_stalls: i64,
    pub recent_stalled_seconds: f64,
    pub network_stalls: i64,
    pub network_stalled_seconds: f64,
    pub wall_seconds: f64,
    pub media_seconds: f64,
    pub active_seconds: f64,
    pub has_missed_frames: u8,
    pub has_missed_percent: u8,
    pub _pad: [u8; 6],
}

#[derive(Debug, Default)]
pub struct SmoothnessMeter {
    recent: VecDeque<NativePlaybackStall>,
    started: bool,
    paused: bool,
    seeking: bool,
    ready: bool,
    waiting: bool,
    ended: bool,
    time: f64,
    active: f64,
    stalled: f64,
    longest: f64,
    stall_start: f64,
    network_seconds: f64,
    stalls: i64,
    network_stalls: i64,
    network: bool,
    last_dropped: Option<u64>,
    dropped: u64,
    position: Option<f64>,
    media: f64,
    wall_start: Option<f64>,
}

impl SmoothnessMeter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_mount(&mut self, seconds: f64) -> Option<NativePlaybackStall> {
        self.advance(seconds);
        let closed = self.close_stall();
        self.started = false;
        self.paused = false;
        self.seeking = false;
        self.ready = false;
        self.ended = false;
        self.position = None;
        self.last_dropped = None;
        closed
    }

    pub fn observe(
        &mut self,
        kind: SmoothnessEvent,
        seconds: f64,
        network: bool,
    ) -> Option<NativePlaybackStall> {
        if self.ended {
            return None;
        }
        self.advance(seconds);
        match kind {
            SmoothnessEvent::Play => {
                self.paused = false;
                None
            }
            SmoothnessEvent::Playing => {
                if self.paused || self.seeking {
                    return None;
                }
                let closed = self.close_stall();
                if self.wall_start.is_none() {
                    self.wall_start = Some(self.time);
                }
                self.started = true;
                self.ready = true;
                closed
            }
            SmoothnessEvent::Waiting | SmoothnessEvent::BufferingStarted => {
                if !self.started || !self.ready || self.paused || self.seeking {
                    return None;
                }
                if !self.waiting {
                    self.waiting = true;
                    self.stall_start = self.time;
                    self.network = network;
                    self.stalls += 1;
                } else {
                    self.network |= network;
                }
                None
            }
            SmoothnessEvent::BufferingEnded => {
                self.network |= self.waiting && network;
                self.close_stall()
            }
            SmoothnessEvent::Pause => {
                let closed = self.close_stall();
                self.paused = true;
                self.ready = false;
                closed
            }
            SmoothnessEvent::Seeking => {
                let closed = self.close_stall();
                self.seeking = true;
                self.ready = false;
                self.position = None;
                closed
            }
            SmoothnessEvent::Seeked => {
                self.seeking = false;
                self.position = None;
                // A subsequent Playing is the end of seek preroll, not Seeked alone.
                None
            }
            SmoothnessEvent::Ended => {
                let closed = self.close_stall();
                self.ended = true;
                closed
            }
        }
    }

    pub fn observe_dropped(&mut self, dropped: u64) {
        if self.ended {
            return;
        }
        if self.started && !self.paused && !self.seeking {
            let delta = match self.last_dropped {
                Some(previous) if dropped >= previous => dropped - previous,
                _ => dropped,
            };
            self.dropped = self.dropped.wrapping_add(delta);
        }
        self.last_dropped = Some(dropped);
    }

    pub fn observe_position(&mut self, position: f64) {
        if self.ended || !position.is_finite() {
            return;
        }
        if self.started
            && !self.paused
            && !self.seeking
            && let Some(previous) = self.position
        {
            self.media += dotnet_max(0.0, position - previous);
        }
        self.position = if self.seeking { None } else { Some(position) };
    }

    pub fn note_network_wait(&mut self, network: bool) {
        self.network |= self.waiting && network;
    }

    pub fn read(
        &mut self,
        seconds: f64,
        frames_per_second: Option<f64>,
    ) -> NativeSmoothnessSnapshot {
        let now = if self.ended {
            self.time
        } else {
            dotnet_max(
                self.time,
                if seconds.is_finite() {
                    seconds
                } else {
                    self.time
                },
            )
        };
        self.prune(now);
        let elapsed = now - self.time;
        let active = self.active + if self.counting() { elapsed } else { 0.0 };
        let current_stall = if self.waiting {
            now - self.stall_start
        } else {
            0.0
        };
        let stalled = self.stalled + if self.waiting { elapsed } else { 0.0 };

        let mut recent_count: i64 = 0;
        let mut recent_seconds: f64 = 0.0;
        for stall in &self.recent {
            if stall.start_seconds >= now - 10.0 {
                recent_count += 1;
            }
            recent_seconds += dotnet_max(
                0.0,
                stall.end_seconds - dotnet_max(stall.start_seconds, now - 10.0),
            );
        }
        if self.waiting {
            if self.stall_start >= now - 10.0 {
                recent_count += 1;
            }
            recent_seconds += dotnet_min(10.0, current_stall);
        }

        let fps = frames_per_second.filter(|&v| v > 0.0 && v.is_finite());
        let missed = fps.map(|rate| self.dropped as f64 + stalled * rate);
        let expected = fps.map(|rate| rate * active);
        let missed_percent = match (missed, expected) {
            (Some(m), Some(e)) if e > 0.0 => Some((m / e * 100.0).clamp(0.0, 100.0)),
            (Some(_), _) => Some(0.0),
            _ => None,
        };

        let active_network = self.waiting && self.network;
        NativeSmoothnessSnapshot {
            dropped_frames: self.dropped,
            missed_frames: missed.unwrap_or(0.0),
            missed_percent: missed_percent.unwrap_or(0.0),
            stalls: self.stalls,
            stalled_seconds: stalled,
            longest_stall_seconds: dotnet_max(self.longest, current_stall),
            recent_stalls: recent_count,
            recent_stalled_seconds: recent_seconds,
            network_stalls: self.network_stalls + i64::from(active_network),
            network_stalled_seconds: self.network_seconds
                + if active_network { current_stall } else { 0.0 },
            wall_seconds: self.wall_start.map_or(0.0, |start| now - start),
            media_seconds: self.media,
            active_seconds: active,
            has_missed_frames: u8::from(missed.is_some()),
            has_missed_percent: u8::from(missed_percent.is_some()),
            _pad: [0; 6],
        }
    }

    fn counting(&self) -> bool {
        self.started && self.ready && !self.paused && !self.seeking && !self.ended
    }

    fn advance(&mut self, seconds: f64) {
        if !seconds.is_finite() {
            return;
        }
        let now = dotnet_max(self.time, seconds);
        let elapsed = now - self.time;
        if self.counting() {
            self.active += elapsed;
        }
        if self.waiting {
            self.stalled += elapsed;
        }
        self.time = now;
        self.prune(now);
    }

    fn close_stall(&mut self) -> Option<NativePlaybackStall> {
        if !self.waiting {
            return None;
        }
        let stall = NativePlaybackStall {
            start_seconds: self.stall_start,
            end_seconds: self.time,
            network: u8::from(self.network),
            _pad: [0; 7],
        };
        self.waiting = false;
        let duration = stall.duration_seconds();
        self.longest = dotnet_max(self.longest, duration);
        if self.network {
            self.network_stalls += 1;
            self.network_seconds += duration;
        }
        self.recent.push_back(stall);
        Some(stall)
    }

    fn prune(&mut self, now: f64) {
        while let Some(front) = self.recent.front() {
            if front.end_seconds <= now - 10.0 {
                self.recent.pop_front();
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struct_sizes_match_layout() {
        assert_eq!(std::mem::size_of::<NativePlaybackStall>(), 24);
        assert_eq!(std::mem::size_of::<NativeSmoothnessSnapshot>(), 112);
    }

    #[test]
    fn basic_stall_and_drop_accounting() {
        let mut meter = SmoothnessMeter::new();
        assert!(
            meter
                .observe(SmoothnessEvent::Playing, 0.0, false)
                .is_none()
        );
        meter.observe_dropped(0);
        assert!(meter.observe(SmoothnessEvent::Waiting, 1.0, true).is_none());
        let closed = meter.observe(SmoothnessEvent::Playing, 1.5, false).unwrap();
        assert_eq!(closed.start_seconds, 1.0);
        assert_eq!(closed.end_seconds, 1.5);
        assert_eq!(closed.network, 1);

        meter.observe_dropped(4);
        let snap = meter.read(2.0, Some(60.0));
        assert_eq!(snap.stalls, 1);
        assert_eq!(snap.network_stalls, 1);
        assert_eq!(snap.dropped_frames, 4);
        assert_eq!(snap.has_missed_frames, 1);
        assert!((snap.missed_frames - 34.0).abs() < 1e-9);
    }
}
