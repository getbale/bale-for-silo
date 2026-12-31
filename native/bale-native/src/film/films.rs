//! The films that are open, by their numbers, as the host asks for them on the UI thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, LazyLock, Mutex};

#[cfg(feature = "debug-probes")]
use bale_app::film_measures::picture_memory::PictureMemory;
use bale_core::catalog::title::Title;
use bale_core::film_media::MediaReader;
use bale_core::film_opening::{Opening, Question};
use bale_core::film_order::{Turn, Turns};
use bale_core::smoothness::SmoothnessMeter;
use serde::Deserialize;
use ui::win::UiThread;
use windows::UI::Composition::ContainerVisual;

use super::controls::{self, Titles};
use super::figures::Figures;
#[cfg(feature = "debug-probes")]
use super::frame_reader::FrameReader;
use super::parts::{PlayingFile, Reads, Wants};
use super::picture;
#[cfg(feature = "debug-probes")]
use super::probes::Tuning;
use super::shared::{Listener, Moment, Shared, lock};
use super::worker::{self, Command};

/// One film, from its reader's opening to the host's close.
#[derive(Clone)]
pub struct Film {
    pub shared: Arc<Shared>,
    commands: Sender<Command>,
    /// What the host asked before it opened the film.
    asked: Arc<Mutex<Option<Asked>>>,
}

struct Asked {
    question: Question,
    opening: Opening,
    file: PlayingFile,
}

/// What the host knows only as the film opens.
#[derive(Deserialize)]
pub struct OpenRequest {
    pub title: String,
    pub subtitle: Option<String>,
    /// The film's own stream of pictures for the subtitles, and where they go. 0: nowhere.
    pub subtitle_stream: Option<i32>,
    pub subtitle_token: u64,
    pub caption_token: u64,
    pub begins: f64,
    #[cfg(feature = "debug-probes")]
    pub tuning: Tuning,
}

/// The film's place on the screen: a visual of the page's, and its size in pixels.
pub struct Screen {
    pub place: ContainerVisual,
    pub size: (u32, u32),
}

static FILMS: LazyLock<Mutex<HashMap<u64, Film>>> = LazyLock::new(Mutex::default);

/// The next place in the queue of the films that close.
pub fn turn() -> Turn {
    static TURNS: LazyLock<Arc<Turns>> = LazyLock::new(Arc::default);
    TURNS.take()
}

/// A film that has nothing yet. Its number is never 0 and never comes twice: the subtitles know their film by it as well.
/// None: there is no thread for it.
pub fn create(listener: Arc<dyn Listener>) -> Option<u64> {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let ui = UiThread::current().ok()?;
    let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    let shared = Arc::new(Shared::new(number, listener, ui));
    let film = Film {
        commands: worker::start(&shared)?,
        shared,
        asked: Arc::default(),
    };
    lock(&FILMS).insert(number, film);
    Some(number)
}

/// None: there is no such film any more.
pub fn film(number: u64) -> Option<Film> {
    lock(&FILMS).get(&number).cloned()
}

/// Ends the film, whatever it is doing. The host hears no more news of it; [`Listener::closed`] tells it how far the close
/// is. Whether the next mount has to go without the library that hands over packets.
pub fn close(number: u64) -> Option<bool> {
    let film = lock(&FILMS).remove(&number)?;
    let shared = &film.shared;
    shared.shut();
    picture::let_go(number);
    #[cfg(feature = "debug-probes")]
    shared.count_memory(PictureMemory::goes);
    film.send(Command::Close(turn()));
    let reader = film.reader();
    if let Some(repaired) = reader.as_ref().and_then(|reader| reader.packets_repaired()) {
        shared.log(&format!("player: packet source repaired {repaired}"));
    }
    if let Some(reader) = reader.filter(|reader| reader.packets_failed()) {
        let state = reader.packets_state().unwrap_or_default();
        shared.log(&format!("player: packet source refused ({state})"));
        shared.refuses_packets();
    }
    Some(shared.has_refused_packets())
}

impl Film {
    /// Opens the reader at once, before the host knows everything else.
    pub fn read(&self, reads: Reads) {
        self.send(Command::Read(Box::new(reads)));
    }

    /// Settles what the film will be opened with, and gives what `read` finds in that.
    pub fn ask<T>(&self, question: Question, title: &Title, read: impl FnOnce(&Opening) -> T) -> T {
        let opening = question.answer(title.versions());
        let answer = read(&opening);
        let file = title.version(question.file.as_deref());
        let file = file.map(|file| PlayingFile {
            audio: file.audio_tracks.clone(),
            videos: Some(file.video_tracks.as_ref().map_or(0, Vec::len) as i32),
        });
        *lock(&self.asked) = Some(Asked {
            question,
            opening,
            file: file.unwrap_or_default(),
        });
        answer
    }

    /// Everything but the reader, up to the first picture. False: nobody has asked how.
    pub fn open(
        &self,
        request: OpenRequest,
        meter: Arc<Mutex<SmoothnessMeter>>,
        screen: Screen,
    ) -> bool {
        let asked = lock(&self.asked).take();
        let Some(Asked {
            question,
            opening,
            file,
        }) = asked
        else {
            return false;
        };
        self.shared.set_size(screen.size.0, screen.size.1);
        picture::show_in(self.shared.number, screen.place);
        let token = request.subtitle_token;
        self.send(Command::Open(Box::new(Wants {
            question,
            opening,
            file,
            titles: Titles {
                title: request.title,
                subtitle: request.subtitle,
            },
            subtitles: request.subtitle_stream.map(|stream| (stream, token)),
            captions: request.caption_token,
            begins: request.begins,
            meter,
            #[cfg(feature = "debug-probes")]
            tuning: request.tuning,
        })));
        true
    }

    /// The size of the film's place in pixels.
    pub fn resize(&self, width: u32, height: u32) {
        self.shared.set_size(width, height);
        self.send(Command::Resize);
    }

    /// The film counts as playing or paused from here on. Whether it didn't before.
    pub fn play(&self, plays: bool) -> bool {
        let (asked, changes) = self.shared.asks(plays);
        self.send(if plays {
            Command::Play(asked)
        } else {
            Command::Pause(asked)
        });
        if changes {
            // The engine only confirms it, so no news of it follows.
            controls::show(&self.shared, self.shared.runs());
        }
        changes
    }

    /// In player seconds. The film counts as being there from here on.
    pub fn seek(&self, target: f64) {
        self.shared.goes_to(Some(target.max(0.0)));
        self.send(Command::Seek(target));
    }

    pub fn choose_audio(&self, planned: i64) {
        self.send(Command::Audio(planned));
    }

    /// Ends an opening, and leaves the film to its close.
    pub fn interrupt(&self) {
        self.shared.cancel.cancel();
    }

    pub fn moment(&self) -> Moment {
        self.shared.moment()
    }

    pub fn figures(&self) -> Figures {
        self.shared.figures()
    }

    pub fn reader(&self) -> Option<Arc<MediaReader>> {
        lock(&self.shared.reader).clone()
    }

    /// The film has its picture, in surfaces of bale_gpu's format: their memory counts from here on.
    #[cfg(feature = "debug-probes")]
    pub fn has_picture(&self, format: u32) {
        let size = self.shared.size();
        self.shared
            .count_memory(|memory| memory.comes(format, size));
    }

    /// Whoever reads its frames.
    #[cfg(feature = "debug-probes")]
    pub fn frames(&self) -> Option<Arc<FrameReader>> {
        lock(&self.shared.frames).clone()
    }

    fn send(&self, command: Command) {
        // Its thread only ends with its close.
        let _ = self.commands.send(command);
    }
}
