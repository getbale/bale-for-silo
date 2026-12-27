//! Closed captions that are in the video itself (docs/closed-captions.md). Every mount whose packets FFmpeg can show has a
//! decoder of its own, which finds the channels CC1 to CC4. The viewer can pick each that was found; the pick then stays
//! for the play's later mounts, until a plan plays a subtitle of the server's.

use std::sync::atomic::{AtomicU64, Ordering};

use super::in_file::MAX_TOKEN;
use super::layer::{Captions, DrawingLayer, Style};
use super::loads::Waiting;
use super::overlay::UNAVAILABLE;
use super::{Moment, PlayerSubtitles};
use crate::playback_closed_captions::{CHANNELS, ClosedCaptionsState, channel_of, seen_bit, taps};

/// A decoder's bit for caption data in the video at all, even if it says nothing.
pub const SEEN_DATA: u32 = 1 << 8;
/// Its bit for CEA-708 captions, which it doesn't decode.
pub const SEEN_708: u32 = 1 << 9;

const LOOK_INTERVAL_MS: i64 = 1000;

/// No token comes twice while the app runs: an earlier source may still be closing.
static LAST_TOKEN: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
pub(super) struct CaptionChoice {
    pub state: ClosedCaptionsState,
    looked_at_ms: Option<i64>,
}

pub(super) struct Decoder<C> {
    pub captions: C,
    /// Only the debug server shows it.
    #[cfg_attr(not(any(test, feature = "debug-probes")), allow(dead_code))]
    pub token: u64,
    /// The overlay draws them.
    pub is_attached: bool,
}

/// What the player does after the viewer picked a row of the subtitle menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Nothing,
    /// Captions went on: the menus show it.
    CaptionsOn,
    /// Captions went on, and the server's subtitle has to go. Then [`PlayerSubtitles::settle_pick`].
    TurnOffServers,
    /// The server is asked for the picked track. Captions went off for it.
    AskServerCaptionsOff,
    AskServer,
}

impl<L: DrawingLayer> PlayerSubtitles<L> {
    /// Another play begins: captions are off, and what was found in the last film counts no longer.
    pub fn begin_play(&mut self) {
        self.captions.state = ClosedCaptionsState::new();
    }

    /// What the menus show.
    pub fn captions(&self) -> ClosedCaptionsState {
        self.captions.state
    }

    /// The mount's source is about to be made. `codec`: the video's, if FFmpeg reads it. Answers the token under which the
    /// source hands over the video's packets.
    pub fn open_captions(
        &mut self,
        mount: u64,
        codec: Option<&str>,
        moment: &Moment,
    ) -> Option<u64> {
        if !self.is_mounted(mount) {
            return None;
        }
        let is_drawn = self.are_captions_on();
        if !codec.is_some_and(|codec| taps(true, codec.as_bytes())) {
            if is_drawn {
                self.log("player: closed captions unavailable on this route");
            }
            return None;
        }
        let captions = self.layer.captions()?;
        let token = LAST_TOKEN.fetch_add(1, Ordering::Relaxed) % MAX_TOKEN + 1;
        // The channel is set before the first packet comes.
        if captions.register(token) < 0 || captions.select(self.captions.state.channel) < 0 {
            return None;
        }
        self.mount.as_mut()?.decoder = Some(Decoder {
            captions,
            token,
            is_attached: false,
        });
        if is_drawn {
            self.attach_captions(moment);
        }
        Some(token)
    }

    /// Whether captions stay on with the plan that plays now.
    fn are_captions_on(&mut self) -> bool {
        let shows_servers = self.shows_servers();
        self.captions.state.plan_plays(shows_servers)
    }

    fn shows_servers(&self) -> bool {
        let play = self.mount.as_ref().and_then(|mount| mount.play.as_ref());
        let subtitle = play.and_then(|play| play.subtitle());
        subtitle.is_some_and(|subtitle| subtitle.is_servers)
    }

    /// The decoder is ahead of the film and keeps what it found, so captions that come late have lost nothing.
    fn attach_captions(&mut self, moment: &Moment) {
        if self.decoder().is_none() {
            return self.log("player: closed captions unavailable on this mount");
        }
        self.load(Waiting::Captions, moment);
    }

    pub(super) fn decoder(&self) -> Option<&Decoder<L::Captions>> {
        self.mount.as_ref()?.decoder.as_ref()
    }

