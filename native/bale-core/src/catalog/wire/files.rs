//! A title's files, read into the types that every rule about them takes. An entry that can't be read stays in its list:
//! a track is named by its place in it.

use super::*;
use crate::models::{
    AudioTrack, FileVersion, Marker, PlaybackVariant, PlaybackVariantPart, VariantFile,
    VersionChapter, VersionSubtitleTrack, VideoTrack,
};

wire_object! {
    /// The files of GET /catalog/items/{id}.
    ItemFiles {
        versions = "versions": Every<FileVersion>,
        playback_variants = "playback_variants": Every<PlaybackVariant>,
    }
}

wire_fields! {
    FileVersion {
        file_id = "file_id": String,
        codec_audio = "codec_audio": String,
        container = "container": String,
        effective_audio_track_index = "effective_audio_track_index": i64,
        codec_video = "codec_video": String,
        resolution = "resolution": String,
        bitrate = "bitrate": i64,
        file_size = "file_size": i64,
        hdr = "hdr": bool,
        edition_key = "edition_key": String,
        edition_raw = "edition_raw": String,
        presentation_kind = "presentation_kind": String,
        presentation_group_key = "presentation_group_key": String,
        presentation_part_index = "presentation_part_index": i64,
        presentation_part_total = "presentation_part_total": i64,
        video_tracks = "video_tracks": Every<VideoTrack>,
        audio_tracks = "audio_tracks": Every<AudioTrack>,
        subtitle_tracks = "subtitle_tracks": Every<VersionSubtitleTrack>,
        chapters = "chapters": Every<VersionChapter>,
        intro = "intro": Marker,
        credits = "credits": Marker,
        recap = "recap": Marker,
        preview = "preview": Marker,
    }
}

wire_fields! {
    VideoTrack {
        codec = "codec": String,
        height = "height": i64,
        width = "width": i64,
        bitrate = "bitrate": i64,
        frame_rate = "frame_rate": String,
        profile = "profile": String,
        dolby_vision = "dolby_vision": String,
        video_range = "video_range": String,
        video_range_type = "video_range_type": String,
        hdr10_plus = "hdr10_plus": bool,
        bit_depth = "bit_depth": i64,
        pixel_format = "pixel_format": String,
        color_transfer = "color_transfer": String,
        color_primaries = "color_primaries": String,
        color_space = "color_space": String,
        dv_profile = "dv_profile": i64,
        dv_bl_present = "dv_bl_present": bool,
        dv_config_present = "dv_config_present": bool,
        dv_el_present = "dv_el_present": bool,
        dv_bl_compat_id = "dv_bl_compat_id": i64,
        dv_bl_compat_id_present = "dv_bl_compat_id_present": bool,
    }
}

wire_fields! {
    AudioTrack {
        language = "language": String,
        title = "title": String,
        embedded_title = "embedded_title": String,
        codec = "codec": String,
        layout = "layout": String,
        channels = "channels": i64,
        bitrate = "bitrate": i64,
        default = "default": bool,
    }
}

wire_fields! {
    VersionSubtitleTrack {
        embedded_title = "embedded_title": String,
        default = "default": bool,
        language = "language": String,
        title = "title": String,
        codec = "codec": String,
        external = "external": bool,
        forced = "forced": bool,
        hearing_impaired = "hearing_impaired": bool,
        index = "index": i64,
    }
}

wire_fields! {
    VersionChapter {
        start_seconds = "start_seconds": f64,
        title = "title": String,
        thumbnail_url = "thumbnail_url": String,
    }
}

wire_fields! {
    Marker {
        start = "start": f64,
        end = "end": f64,
    }
}

wire_fields! {
    PlaybackVariant {
        edition_key = "edition_key": String,
        edition_raw = "edition_raw": String,
        parts = "parts": Every<PlaybackVariantPart>,
    }
}

wire_fields! {
    PlaybackVariantPart {
        part_index = "part_index": i64,
        versions = "versions": Every<VariantFile>,
    }
}

wire_fields! {
    VariantFile {
        file_id = "file_id": String,
    }
}
