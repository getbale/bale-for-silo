//! The bytes of one film: where they are ([`Media`]), with whose login they are asked for ([`Login`]) and who reads them
//! ([`MediaReader`]). Nothing here logs: addresses and headers are credentials.

mod address;
mod header_keeper;
mod login;
mod reader;

pub use crate::packet_source::VERSION as PACKETS_VERSION;
pub use address::resolve;
pub use header_keeper::HeaderKeeper;
pub use login::{Login, NoOwner};
pub use reader::{Begin, MediaReader, OlderReader, ReaderFigures};

use crate::film_opening::StreamKind;
use crate::hls::split_url;
use crate::models::PlaybackPlan;
use crate::sign_in::Headers;

/// What the server names the delivery that copies the film into one MP4 response, which starts at the plan's origin and
/// has no byte ranges (silo-server docs/playback-api.md, "Delivery").
const PROGRESSIVE: &str = "server_remux_progressive";

/// A plan's stream on the server that made the plan.
#[derive(Clone)]
pub struct Media {
    pub address: String,
    pub server: String,
    /// What the plan wants its requests to carry, besides the viewer's own headers.
    headers: Headers,
    pub kind: StreamKind,
    /// How long the file lasts, in seconds.
    pub duration: Option<f64>,
    pub mime_type: Option<String>,
    /// As the server names it (ffprobe's name).
    pub video_codec: Option<String>,
}

impl Media {
    /// None: the plan names no stream, or one that isn't on this server's media routes.
    pub fn of(plan: &PlaybackPlan, server: &str) -> Option<Self> {
        let stream = plan.stream.as_ref();
        let address = resolve(stream.and_then(|stream| stream.url.as_deref()), server)?;
        // The login is the viewer's, never the plan's.
        let headers = stream.and_then(|stream| stream.headers.clone());
        let headers = headers.unwrap_or_default().into_iter();
        Some(Self {
            kind: kind_of(plan, &address),
            headers: headers
                .filter(|(name, _)| !name.eq_ignore_ascii_case("authorization"))
                .collect(),
            server: server.to_owned(),
            address,
            ..Self::facts(plan)
        })
    }

    /// A file from anywhere, for the debug server's `play-url`. Nobody's login goes there.
    pub fn debug_file(address: String, plan: &PlaybackPlan) -> Self {
        Self {
            server: address.clone(),
            address,
            ..Self::facts(plan)
        }
    }

    fn facts(plan: &PlaybackPlan) -> Self {
        let source = plan.source.as_ref();
        let stream = plan.stream.as_ref();
        Self {
            address: String::new(),
            server: String::new(),
            headers: Headers::new(),
            kind: StreamKind::File,
            duration: source.and_then(|source| source.duration_seconds),
            mime_type: stream.and_then(|stream| stream.mime_type.clone()),
            video_codec: source.and_then(|source| source.video_codec.clone()),
        }
    }
}

fn kind_of(plan: &PlaybackPlan, address: &str) -> StreamKind {
    let delivery = plan.delivery.as_deref().unwrap_or_default();
    let protocol = plan.stream.as_ref().and_then(|s| s.protocol.as_deref());
    let path = split_url(address).map_or("", |(_, _, _, _, path)| path);
    let path = path.split('?').next().unwrap_or_default();
    let is_hls = protocol.is_some_and(|protocol| protocol.eq_ignore_ascii_case("hls"))
        || ends_with(delivery, "_hls")
        || ends_with(path, ".m3u8");
    if is_hls {
        StreamKind::Hls
    } else if delivery.eq_ignore_ascii_case(PROGRESSIVE) {
        StreamKind::Progressive
    } else {
        StreamKind::File
    }
}

fn ends_with(text: &str, end: &str) -> bool {
    text.to_ascii_lowercase().ends_with(end)
}

#[cfg(test)]
mod tests;