    /// Their turn has come. They keep their own colours and italics (docs/closed-captions.md).
    pub(super) fn draw_captions(&mut self, moment: &Moment) {
        if self.captions.state.selected == 0 || self.decoder().is_none() {
            return;
        }
        let Some(overlay) = self.ensure_overlay() else {
            return self.log_failure("captions", UNAVAILABLE);
        };
        let decoder = self.mount.as_mut().and_then(|mount| mount.decoder.as_mut());
        let Some(decoder) = decoder else {
            return;
        };
        let style: &Style = &self.style;
        let result = overlay.call(|overlay| decoder.captions.attach(overlay, style));
        if result < 0 {
            return self.log_failure("captions", result);
        }
        decoder.is_attached = true;
        // Their times are those of the source.
        self.show_from(moment.timeline_offset, moment);
        self.log(&format!(
            "player: subtitles mode=render format=cea608 channel=cc{}",
            self.captions.state.channel
        ));
    }

    fn detach_captions(&mut self) {
        let decoder = self.mount.as_mut().and_then(|mount| mount.decoder.as_mut());
        if let Some(decoder) = decoder.filter(|decoder| decoder.is_attached) {
            decoder.is_attached = false;
            decoder.captions.detach();
            self.log("player: closed captions off");
        }
    }

    /// After the overlay was cleared for another plan's subtitle.
    pub(super) fn adopt_captions(&mut self, moment: &Moment) {
        if self.are_captions_on() {
            self.attach_captions(moment);
        } else {
            self.detach_captions();
        }
    }

    /// A row of the subtitle menu, by its track's index: closed captions, one of the server's subtitles or none.
    pub fn pick(&mut self, index: i32, moment: &Moment) -> Pick {
        if let Some(channel) = channel_of(index) {
            return self.pick_captions(channel, moment);
        }
        // The server's subtitle ends them only once a plan plays it.
        if self.captions.state.pick_track(index) == Some(true) {
            self.detach_captions();
            return Pick::AskServerCaptionsOff;
        }
        Pick::AskServer
    }

    fn pick_captions(&mut self, channel: u32, moment: &Moment) -> Pick {
        let is_open = self.mount.as_ref().is_some_and(|mount| mount.is_open);
        let state = self.captions.state;
        if !is_open || !self.plays(moment) || !state.offers(channel) {
            return Pick::Nothing;
        }
        if state.selected != 0 && state.channel == channel {
            self.log(&format!(
                "player: closed captions already on channel=cc{channel}"
            ));
            return Pick::Nothing;
        }
        let shows_servers = self.shows_servers();
        self.captions.state.pick(channel, shows_servers);
        if let Some(decoder) = self.decoder() {
            decoder.captions.select(channel);
        }
        let picked = format!("player: closed captions picked channel=cc{channel}");
        if shows_servers {
            self.log(&format!("{picked}; turning the server subtitle off first"));
            return Pick::TurnOffServers;
        }
        self.log(&picked);
        self.attach_captions(moment);
        Pick::CaptionsOn
    }

    /// The server was asked to turn its subtitle off for captions. Where that failed it stays, and they go.
    pub fn settle_pick(&mut self) {
        if !self.are_captions_on() {
            self.log("player: closed captions not on: the server subtitle stayed");
        }
    }

    /// Whether the decoder has seen another channel, for which it is asked about once a second.
    pub(super) fn look_for_captions(&mut self, moment: &Moment) -> bool {
        if self.captions.state.all_found() || !self.plays(moment) {
            return false;
        }
        let Some(decoder) = self.decoder() else {
            return false;
        };
        let looked = self.captions.looked_at_ms;
        if looked.is_some_and(|looked| moment.now_ms - looked < LOOK_INTERVAL_MS) {
            return false;
        }
        let seen = decoder.captions.seen();
        self.captions.looked_at_ms = Some(moment.now_ms);
        let found = self.captions.state.observe(seen);
        if found != 0 {
            self.log(&format!(
                "player: closed captions found channel={}",
                channel_names(found).join(",")
            ));
        }
        found != 0
    }
}

/// The channels whose bits are set, as the log names them.
pub(super) fn channel_names(seen: u32) -> Vec<String> {
    let channels = (1..=CHANNELS).filter(|channel| seen & seen_bit(*channel) != 0);
    channels.map(|channel| format!("cc{channel}")).collect()
}
