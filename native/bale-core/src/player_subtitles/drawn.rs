//! What a plan has the client draw (silo-server SubtitleDecisionV3). `render` and `convert` hand it a file; `render` with a
//! stream and no file is a track of pictures in the film itself, which only a direct play can have; `off` and `burn_in`
//! leave nothing to do.

use super::address;
use crate::playback_plan::{PlaybackPlan, SubtitleDecision, SubtitleInventoryItem};
use crate::subtitles::{self, ASS, PGS, SRT};

#[derive(Clone, Debug, PartialEq)]
pub enum Drawn {
    /// Off, burned in, or nothing that can be used.
    Nothing,
    Text(TextFile),
    /// The address of a .sup file, which is read window by window.
    Pictures(String),
    /// The pictures of this stream, as FFmpeg finds them in the film.
    InFile(i32),
    /// Pictures in the film that this plan can't play. The word is the log's.
    Unplayable(&'static str),
}

/// A subtitle file of text, for the drawing layer to load as a whole.
#[derive(Clone, Debug, PartialEq)]
pub struct TextFile {
    pub address: String,
    /// The fonts that the film brings for it.
    pub fonts: Option<String>,
    /// As subtitles.rs numbers them.
    pub format: u32,
    /// The plan's word, for the log.
    pub mode: &'static str,
    /// The second of the film at which the file's times begin.
    pub origin: f64,
}

impl TextFile {
    /// What is fetched is the same as long as this is: both addresses belong to the session.
    pub fn is_same_as(&self, other: &TextFile) -> bool {
        self.address == other.address && self.fonts == other.fonts
    }

    /// The log's word for its format.
    pub fn format_name(&self) -> &'static str {
        match self.format {
            ASS => "ass",
            SRT => "srt",
            _ => "vtt",
        }
    }
}

impl Drawn {
    /// `server`: the address that every request goes to.
    pub fn of(plan: &PlaybackPlan, server: &str) -> Self {
        if let Some(why) = why_unplayable(plan) {
            return Drawn::Unplayable(why);
        }
        // The server's windows go before the film's own stream: after a seek that begins at a key frame, and a picture that
        // came up earlier would be missing until the next one.
        if let Some(address) = windows_of_embedded(plan, server) {
            return Drawn::Pictures(address);
        }
        if let Some(stream) = embedded_stream(plan) {
            return Drawn::InFile(stream);
        }
        file(plan, server).unwrap_or(Drawn::Nothing)
    }

    /// Whether FFmpeg has to know of the track when it opens the film, so that it can't come to one that plays.
    pub fn needs_new_source(&self) -> bool {
        matches!(self, Drawn::InFile(_))
    }
}

/// The plan has the player draw a track of the film itself. Only for such a one is there another plan when it fails: the
/// server then gives the track as a file or burns it in.
pub fn is_embedded(plan: &PlaybackPlan) -> bool {
    let subtitle = plan.subtitle.as_ref();
    subtitle.is_some_and(|it| it.embedded.is_some() && it.mode.as_deref() == Some("render"))
}

/// Why the player can't draw the track of the film that the plan names (silo-apple's ApplePlaybackV3PlanAdapter.swift,
/// `invalidEmbeddedSubtitle`): there is one only in the original, and FFmpeg has to take its stream's number.
fn why_unplayable(plan: &PlaybackPlan) -> Option<&'static str> {
    if !is_embedded(plan) {
        None
    } else if plan.delivery.as_deref() != Some("original_http") {
        Some("delivery")
    } else {
        embedded_stream(plan).is_none().then_some("stream_index")
    }
}

fn embedded_stream(plan: &PlaybackPlan) -> Option<i32> {
    subtitles::resolve_embedded(plan).and_then(|index| i32::try_from(index).ok())
}

/// The .sup file that the server also has of a track in the film. DVD and DVB pictures have none.
fn windows_of_embedded(plan: &PlaybackPlan, server: &str) -> Option<String> {
    let subtitle = plan.subtitle.as_ref()?;
    embedded_stream(plan).filter(|_| subtitle.artifact.is_none())?;
    let row = drawn_row(subtitle)?;
    if subtitles::format(row.codec.as_deref(), None) != Some(PGS) {
        return None;
    }
    let address = address::resolve(row.url.as_deref(), server)?;
    address::path_of(&address)
        .ends_with(".sup")
        .then_some(address)
}

fn file(plan: &PlaybackPlan, server: &str) -> Option<Drawn> {
    let subtitle = plan.subtitle.as_ref()?;
    let artifact = subtitle.artifact.as_ref()?;
    if subtitle.embedded.is_some() {
        return None;
    }
    let mode = match subtitle.mode.as_deref()? {
        "render" => "render",
        "convert" => "convert",
        _ => return None,
    };
    let format = subtitles::format(artifact.format.as_deref(), artifact.mime_type.as_deref())?;
    let address = address::resolve(artifact.url.as_deref(), server)?;
    if format == PGS {
        return Some(Drawn::Pictures(address));
    }
    let origin = artifact.timing_origin_seconds.filter(|it| it.is_finite());
    Some(Drawn::Text(TextFile {
        address,
        // Only ASS brings fonts (subtitle_inventory_v3.go, SubtitleFontBundleURLV3).
        fonts: (format == ASS).then(|| fonts(subtitle, server)).flatten(),
        format,
        mode,
        origin: origin.unwrap_or(0.0),
    }))
}

/// What bale-cli says of a plan: the kind of its file, the stream of a track in the film, or that nothing is drawn.
pub fn in_brief(plan: &PlaybackPlan, server: &str) -> String {
    match (file(plan, server), embedded_stream(plan)) {
        (Some(Drawn::Text(file)), _) => file.format_name().to_owned(),
        (Some(_), _) => "sup".to_owned(),
        (None, Some(stream)) => format!("bitmap stream={stream}"),
        (None, None) => "none".to_owned(),
    }
}

/// Without them the script is drawn in the console's fonts, so an address that can't be used costs only the fonts.
fn fonts(subtitle: &SubtitleDecision, server: &str) -> Option<String> {
    let address = address::resolve(drawn_row(subtitle)?.font_bundle_url.as_deref(), server)?;
    address::path_of(&address)
        .ends_with("/fonts")
        .then_some(address)
}

/// What the server knows of the track that the plan draws.
fn drawn_row(subtitle: &SubtitleDecision) -> Option<&SubtitleInventoryItem> {
    let track = subtitle.track_id.as_deref().filter(|id| !id.is_empty())?;
    let mut rows = subtitle.inventory.iter().flatten().flatten();
    rows.find(|row| row.track_id.as_deref() == Some(track))
}

/// Whether the plan plays a subtitle of the server's, drawn or burned in: closed captions then end.
pub fn has_server_subtitle(plan: &PlaybackPlan) -> bool {
    let tracks = plan.selected_tracks.as_ref();
    let subtitle = tracks.and_then(|tracks| tracks.subtitle.as_ref());
    subtitle.is_some_and(|track| {
        let is_named = track.id.as_deref().is_some_and(|id| !id.is_empty());
        is_named || track.index.is_some_and(|index| index >= 0)
    })
}
