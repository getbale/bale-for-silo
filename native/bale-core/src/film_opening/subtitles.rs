//! The film's own subtitles that are pictures (PGS, DVD, DVB).

use super::{MediaOptions, Question};

impl Question {
    /// bale_gpu gets the packets and HuitzilAV draws them, instead of FFmpeg. For a mount that draws one of the film's own
    /// subtitle streams ([`MediaOptions::draw_subtitles`]). The wrapper goes back to FFmpeg by itself if bale_gpu can't.
    pub fn hand_subtitle_packets(&self, options: &mut MediaOptions) {
        let keeps_ffmpeg = self.overrides.as_ref();
        if !keeps_ffmpeg.is_some_and(|debug| debug.keeps_ffmpegs_subtitles()) {
            options.set("bale_sub_packets", "1");
        }
    }
}
