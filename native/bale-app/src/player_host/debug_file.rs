//! A file that plays without a server, for the debug server's `play-url`: its title and its plan, as a server would give them.

use std::sync::Arc;

use bale_core::catalog::title::Title;
use bale_core::playback_plan::{PlaybackPlan, PlaybackSource, StreamInfo, Timeline};
use bale_core::playback_stats::labels::trimmed_number;
use serde_json::json;

use crate::player_flow::debug_file::DEBUG_FILE;

/// What FFmpeg found the file to be, in its names. Never its address, its name or a title in it.
#[derive(Clone, Debug)]
pub struct FileFacts {
    pub container: String,
    pub codec: Option<String>,
    pub width: i64,
    pub height: i64,
    pub bit_depth: i64,
    pub pixel_format: Option<String>,
    pub profile: Option<String>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    pub color_space: Option<String>,
    pub color_range: Option<String>,
    /// Of the stream that FFmpeg would choose.
    pub audio_codec: Option<String>,
    /// Every audio stream, in the file's order.
    pub sounds: Vec<SoundFacts>,
    pub frame_rate: Option<f64>,
    pub duration_seconds: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundFacts {
    pub codec: Option<String>,
    pub channels: Option<i64>,
}

impl FileFacts {
    fn dynamic_range(&self) -> &'static str {
        match self.color_transfer.as_deref() {
            Some("smpte2084") => "hdr10",
            Some("arib-std-b67") => "hlg",
            _ => "sdr",
        }
    }

    fn mime_type(&self) -> &'static str {
        match self.container.as_str() {
            "mp4" => "video/mp4",
            "matroska" => "video/x-matroska",
            "webm" => "video/webm",
            "avi" => "video/x-msvideo",
            "mpegts" => "video/mp2t",
            _ => "application/octet-stream",
        }
    }

    /// For the log.
    pub fn words(&self) -> String {
        format!(
            "probe codec={} size={}x{} fps={} depth={} transfer={} container={}",
            self.codec.as_deref().unwrap_or_default(),
            self.width,
            self.height,
            self.frame_rate.map(trimmed_number).unwrap_or_default(),
            self.bit_depth,
            self.color_transfer.as_deref().unwrap_or("unknown"),
            self.container,
        )
    }

    fn source(&self) -> PlaybackSource {
        PlaybackSource {
            media_file_id: Some(DEBUG_FILE.to_owned()),
            container: Some(self.container.clone()),
            video_codec: self.codec.clone(),
            width: Some(self.width),
            height: Some(self.height),
            bit_depth: Some(self.bit_depth),
            video_profile: self.profile.clone(),
            frame_rate: self.frame_rate,
            dynamic_range: Some(self.dynamic_range().to_owned()),
            audio_codec: self.audio_codec.clone(),
            duration_seconds: self.duration_seconds,
            ..PlaybackSource::default()
        }
    }
}

/// The file plays as it is. `facts`: None until it was read.
pub fn plan(address: &str, facts: Option<&FileFacts>) -> PlaybackPlan {
    PlaybackPlan {
        delivery: Some("original_http".to_owned()),
        effective_media_file_id: Some(DEBUG_FILE.to_owned()),
        decision_reason: Some("direct_play".to_owned()),
        stream: Some(StreamInfo {
            url: Some(address.to_owned()),
            protocol: Some("http".to_owned()),
            container: facts.map(|facts| facts.container.clone()),
            mime_type: facts.map(|facts| facts.mime_type().to_owned()),
            ..StreamInfo::default()
        }),
        source: Some(facts.map(FileFacts::source).unwrap_or(PlaybackSource {
            media_file_id: Some(DEBUG_FILE.to_owned()),
            ..PlaybackSource::default()
        })),
        timeline: Some(Timeline {
            source_start_seconds: Some(0.0),
            player_start_seconds: Some(0.0),
            timeline_offset_seconds: Some(0.0),
            ..Timeline::default()
        }),
        ..PlaybackPlan::default()
    }
}

