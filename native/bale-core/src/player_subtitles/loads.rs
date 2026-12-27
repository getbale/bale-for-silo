//! What is read into the drawing layer: one thing at a time, in the order it came. So a load that was overtaken can be
//! cleared away before the next one's track comes up, and several seeks in a row never have several windows in memory.

use std::collections::VecDeque;

use super::layer::DrawingLayer;
use super::play::FetchError;
use super::results::{Done, Outcome};
use super::text::TextInWork;
use super::{Moment, PlayerSubtitles};
use crate::subtitle_stage::StagedSubtitle;

#[derive(Default)]
pub(super) struct Loads {
    pub waiting: VecDeque<Waiting>,
    /// What a worker reads now, by its job's number.
    running: Option<(u64, Running)>,
}

pub(super) enum Waiting {
    /// The text that text.rs keeps.
    Text,
    /// The window that windows.rs loads under this number.
    Window(u64, StagedSubtitle),
    Captions,
}

pub(super) enum Running {
    Text(TextInWork),
    /// The window's number there.
    Window(u64),
}

impl<L: DrawingLayer> PlayerSubtitles<L> {
    pub(super) fn load(&mut self, next: Waiting, moment: &Moment) {
        self.loads.waiting.push_back(next);
        self.load_next(moment);
    }

    /// Captions are ready at once, and a load whose film is gone does nothing: then comes the one after it.
    fn load_next(&mut self, moment: &Moment) {
        while self.loads.running.is_none() {
            let Some(next) = self.loads.waiting.pop_front() else {
                return;
            };
            self.loads.running = match next {
                Waiting::Text => self.load_text(moment),
                Waiting::Window(number, data) => self.decode_window(number, data),
                Waiting::Captions => {
                    self.draw_captions(moment);
                    None
                }
            };
        }
    }

    /// Takes what the workers have done. Called on the UI thread after every wake.
    pub fn step(&mut self, moment: &Moment) {
        for done in self.results.take() {
            self.finish(done, moment);
        }
        self.load_next(moment);
    }

    fn finish(&mut self, Done { number, outcome }: Done<L::Window>, moment: &Moment) {
        let running = self
            .loads
            .running
            .take_if(|(running, _)| *running == number);
        match (running, outcome) {
            (Some((_, Running::Text(text))), Outcome::Loaded(result)) => {
                self.finish_text(text, result, moment);
            }
            (Some((_, Running::Text(text))), _) => {
                self.finish_text(text, FetchError::BROKEN.0, moment);
            }
            (Some((_, Running::Window(window))), Outcome::Decoded(pictures)) => {
                self.finish_window(window, pictures, moment);
            }
            (Some((_, Running::Window(window))), _) => self.finish_window(window, None, moment),
            (None, Outcome::Text(fetched)) => self.finish_text_fetch(number, fetched, moment),
            (None, Outcome::Window(fetched)) => self.finish_window_fetch(number, fetched, moment),
            (None, _) => {
                self.finish_text_fetch(number, Err(FetchError::BROKEN), moment);
                self.finish_window_fetch(number, Err(FetchError::BROKEN), moment);
            }
        }
    }
}
