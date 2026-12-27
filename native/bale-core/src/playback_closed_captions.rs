//! In-band CEA-608 closed caption channel state and selection rules.
//!
//! Ported from `src/Bale.Core/Playback/PlaybackClosedCaptions.cs` (docs/rust-port.md, slice 17).
//! Deliberate deviation (owner, 2026-11-26): Bale offers every channel the stream carries, CC1 to CC4,
//! each once a decoder has seen its caption commands, in channel order. A stream with CC1 alone keeps
//! the one row "CC"; with more, the rows are "CC1" to "CC4".

/// The CC1 row's track index in the player's subtitle lists; CC2..CC4 take -3..-5.
pub const TRACK_INDEX: i32 = -2;

/// CEA-608 caption channels: CC1 and CC2 in field 1, CC3 and CC4 in field 2.
pub const CHANNELS: u32 = 4;

/// The `bale_cc_seen` bits of CC1 to CC4 (bit n-1).
pub const SEEN_CHANNELS: u32 = 0xF;

/// Fixed-layout state for `PlaybackClosedCaptions`, owned by C# and passed by pointer.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosedCaptionsState {
    pub channel: u32,
    pub found: u32,
    pub selected: u8,
    pub _pad: [u8; 3],
}

pub const fn is_channel(channel: u32) -> bool {
    channel >= 1 && channel <= CHANNELS
}

pub const fn seen_bit(channel: u32) -> u32 {
    1u32 << (channel - 1)
}

pub const fn track_index_of(channel: u32) -> Option<i32> {
    if is_channel(channel) {
        Some(TRACK_INDEX - (channel - 1) as i32)
    } else {
        None
    }
}

pub const fn channel_of(track_index: i32) -> Option<u32> {
    if track_index <= TRACK_INDEX && track_index > TRACK_INDEX - CHANNELS as i32 {
        Some((TRACK_INDEX - track_index) as u32 + 1)
    } else {
        None
    }
}

/// Whether a mount gets a caption decoder and token (`bale_cc_sink`): only an FFmpeg source can tap
/// the video's packets, and the fork's tap reads H.264, HEVC and MPEG-2.
pub fn taps(use_ffmpeg: bool, video_codec: &[u8]) -> bool {
    use_ffmpeg && matches!(video_codec, b"h264" | b"hevc" | b"mpeg2video")
}

impl ClosedCaptionsState {
    pub const fn new() -> Self {
        Self {
            channel: 1,
            found: 0,
            selected: 0,
            _pad: [0; 3],
        }
    }

    pub const fn discovered(&self) -> bool {
        self.found != 0
    }

    pub const fn all_found(&self) -> bool {
        self.found == SEEN_CHANNELS
    }

    pub const fn offered(&self) -> bool {
        self.discovered() || self.selected != 0
    }

    pub const fn listed(&self) -> u32 {
        self.found
            | if self.selected != 0 {
                seen_bit(self.channel)
            } else {
                0
            }
    }

    pub const fn offers(&self, channel: u32) -> bool {
        is_channel(channel) && (self.found & seen_bit(channel)) != 0
    }

    /// True when CC<channel> should be titled "CC" (only when CC1 is the sole listed row).
    pub const fn uses_short_title(&self, channel: u32) -> bool {
        channel == 1 && self.listed() == seen_bit(1)
    }

    pub fn observe(&mut self, seen: u32) -> u32 {
        let newly_found = seen & SEEN_CHANNELS & !self.found;
        self.found |= newly_found;
        newly_found
    }

    /// Viewer picks CC<channel>. Returns `Some(needs_off)` or `None` if `channel` is out of range.
    pub fn pick(&mut self, channel: u32, server_subtitle_shows: bool) -> Option<bool> {
        if !is_channel(channel) {
            return None;
        }
        self.channel = channel;
        self.selected = 1;
        Some(server_subtitle_shows)
    }

