//! A mount: the film as it plays through one source. Each opens with the subtitle of the plan it plays, and has its own
//! decoder for closed captions.

use std::sync::Arc;

use super::captions::Decoder;
use super::drawn::Drawn;
use super::layer::{DrawingLayer, Style};
use super::layout::Panel;
use super::play::{PlanSubtitle, Play};
use super::{Moment, PlayerSubtitles};

/// What the player knows as it opens a mount, or as the one that plays gets another subtitle.
pub struct Start {
    /// Never 0.
    pub mount: u64,
    /// None: a film that no server plays.
    pub play: Option<Arc<dyn Play>>,
    /// Without a plan: the stream of the file whose pictures are drawn.
    pub stream: Option<i32>,
    /// FFmpeg reads the film, and so can hand over its pictures.
    pub is_ffmpeg: bool,
    /// The play's one recovery from a failure is spent.
    pub has_recovered: bool,
    pub panel: Panel,
    pub style: Style,
    /// Else a text waits a moment for the style that the server knows.
    pub is_style_read: bool,
}

/// What the player does for the subtitle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Started {
    /// The FFmpeg source hands over this stream's pictures under the token.
    pub pictures: Option<PicturesInFile>,
    pub needs_new_plan: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PicturesInFile {
    pub stream: i32,
    pub token: u64,
}

pub(super) struct Mount<C> {
    pub number: u64,
    pub play: Option<Arc<dyn Play>>,
    pub plan: Option<PlanSubtitle>,
    pub is_ffmpeg: bool,
    /// It opened and plays its plan.
    pub is_open: bool,
    pub pictures: Option<PicturesInFile>,
    /// The first reason why the film's own track can't be drawn, by its name in the log.
    pub failure: Option<&'static str>,
    pub decoder: Option<Decoder<C>>,
}

impl<L: DrawingLayer> PlayerSubtitles<L> {
    /// A new mount, before its source is made. What an earlier one showed has been cleared.
    pub fn start(&mut self, start: Start, moment: &Moment) -> Started {
        self.close_mount();
        self.mount = Some(Mount {
            number: start.mount,
            play: None,
            plan: None,
            is_ffmpeg: start.is_ffmpeg,
            is_open: false,
            pictures: None,
            failure: None,
            decoder: None,
        });
        self.take_start(start, moment);
        Started {
            pictures: self.mount.as_ref().and_then(|mount| mount.pictures),
            needs_new_plan: false,
        }
    }

    /// The film goes on through the same source with another subtitle, which must not need a new one
    /// ([`Drawn::needs_new_source`]).
    pub fn change_track(&mut self, start: Start, moment: &Moment) -> Started {
        if !self.is_mounted(start.mount) {
            return Started::default();
        }
        let has_recovered = start.has_recovered;
        self.clear();
        self.take_start(start, moment);
        let needs_new_plan = self.recover(has_recovered);
        self.adopt_captions(moment);
        self.push_clock(moment, true);
        Started {
            pictures: None,
            needs_new_plan,
        }
    }

    pub(super) fn is_mounted(&self, number: u64) -> bool {
        self.mount
            .as_ref()
            .is_some_and(|mount| mount.number == number)
    }

    /// The mount plays on, and no failure of it waits.
    pub(super) fn plays(&self, moment: &Moment) -> bool {
        moment.mount != 0 && self.is_mounted(moment.mount)
    }

    fn take_start(&mut self, start: Start, moment: &Moment) {
        self.panel = start.panel;
        self.style = start.style;
        self.texts.is_style_read = start.is_style_read;
        let plan = start.play.as_ref().and_then(|play| play.subtitle());
        let drawn = match (&plan, start.stream) {
            (Some(plan), _) => plan.drawn.clone(),
            (None, Some(stream)) => Drawn::InFile(stream),
            (None, None) => Drawn::Nothing,
        };
        if let Some(mount) = &mut self.mount {
            mount.play = start.play;
            mount.plan = plan;
            mount.failure = None;
        }
        self.draw(drawn, moment);
    }

    fn draw(&mut self, drawn: Drawn, moment: &Moment) {
        // Of no use to any other subtitle.
        self.texts.keep_only(&drawn);
        match drawn {
            Drawn::Nothing => {}
            Drawn::Text(file) => self.start_text(file, moment),
            Drawn::Pictures(address) => self.start_windows(address, moment),
            Drawn::InFile(stream) => self.start_in_file(stream, moment),
            Drawn::Unplayable(why) => {
                self.log(&format!(
                    "player: subtitles failed stage=embedded plan_{why}"
                ));
                self.note_failure(match why {
                    "delivery" => "plan_delivery",
                    _ => "plan_stream_index",
                });
            }
        }
    }

    /// The mount's source goes. Its captions end first, so that the source's last packets find no decoder.
    pub fn close_mount(&mut self) {
        self.stop_loads();
        self.mount = None;
    }
}
