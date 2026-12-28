//! The player's subtitles: what the plan has the client draw, and how it comes to the screen. Text files are fetched with
//! their fonts and drawn at the film's clock, pictures come from the file that plays or from the server window by window,
//! and closed captions are found in the video itself.
//!
//! A failure here never stops the film: it goes on without subtitles. Nothing says an address, a text or a font's name.
//!
//! One [`PlayerSubtitles`] lives as long as the player's page. Everything about it changes on the UI thread. Only what
//! takes long, fetching, reading a text and decoding pictures, is a worker's job, and what the worker brings is of use only
//! while the film that it was for still plays.

pub mod address;
pub mod captions;
pub mod clock;
pub mod drawn;
mod in_file;
pub mod layer;
pub mod layout;
mod loads;
mod mount;
mod overlay;
pub mod play;
#[cfg(any(test, feature = "debug-probes"))]
pub mod probes;
mod results;
pub mod served_play;
mod style;
mod text;
mod windows;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use captions::CaptionChoice;
use clock::ClockPush;
use layer::{Cover, DrawingLayer, Shared, Style};
use layout::Panel;
use loads::Loads;
use mount::Mount;
pub use mount::{PicturesInFile, Start, Started};
use results::{Owed, Results};
use text::Texts;
use windows::Windows;

/// What a worker does. It may not run at all, if there is no thread for it.
pub type Job = Box<dyn FnOnce() + Send>;

/// The player's page and the console, as subtitles need them.
pub struct Host {
    /// A line for the log. From any thread.
    pub log: Arc<dyn Fn(&str) + Send + Sync>,
    /// Runs a job away from the UI thread.
    pub work: Box<dyn Fn(Job)>,
    /// A job is done: [`PlayerSubtitles::step`] is then to be called on the UI thread. From any thread.
    pub wake: Box<dyn Fn() + Send + Sync>,
}

/// Where the film is as the player asks for something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// The mount that plays or opens. 0 while there is none, also when it failed and another comes.
    pub mount: u64,
    /// The console's clock in milliseconds.
    pub now_ms: i64,
    /// Seconds of the film.
    pub position: f64,
    /// The pictures move, at this rate.
    pub is_playing: bool,
    pub rate: f64,
    /// A seek runs, so the position is about to jump.
    pub is_seeking: bool,
    /// Where the source's own times begin in the film: 0 for the original, later for a stream that the server cut.
    pub timeline_offset: f64,
}

pub struct PlayerSubtitles<L: DrawingLayer> {
    layer: L,
    log: Arc<dyn Fn(&str) + Send + Sync>,
    work: Box<dyn Fn(Job)>,
    results: Arc<Results<L::Window>>,
    /// The last number given to an overlay or a job.
    last_number: u64,
    /// Made by the first track that needs it: a film without subtitles costs no device.
    overlay: Option<Shared<L::Overlay>>,
    clock: ClockPush,
    panel: Panel,
    cover: Cover,
    style: Style,
    /// The time of the film at which the drawn track's own times begin.
    origin: f64,
    /// Goes up with every clear: a load that began before it must not leave its track on the screen.
    generation: u64,
    /// The last token under which pictures were bound.
    picture_token: u64,
    mount: Option<Mount<L::Captions>>,
    texts: Texts,
    windows: Option<Windows>,
    loads: Loads,
    captions: CaptionChoice,
}

impl<L: DrawingLayer> PlayerSubtitles<L> {
    pub fn new(layer: L, host: Host) -> Self {
        PlayerSubtitles {
            layer,
            log: host.log,
            work: host.work,
            results: Arc::new(Results::new(host.wake)),
            last_number: 0,
            overlay: None,
            clock: ClockPush::default(),
            panel: Panel::default(),
            cover: overlay::UNCOVERED,
            style: Style::default(),
            origin: 0.0,
            generation: 0,
            picture_token: 0,
            mount: None,
            texts: Texts::default(),
            windows: None,
            loads: Loads::default(),
            captions: CaptionChoice::default(),
        }
    }

    fn log(&self, line: &str) {
        (self.log)(line);
    }

    /// Never the failure's own words: they can hold an address or a part of the file.
    fn log_failure(&self, stage: &str, result: i32) {
        self.log(&format!(
            "player: subtitles failed stage={stage} hr=0x{result:08X}"
        ));
    }

    /// The number of a job that a worker now does.
    fn start_job(&mut self, job: impl FnOnce(Owed<L::Window>) + Send + 'static) -> u64
    where
        L::Window: Send,
    {
        self.last_number += 1;
        let owed = Owed {
            results: self.results.clone(),
            number: self.last_number,
            outcome: results::Outcome::Broken,
        };
        (self.work)(Box::new(move || job(owed)));
        self.last_number
    }
}

impl<L: DrawingLayer> Drop for PlayerSubtitles<L> {
    /// The captions' decoder goes before the overlay on which it draws.
    fn drop(&mut self) {
        self.close_mount();
        self.drop_layer(false);
    }
}
