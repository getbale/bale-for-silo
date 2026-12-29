//! Subtitle files of text: fetched with their fonts, and read into the layer once it is known how they are to look. One that
//! can't be loaded is asked for once more after a while, as windows of pictures are (behavior-spec PL-13).

use std::sync::Arc;

use super::drawn::{Drawn, TextFile};
use super::layer::{CLOSED, DrawingLayer, Overlay, Style};
use super::loads::{Running, Waiting};
use super::overlay::UNAVAILABLE;
use super::play::{Cancel, FetchError};
use super::results::Outcome;
use super::{Moment, PlayerSubtitles};
use crate::pgs_schedule::retry_after_ms;
use crate::subtitle_stage::{FetchOutcome, StageStatus, StagedSubtitle};

/// How long a text waits for the style that the server knows. After that it comes up in the last one known.
const STYLE_WAIT_MS: i64 = 3000;

#[derive(Default)]
pub(super) struct Texts {
    pub is_style_read: bool,
    /// Kept for the next mount that draws the same file.
    pub kept: Option<Kept>,
    /// The file whose fonts the overlay has.
    pub fonts_added: Option<TextFile>,
    coming: Option<Coming>,
}

pub(super) struct Kept {
    file: TextFile,
    pub(super) staged: Arc<StagedSubtitle>,
}

/// The text that the plan draws, until a worker reads it into the layer.
struct Coming {
    file: TextFile,
    wait: Wait,
    /// It couldn't be loaded before. If it can't be now either, the film goes on without it.
    is_second_try: bool,
}

enum Wait {
    /// For the server.
    Fetch(u64, Arc<Cancel>),
    /// For the style, until this time of the console.
    Style(i64),
    /// For its turn.
    Turn,
    /// To be asked for once more, at this time of the console.
    SecondTry(i64),
}

/// What a worker reads into an overlay.
pub(super) struct TextInWork {
    file: TextFile,
    staged: Arc<StagedSubtitle>,
    generation: u64,
    mount: u64,
    overlay: u64,
    adds_fonts: bool,
    is_second_try: bool,
}

impl Texts {
    pub fn stop(&mut self) {
        if let Some(Coming {
            wait: Wait::Fetch(_, cancel),
            ..
        }) = self.coming.take()
        {
            cancel.cancel();
        }
    }

    pub fn keep_only(&mut self, drawn: &Drawn) {
        let is_drawn =
            |kept: &mut Kept| matches!(drawn, Drawn::Text(file) if file.is_same_as(&kept.file));
        if !self.kept.as_mut().is_some_and(is_drawn) {
            self.kept = None;
        }
    }
}

impl<L: DrawingLayer> PlayerSubtitles<L> {
    pub(super) fn start_text(&mut self, file: TextFile, moment: &Moment) {
        if self.texts.kept.is_some() {
            return self.wait_for_style(file, false, moment);
        }
        self.fetch_text(file, false);
    }

    fn fetch_text(&mut self, file: TextFile, is_second_try: bool) {
        let Some(play) = self.mount.as_ref().and_then(|mount| mount.play.clone()) else {
            return;
        };
        let cancel = Arc::new(Cancel::default());
        let (fetched, stop) = (file.clone(), cancel.clone());
        let number = self.start_job(move |owed| {
            owed.give(Outcome::Text(play.fetch_text(&fetched, &stop)));
        });
        self.texts.coming = Some(Coming {
            file,
            wait: Wait::Fetch(number, cancel),
            is_second_try,
        });
    }

    fn text_failed(&mut self, file: TextFile, was_second_try: bool, moment: &Moment) {
        if !was_second_try && self.plays(moment) {
            self.texts.coming = Some(Coming {
                file,
                wait: Wait::SecondTry(retry_after_ms(moment.now_ms)),
                is_second_try: true,
            });
        }
    }

    /// Of the tick. The track is still the one that is chosen: another one, or another mount, ends the wait.
    pub(super) fn try_text_again(&mut self, moment: &Moment) {
        if !self.plays(moment) {
            return;
        }
        let is_due =
            |coming: &mut Coming| matches!(coming.wait, Wait::SecondTry(at) if moment.now_ms >= at);
        if let Some(coming) = self.texts.coming.take_if(is_due) {
            self.fetch_text(coming.file, true);
        }
    }

