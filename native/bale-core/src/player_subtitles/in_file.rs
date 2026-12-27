//! Pictures that FFmpeg finds in the film itself. When they can't be drawn, the server is asked for another plan, once: it
//! then gives the track as a file or burns it in (silo-server's docs/architecture/playback-protocol-v3.md, "A confirmed
//! native selection failure"; silo-apple's PlayerViewModel.swift, `protocolV3LoadFailureRecovery`).

use super::layer::{DrawingLayer, Overlay};
use super::mount::PicturesInFile;
use super::overlay::UNAVAILABLE;
use super::{Moment, PlayerSubtitles};

/// The highest token that FFmpegInteropX takes.
pub(super) const MAX_TOKEN: u64 = 999_999_999;

impl<L: DrawingLayer> PlayerSubtitles<L> {
    pub(super) fn start_in_file(&mut self, stream: i32, moment: &Moment) {
        if !self.mount.as_ref().is_some_and(|mount| mount.is_ffmpeg) {
            self.log("player: subtitles failed stage=embedded route");
            return self.note_failure("route");
        }
        let Some(overlay) = self.ensure_overlay() else {
            self.log_failure("embedded", UNAVAILABLE);
            return self.note_failure("overlay");
        };
        let token = self.next_picture_token();
        let result = overlay.call(|overlay| overlay.bind_pictures(token));
        if result < 0 {
            self.log_failure("embedded", result);
            return self.note_failure("bind");
        }
        if let Some(mount) = &mut self.mount {
            mount.pictures = Some(PicturesInFile { stream, token });
        }
        self.show_from(0.0, moment);
        self.log(&format!(
            "player: subtitles mode=render format=bitmap stream={stream}"
        ));
    }

    /// Never 0, which binds nothing.
    pub(super) fn next_picture_token(&mut self) -> u64 {
        self.picture_token = self.picture_token % MAX_TOKEN + 1;
        self.picture_token
    }

    /// Remembers why the mount can't draw the film's own track, unless it was no such track: the server knows no other plan
    /// for a file that can't be drawn.
    pub(super) fn note_failure(&mut self, stage: &'static str) {
        if let Some(mount) = &mut self.mount
            && mount.plan.as_ref().is_some_and(|plan| plan.is_embedded)
        {
            mount.failure.get_or_insert(stage);
        }
    }

    /// FFmpeg has opened the mount's film and can decode these subtitle streams. Without the bound one there will be no
    /// picture (silo-apple's AetherPlaybackController, `validateEmbeddedSubtitleSelection`).
    pub fn found_streams(&mut self, mount: u64, streams: &[i32]) {
        if !self.is_mounted(mount) {
            return;
        }
        let bound = self.mount.as_ref().and_then(|mount| mount.pictures);
        if bound.is_some_and(|pictures| !streams.contains(&pictures.stream)) {
            self.log("player: subtitles failed stage=embedded inventory");
            self.note_failure("inventory");
        }
    }

    /// The mount is open and about to play. Whether the player has to ask for another plan instead.
    pub fn opened(&mut self, mount: u64, has_recovered: bool) -> bool {
        if !self.is_mounted(mount) {
            return false;
        }
        let needs_new_plan = self.recover(has_recovered);
        if let Some(mount) = &mut self.mount {
            mount.is_open = !needs_new_plan;
        }
        needs_new_plan
    }

    /// The recovery is the play's only one, shared with every other failure. Once it is spent the film goes on without
    /// subtitles, so a failure that comes again neither goes round in circles nor stops the film.
    pub(super) fn recover(&mut self, has_recovered: bool) -> bool {
        let Some(stage) = self.mount.as_ref().and_then(|mount| mount.failure) else {
            return false;
        };
        let then = if has_recovered {
            "recovery spent, playing without subtitles"
        } else {
            "replanning"
        };
        self.log(&format!(
            "player: embedded subtitle unavailable stage={stage}; {then}"
        ));
        !has_recovered
    }
}
