//! Debugging: a play that is brought to the console in one way only (`bale-debug.sh delivery`, `bale-cli play-plan
//! --delivery`). A file that this way can't carry gets the server's refusal, not another way.

use serde::Deserialize;

use super::contract::StartBody;

const HEVC: &str = "hevc";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeliveryChoice {
    #[default]
    Auto,
    Hls,
    /// HLS without HEVC: the server packages HEVC and copied video in MP4, and a transcode to H.264 in MPEG-TS.
    HlsH264,
    Progressive,
    /// Anything but the original, as after an audio track that couldn't be mapped: the server chooses the package.
    Remux,
}

impl DeliveryChoice {
    /// What stays offered is offered as before, with its tracks, place and claims.
    pub fn apply(self, body: &mut StartBody) {
        let deliveries = &mut body.client_playback_context.deliveries;
        let (original, progressive, hls) = match self {
            DeliveryChoice::Auto => return,
            DeliveryChoice::Hls | DeliveryChoice::HlsH264 => (false, false, true),
            DeliveryChoice::Progressive => (false, true, false),
            DeliveryChoice::Remux => (false, true, true),
        };
        let offered = [original, progressive, hls];
        for (delivery, _) in
            (deliveries.each_mut().into_iter().zip(offered)).filter(|(_, is_offered)| !is_offered)
        {
            delivery.enabled = false;
            delivery.supported_on_device = false;
        }
        if self == DeliveryChoice::HlsH264 {
            withdraw_hevc(body);
        }
    }
}

fn withdraw_hevc(body: &mut StartBody) {
    let codecs = &mut body.client_capabilities;
    codecs.codecs_video.retain(|codec| codec != HEVC);
    codecs.codecs_video_hardware.retain(|codec| codec != HEVC);
    codecs.video_decode.retain(|decoder| decoder.codec != HEVC);
    for delivery in body.client_playback_context.deliveries.each_mut() {
        delivery.video_codecs.retain(|codec| codec != HEVC);
    }
}