    pub(super) fn finish_text_fetch(
        &mut self,
        number: u64,
        fetched: Result<FetchOutcome, FetchError>,
        moment: &Moment,
    ) {
        let coming = &mut self.texts.coming;
        let is_ours =
            |coming: &mut Coming| matches!(coming.wait, Wait::Fetch(fetch, _) if fetch == number);
        let Some(coming) = coming.take_if(is_ours) else {
            return;
        };
        let (file, is_second_try) = (coming.file, coming.is_second_try);
        let fetched = match fetched {
            Ok(fetched) => fetched,
            Err(FetchError(result)) => {
                self.log_failure("fetch", result);
                return self.text_failed(file, is_second_try, moment);
            }
        };
        if fetched.font_error.status != StageStatus::Ok {
            // The text still comes up, in the console's own fonts.
            self.log_failure("fonts", FetchError::from(fetched.font_error).0);
        }
        if self.plays(moment) {
            self.texts.kept = Some(Kept {
                file: file.clone(),
                staged: Arc::new(fetched.staged),
            });
            self.wait_for_style(file, is_second_try, moment);
        }
    }

    fn wait_for_style(&mut self, file: TextFile, is_second_try: bool, moment: &Moment) {
        self.texts.coming = Some(Coming {
            file,
            wait: Wait::Style(moment.now_ms + STYLE_WAIT_MS),
            is_second_try,
        });
        self.stop_waiting_for_style(moment);
    }

    /// How texts and captions look, once the server was asked. If it gave no answer it is the last style known.
    pub fn set_style(&mut self, style: Style, moment: &Moment) {
        self.style = style;
        self.texts.is_style_read = true;
        self.stop_waiting_for_style(moment);
    }

    pub(super) fn stop_waiting_for_style(&mut self, moment: &Moment) {
        let is_style_read = self.texts.is_style_read;
        if let Some(coming) = &mut self.texts.coming
            && let Wait::Style(until) = coming.wait
            && (is_style_read || moment.now_ms >= until)
        {
            coming.wait = Wait::Turn;
            self.load(Waiting::Text, moment);
        }
    }

    /// Its turn has come.
    pub(super) fn load_text(&mut self, moment: &Moment) -> Option<(u64, Running)> {
        let coming = self.texts.coming.take()?;
        let (file, is_second_try) = (coming.file, coming.is_second_try);
        let staged = self.texts.kept.as_ref()?.staged.clone();
        if !self.plays(moment) {
            return None;
        }
        let Some(overlay) = self.ensure_overlay() else {
            self.log_failure("load", UNAVAILABLE);
            return None;
        };
        let has_fonts = |added: &TextFile| added.is_same_as(&file);
        let adds_fonts = !self.texts.fonts_added.as_ref().is_some_and(has_fonts);
        let work = TextInWork {
            file,
            staged: staged.clone(),
            generation: self.generation,
            mount: moment.mount,
            overlay: overlay.number,
            adds_fonts,
            is_second_try,
        };
        let (format, style) = (work.file.format, self.style.clone());
        let number = self.start_job(move |owed| {
            // One that the layer refuses is no reason to stop: the text then comes up in another font.
            for font in staged.fonts().iter().filter(|_| adds_fonts) {
                if overlay.call(|overlay| overlay.add_font(&font.name, &font.data)) == CLOSED {
                    break;
                }
            }
            let load = |overlay: &L::Overlay| overlay.load_text(format, staged.text(), &style);
            owed.give(Outcome::Loaded(overlay.call(load)));
        });
        Some((number, Running::Text(work)))
    }

    pub(super) fn finish_text(&mut self, text: TextInWork, result: i32, moment: &Moment) {
        let overlay = self.overlay.clone();
        let Some(overlay) = overlay.filter(|overlay| overlay.number == text.overlay) else {
            return;
        };
        if text.adds_fonts {
            self.texts.fonts_added = Some(text.file.clone());
        }
        if self.generation != text.generation || moment.mount != text.mount {
            // The film's mount changed after its own clear. The next one's track comes after this.
            overlay.call(|overlay| overlay.clear());
            return;
        }
        if result < 0 {
            self.log_failure("load", result);
            if !text.is_second_try {
                // It may have come broken: the server is asked for it, not the memory.
                self.texts.kept = None;
            }
            return self.text_failed(text.file, text.is_second_try, moment);
        }
        self.show_from(text.file.origin, moment);
        self.log(&format!(
            "player: subtitles mode={} format={} fonts={} bytes={}",
            text.file.mode,
            text.file.format_name(),
            text.staged.fonts().len(),
            text.staged.text().len()
        ));
    }
}
