//! A film's own thread. It does everything that takes time, one after another, and looks at the engine in between.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use bale_core::film_order::{Asked, Failure, FilmOrder, ReadBy, Turn};
use bale_core::windows_threads;

use super::notice::News;
use super::parts::{FilmParts, Reads, Wants};
use super::shared::{Closed, Shared};

pub enum Command {
    /// The reader first, before the host knows everything else.
    Read(Reads),
    Open(Box<Wants>),
    Play(Asked),
    Pause(Asked),
    /// In player seconds.
    Seek(f64),
    Resize,
    /// The file's audio track with this place in the catalog.
    Audio(i64),
    /// FFmpegInteropX has answered whether it feeds the track.
    Fed {
        index: usize,
        is_fed: bool,
    },
    Close(Turn),
}

/// As often as the host has always heard of its film.
const LOOK: Duration = Duration::from_millis(100);

struct Worker {
    film: Arc<Shared>,
    parts: FilmParts,
    order: FilmOrder,
    by: ReadBy,
    /// Its code has failed, so the engine isn't looked at any more.
    is_broken: bool,
}

/// None: there is no thread for it.
pub fn start(film: &Arc<Shared>) -> Option<Sender<Command>> {
    let (sends, commands) = channel();
    let (film, sends_too) = (Arc::clone(film), sends.clone());
    let work = move || {
        let _ = windows_threads::join();
        let parts = FilmParts::new(Arc::clone(&film), sends_too);
        let mut worker = Worker {
            film,
            parts,
            order: FilmOrder::default(),
            by: ReadBy::Ffmpeg,
            is_broken: false,
        };
        let turn = worker.run(&commands);
        worker.close(turn);
    };
    let name = "bale-film".to_owned();
    let started = thread::Builder::new().name(name).spawn(work);
    started.is_ok().then_some(sends)
}

impl Worker {
    /// Until the close is asked for.
    fn run(&mut self, commands: &Receiver<Command>) -> Turn {
        let mut looks = Instant::now() + LOOK;
        loop {
            let command = if self.order.is_open() && !self.is_broken {
                commands.recv_timeout(looks.saturating_duration_since(Instant::now()))
            } else {
                commands.recv().map_err(RecvTimeoutError::from)
            };
            let command = match command {
                Ok(Command::Close(turn)) => return turn,
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                // Can't be: the parts have a sender of their own.
                Err(RecvTimeoutError::Disconnected) => return super::films::turn(),
            };
            if command.is_none() {
                looks = Instant::now() + LOOK;
            }
            // Nobody wants to hear more of it, and the close is on its way.
            if self.film.cancel.is_cancelled() && self.order.is_open() {
                continue;
            }
            let went = catch_unwind(AssertUnwindSafe(|| self.obey(command)));
            if went.is_err() {
                self.is_broken = true;
                self.fails(Failure::Panicked);
            }
        }
    }

    fn obey(&mut self, command: Option<Command>) {
        let is_open = self.order.is_open();
        match command {
            Some(Command::Read(reads)) => self.read(reads),
            Some(Command::Open(wants)) => self.open(wants),
            Some(Command::Fed { index, is_fed }) if is_open => self.parts.was_fed(index, is_fed),
            Some(Command::Audio(planned)) if is_open => self.parts.choose_audio(planned),
            Some(Command::Resize) => self.parts.resize(),
            Some(Command::Close(_)) => {}
            command => self.runs(command),
        }
    }

    fn runs(&mut self, command: Option<Command>) {
        let Some(running) = self.parts.running.as_mut() else {
            return;
        };
        match command {
            Some(Command::Play(asked)) => running.play(asked),
            Some(Command::Pause(asked)) => running.pause(asked),
            Some(Command::Seek(target)) => {
                if let Err(refused) = running.seek(target) {
                    self.film.tell(News::SeekRefused(refused));
                }
            }
            _ => running.look(),
        }
        #[cfg(feature = "debug-probes")]
        (self.parts.format_watch).take_if(|watch| watch.is_done());
    }

    fn read(&mut self, reads: Reads) {
        let by = match reads.packets {
            Some(_) => ReadBy::Packets,
            None => ReadBy::Ffmpeg,
        };
        self.parts.reads = Some(reads);
        match (self.order).read(&mut self.parts, &self.film.cancel, by) {
            Ok(by) => {
                self.by = by;
                let reader = self.parts.reader();
                let starts_at = reader.map_or(0.0, |reader| reader.starts_at());
                self.film.tell(News::ReaderOpened { starts_at });
            }
            Err(failure) => self.fails(failure),
        }
    }

    fn open(&mut self, wants: Box<Wants>) {
        let by = match wants.opening.source {
            Some(_) => self.by,
            None => ReadBy::Windows,
        };
        self.parts.wants = Some(*wants);
        let opened = (self.order).open(&mut self.parts, &self.film.cancel, by);
        let subtitles = opened.and_then(|()| {
            let wants = self.parts.wants.as_ref();
            wants.map_or(Ok(Vec::new()), |wants| self.parts.subtitle_streams(wants))
        });
        match subtitles {
            Ok(subtitles) => {
                self.parts.has_opened();
                #[cfg(feature = "debug-probes")]
                self.parts.read_track_format();
                self.film.tell(News::Opened {
                    subtitles,
                    is_rav1g: self.parts.is_rav1g,
                });
                // Who decodes can change once samples flow.
                self.film.refresh();
            }
            Err(failure) => {
                if failure == Failure::PacketsRefused {
                    self.film.refuses_packets();
                }
                self.fails(failure);
            }
        }
    }

    fn fails(&self, failure: Failure) {
        self.film.flush_guard();
        self.film.tell(News::NotOpened {
            failure,
            was_engine: self.parts.was_engine,
        });
    }

    fn close(mut self, turn: Turn) {
        (self.order).close(&mut self.parts, &self.film.cancel, turn);
        let held_device = self.parts.held_device;
        self.film.has_closed(Closed::Everything, held_device);
    }
}
