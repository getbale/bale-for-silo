//! A playlist as HuitzilAV reads it. It asks for the playlist and its segments by itself, with the viewer's headers and over
//! the connections that all films share.

use std::sync::Arc;

use huitzil_packet_source::ListMonitor;
use huitzil_packet_source::types::{Config, EMPTY, END, NETWORK, OK};
use huitzil_transport_http::{HttpConfig, SharedReader};

use super::reader::Landed;
use crate::film_reader::{self, Packets, known_servers};
use crate::hls::resolve_child;
use crate::media_fault;
use crate::progressive_stream::ProgressiveStats;
use crate::range_stream::StreamError;
use crate::sign_in::Headers;

/// Of one answer: a playlist, a setup segment or a segment. Of this, the largest power of two within one half may be under
/// way at once. With the engine's own 16 MiB that is 8 MiB, and over HTTP/2 the sound that is asked for beside a segment
/// waits behind them, up to half a second at a start or skip. Here it is 4 MiB.
const BUFFER: u32 = 15 << 20;

/// What the requests for a playlist and its segments have in common. Nothing is asked for yet.
pub(super) fn requests(address: &str, headers: Headers) -> Result<Arc<SharedReader>, StreamError> {
    let mut settings = HttpConfig::new(address);
    settings.headers = headers;
    settings.stream_buffer = BUFFER;
    // When the server is back after an outage, the film may be standing still already.
    settings.retry.backoff_cap_ms = 1_000;
    film_reader::requests(settings)
}

pub(super) struct PlaylistPackets {
    pub packets: Arc<Packets>,
    requests: ListMonitor,
}

impl PlaylistPackets {
    /// Loads from here on, from the first keyframe of the segment that has `place`. Only the media of `server` are asked for.
    pub fn load(requests: Arc<SharedReader>, server: &str, place: f64) -> Result<Self, i32> {
        let config = Config {
            start_us: (place * 1e6) as i64,
            // To find a later keyframe, the engine would read on to the film's place and past it, as fast as the server
            // makes the segment.
            tolerance_us: u64::MAX,
            ..Config::new()
        };
        let (playlist, server) = (requests.url().to_owned(), server.to_owned());
        let is_ours =
            move |url: &str| url == playlist || resolve_child(&playlist, url, &server).is_some();
        let (packets, requests) = Packets::of_playlist(requests, config, is_ours)?;
        Ok(Self { packets, requests })
    }

    /// Waits for its first keyframe.
    pub fn wait(&self) -> Result<Landed, i32> {
        let seconds = |microseconds: i64| microseconds as f64 / 1e6;
        match self.packets.wait() {
            Ok(info) => Ok(Landed {
                starts_at: seconds(info.list_position_us),
                landed: seconds(info.landed_us),
                is_empty: false,
                steps_ms: [
                    info.open_playlist_ms,
                    info.open_init_ms,
                    info.open_first_byte_ms,
                    info.open_first_packet_ms,
                ],
            }),
            Err(EMPTY) => {
                media_fault::count(&media_fault::HLS_NO_MEDIA);
                Ok(Landed {
                    is_empty: true,
                    ..Landed::default()
                })
            }
            Err(failed) => Err(failed),
        }
    }

    /// Why the server or the line failed it. None: it wasn't one of them.
    pub fn failed_request(&self) -> Option<StreamError> {
        (self.packets.status() == NETWORK).then(|| {
            let error = self.requests.last_error();
            error.map_or(StreamError::Network, StreamError::from)
        })
    }

    pub fn figures(&self) -> ProgressiveStats {
        let (status, state) = (self.packets.status(), self.packets.state());
        let requests = self.requests.stats();
        let received_us = requests.download_time.as_micros() as u64;
        ProgressiveStats {
            downloaded_bytes: requests.bytes_received,
            download_us: received_us,
            buffered_bytes: state.queued_bytes + requests.buffered_bytes,
            faulted: u64::from(!matches!(status, OK | END | EMPTY)),
            completed: u64::from(matches!(status, END | EMPTY)),
            no_media: u64::from(status == EMPTY),
            // Only the time in which an answer came: a server that still makes the segment isn't a slow line.
            transfer_bytes: requests.bytes_received,
            transfer_us: received_us,
            ..ProgressiveStats::default()
        }
    }

    /// In a line for the statistics.
    pub fn state(&self) -> String {
        let state = self.packets.state();
        format!(
            "phase {} status {} net {} queued {} ms",
            state.phase,
            self.packets.status(),
            state.net_error,
            state.queued_us / 1000
        )
    }

    pub fn close(&self) {
        self.packets.cancel();
        // It may have found out that its server has HTTP/3.
        known_servers::save_soon();
    }
}