    /// Viewer picks Off (-1) or a server subtitle (>= 0). Returns `Some(detach_now)` or `None` if
    /// `index` is a CC row track index.
    pub fn pick_track(&mut self, index: i32) -> Option<bool> {
        if channel_of(index).is_some() {
            return None;
        }
        if index >= 0 || self.selected == 0 {
            return Some(false);
        }
        self.selected = 0;
        Some(true)
    }

    /// A plan is mounted or adopted in place. Returns whether CC stays on.
    pub fn plan_plays(&mut self, server_subtitle_shows: bool) -> bool {
        if self.selected != 0 && server_subtitle_shows {
            self.selected = 0;
        }
        self.selected != 0
    }
}

impl Default for ClosedCaptionsState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_and_track_index_mapping() {
        assert_eq!(std::mem::size_of::<ClosedCaptionsState>(), 12);
        assert_eq!(std::mem::align_of::<ClosedCaptionsState>(), 4);

        assert!(!is_channel(0));
        assert!(is_channel(1));
        assert!(is_channel(4));
        assert!(!is_channel(5));

        assert_eq!(track_index_of(1), Some(-2));
        assert_eq!(track_index_of(4), Some(-5));
        assert_eq!(track_index_of(0), None);
        assert_eq!(track_index_of(5), None);

        assert_eq!(channel_of(-1), None);
        assert_eq!(channel_of(-2), Some(1));
        assert_eq!(channel_of(-5), Some(4));
        for no_channel in [i32::MIN, -6, 0, 1, 2, i32::MAX] {
            assert_eq!(channel_of(no_channel), None);
        }
    }

    #[test]
    fn taps_codecs() {
        assert!(taps(true, b"h264"));
        assert!(taps(true, b"hevc"));
        assert!(taps(true, b"mpeg2video"));
        assert!(!taps(false, b"h264"));
        for other in ["av1", "vp9", "vc1", "mpeg4", "H264", ""] {
            assert!(!taps(true, other.as_bytes()), "{other}");
        }
    }

    #[test]
    fn state_transitions() {
        let mut s = ClosedCaptionsState::new();
        assert_eq!(s.channel, 1);
        assert!(!s.offered());
        assert_eq!(s.observe(0x300), 0); // CC_DATA/DTVCC bits ignored
        assert_eq!(s.observe(0b0001), 0b0001);
        assert_eq!(s.observe(0b0001), 0);
        assert!(s.uses_short_title(1));
        assert_eq!(s.observe(0b0100), 0b0100);
        assert!(!s.uses_short_title(1));

        assert_eq!(s.pick(3, true), Some(true));
        assert_eq!(s.channel, 3);
        assert_eq!(s.selected, 1);
        assert_eq!(s.pick_track(-2), None);
        assert_eq!(s.pick_track(0), Some(false));
        assert_eq!(s.selected, 1);
        assert!(!s.plan_plays(true));
        assert_eq!(s.selected, 0);
        assert_eq!(s.channel, 3);
    }

    #[test]
    fn what_is_no_channel_changes_nothing() {
        let mut s = ClosedCaptionsState::new();
        s.observe(0b0101);
        s.pick(3, false);
        s.pick_track(-1);
        let before = s;
        for no_channel in [0, 5] {
            assert_eq!(s.pick(no_channel, false), None);
            assert!(!s.offers(no_channel));
        }
        for row in -5..=-2 {
            assert_eq!(s.pick_track(row), None);
        }
        assert_eq!(s, before);
    }

    #[test]
    fn off_detaches_once_and_keeps_the_rows() {
        let mut s = ClosedCaptionsState::new();
        s.observe(0b0001);
        assert_eq!(s.pick(1, false), Some(false));
        assert!(s.plan_plays(false));
        assert_eq!(s.pick_track(-1), Some(true));
        assert_eq!(s.pick_track(-1), Some(false));
        assert!(!s.plan_plays(false));
        assert!(s.offered());
        assert_eq!(s.listed(), 0b0001);
        // A picked channel is listed even if it wasn't found, and then CC1 isn't alone.
        s.pick(4, false);
        assert_eq!(s.listed(), 0b1001);
        assert!(!s.uses_short_title(1));
        assert!(!s.offers(4));
    }
}