/// The file as a title, read from the answer that a server would give about it. None: it can't be read, which would be a
/// mistake here.
pub fn title(facts: Option<&FileFacts>) -> Option<Arc<Title>> {
    let sound = |sound: &SoundFacts| json!({"codec": sound.codec, "channels": sound.channels});
    let version = |facts: &FileFacts| {
        json!({
            "file_id": DEBUG_FILE,
            "container": facts.container,
            "codec_video": facts.codec,
            "codec_audio": facts.audio_codec,
            "hdr": facts.dynamic_range() != "sdr",
            "video_tracks": [{
                "codec": facts.codec,
                "width": facts.width,
                "height": facts.height,
                "bit_depth": facts.bit_depth,
                "pixel_format": facts.pixel_format,
                "profile": facts.profile,
                "color_transfer": facts.color_transfer,
                "color_primaries": facts.color_primaries,
                "color_space": facts.color_space,
                "color_range": facts.color_range,
                "frame_rate": facts.frame_rate.map(|rate| rate.to_string()),
            }],
            "audio_tracks": facts.sounds.iter().map(sound).collect::<Vec<_>>(),
        })
    };
    let answer = json!({
        "content_id": DEBUG_FILE,
        "type": "movie",
        "title": "Debug file",
        "versions": facts.map(version).into_iter().collect::<Vec<_>>(),
    });
    let title = Title::read(answer.to_string().as_bytes(), "");
    title.ok().map(Arc::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: &str = "https://example.invalid/clip?key=private";

    fn hdr_film() -> FileFacts {
        let text = |text: &str| Some(text.to_owned());
        FileFacts {
            container: "matroska".to_owned(),
            codec: text("hevc"),
            width: 3840,
            height: 2160,
            bit_depth: 10,
            pixel_format: text("yuv420p10le"),
            profile: text("Main 10"),
            color_transfer: text("smpte2084"),
            color_primaries: text("bt2020"),
            color_space: text("bt2020nc"),
            color_range: None,
            audio_codec: text("aac"),
            sounds: vec![SoundFacts {
                codec: text("aac"),
                channels: Some(8),
            }],
            frame_rate: Some(23.976),
            duration_seconds: Some(90.0),
        }
    }

    fn facts(codec: &str, transfer: &str) -> FileFacts {
        FileFacts {
            codec: Some(codec.to_owned()),
            color_transfer: Some(transfer.to_owned()),
            ..hdr_film()
        }
    }

    #[test]
    fn a_file_is_played_as_it_is_and_without_its_name() {
        let facts = FileFacts {
            frame_rate: Some(60.0),
            ..facts("av1", "bt709")
        };
        let plan = plan(ADDRESS, Some(&facts));
        assert_eq!(plan.delivery.as_deref(), Some("original_http"));
        assert_eq!(plan.effective_media_file_id.as_deref(), Some(DEBUG_FILE));
        assert!(plan.plan_id.is_none() && plan.session_id.is_none());
        let stream = plan.stream.unwrap();
        assert_eq!(stream.url.as_deref(), Some(ADDRESS));
        assert_eq!(stream.mime_type.as_deref(), Some("video/x-matroska"));
        assert!(stream.headers.is_none());
        let source = plan.source.unwrap();
        assert_eq!((source.width, source.height), (Some(3840), Some(2160)));
        assert_eq!(source.dynamic_range.as_deref(), Some("sdr"));
        assert_eq!(source.duration_seconds, Some(90.0));
        // Without a track in the plan the film keeps the reader's own choice of the sound.
        assert!(plan.selected_tracks.is_none());

        let title = title(Some(&facts)).unwrap();
        assert_eq!(
            (title.content_id.as_str(), title.title.as_str()),
            (DEBUG_FILE, "Debug file")
        );
        let version = &title.versions()[0];
        assert_eq!(version.file_id.as_deref(), Some(DEBUG_FILE));
        assert_eq!(version.hdr, Some(false));
        let track = &version.video_tracks.as_ref().unwrap()[0];
        assert_eq!((track.width, track.bit_depth), (Some(3840), Some(10)));
        assert_eq!(track.frame_rate.as_deref(), Some("60"));
        assert_eq!(track.pixel_format.as_deref(), Some("yuv420p10le"));
        let sound = &version.audio_tracks.as_ref().unwrap()[0];
        assert_eq!(
            (sound.codec.as_deref(), sound.channels),
            (Some("aac"), Some(8))
        );
        assert_eq!(
            facts.words(),
            "probe codec=av1 size=3840x2160 fps=60 depth=10 transfer=bt709 container=matroska"
        );
    }

    #[test]
    fn the_range_goes_by_the_transfer() {
        for (transfer, range) in [
            ("smpte2084", "hdr10"),
            ("arib-std-b67", "hlg"),
            ("bt709", "sdr"),
        ] {
            for codec in ["hevc", "av1"] {
                let facts = facts(codec, transfer);
                let source = plan(ADDRESS, Some(&facts)).source.unwrap();
                assert_eq!(source.dynamic_range.as_deref(), Some(range));
                let title = title(Some(&facts)).unwrap();
                assert_eq!(title.versions()[0].hdr, Some(range != "sdr"));
            }
        }
        assert!(
            hdr_film()
                .words()
                .contains("fps=23.976 depth=10 transfer=smpte2084 ")
        );
    }

    #[test]
    fn before_it_is_read_nothing_is_said_of_it() {
        let plan = plan(ADDRESS, None);
        let source = plan.source.unwrap();
        assert_eq!(source.media_file_id.as_deref(), Some(DEBUG_FILE));
        assert!(source.video_codec.is_none() && source.dynamic_range.is_none());
        assert_eq!(plan.stream.unwrap().url.as_deref(), Some(ADDRESS));
        assert_eq!(plan.timeline.unwrap().source_start_seconds, Some(0.0));
        assert!(title(None).unwrap().versions().is_empty());
    }
}
