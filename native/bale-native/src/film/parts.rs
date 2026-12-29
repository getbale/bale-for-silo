//! What belongs to one film, on its worker thread. bale-core's `film_order` says in which order the parts open and close;
//! each part has a file of its own.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bale_core::api::Stop;
use bale_core::ffmpeginteropx_bindings::FFmpegMediaSource;
use bale_core::film_media::{Begin, MediaReader};
use bale_core::film_opening::{Opening, Question};
use bale_core::film_order::{Closes, Failure, Opens, Parts, ReadBy};
use bale_core::models::AudioTrack;
use bale_core::smoothness::SmoothnessMeter;
use windows::Media::Core::MediaStreamSource;
use windows::Media::Playback::MediaPlaybackItem;
use windows_core::Interface;

use super::controls::{self, Titles};
use super::device::{DeviceHold, RendererDevice};
#[cfg(feature = "debug-probes")]
use super::media_type::FormatWatch;
#[cfg(feature = "debug-probes")]
use super::probes::{FrameObserver, Tuning};
use super::running::Running;
use super::shared::{Closed, Pointer, Shared, lock};
use super::source::Bytes;
use super::worker::Command;

/// What a film's reader is opened with.
pub struct Reads {
    pub begin: Begin,
    /// The library that reads the film in Bale's place, and how far before the film's place it may start.
    pub packets: Option<(Pointer, f64)>,
    /// HuitzilAV's demuxers read a file, if they can (`film_packets.rs`).
    pub from_film_packets: bool,
}

/// What a film is opened with, but for its reader.
pub struct Wants {
    pub question: Question,
    pub opening: Opening,
    pub file: PlayingFile,
    pub titles: Titles,
    /// The film's own stream of pictures for the subtitles, and where they go.
    pub subtitles: Option<(i32, u64)>,
    /// Where the film's closed captions go. 0: nowhere.
    pub captions: u64,
    /// The title's place in seconds at which the film's clock begins.
    pub begins: f64,
    /// The visit's, for every film of it.
    pub meter: Arc<Mutex<SmoothnessMeter>>,
    #[cfg(feature = "debug-probes")]
    pub tuning: Tuning,
}

/// What the server's catalog knows of the file that plays.
#[derive(Clone, Debug, Default)]
pub struct PlayingFile {
    pub audio: Option<Vec<AudioTrack>>,
    /// None: the catalog doesn't know the file.
    pub videos: Option<i32>,
}

/// One film's parts, as far as it has them.
pub struct FilmParts {
    pub film: Arc<Shared>,
    pub reads: Option<Reads>,
    pub wants: Option<Wants>,
    /// Until the film has its picture, a cancel stops the reader at once.
    pub is_opening: Arc<AtomicBool>,
    pub bytes: Option<Bytes>,
    pub source: Option<FFmpegMediaSource>,
    /// The stream of a Dolby Vision film that is its picture.
    pub base_layer: Option<i32>,
    pub is_rav1g: bool,
    pub item: Option<MediaPlaybackItem>,
    pub samples: Option<MediaStreamSource>,
    pub device_hold: Option<DeviceHold>,
    device: Option<RendererDevice>,
    pub held_device: bool,
    /// The engine was reached: whatever fails from here on isn't the source's fault.
    pub was_engine: bool,
    pub running: Option<Running>,
    /// The audio track that FFmpegInteropX feeds into the engine's own.
    pub fed: Option<usize>,
    pub commands: Sender<Command>,
    #[cfg(feature = "debug-probes")]
    pub format_watch: Option<FormatWatch>,
    /// Until the engine has a clock for it.
    #[cfg(feature = "debug-probes")]
    pub observer: Option<FrameObserver>,
}

/// .NET's number for a call at the wrong time, which these failures always had.
pub const NOT_NOW: Failure = Failure::Refused {
    hresult: 0x8013_1509_u32.cast_signed(),
    is_network: false,
};

pub fn refused(error: windows_core::Error) -> Failure {
    Failure::refused(error.code().0)
}

impl FilmParts {
    pub fn new(film: Arc<Shared>, commands: Sender<Command>) -> Self {
        Self {
            film,
            reads: None,
            wants: None,
            is_opening: Arc::new(AtomicBool::new(true)),
            bytes: None,
            source: None,
            base_layer: None,
            is_rav1g: false,
            item: None,
            samples: None,
            device_hold: None,
            device: None,
            held_device: false,
            was_engine: false,
            running: None,
            fed: None,
            commands,
            #[cfg(feature = "debug-probes")]
            format_watch: None,
            #[cfg(feature = "debug-probes")]
            observer: None,
        }
    }

    /// The library that hands over packets, for as long as the film is read from it.
    pub fn packet_functions(&self) -> Option<Pointer> {
        let packets = self.reads.as_ref().and_then(|reads| reads.packets);
        packets.map(|(functions, _)| functions)
    }

    pub fn reader(&self) -> Option<Arc<MediaReader>> {
        lock(&self.film.reader).clone()
    }

    /// Only a file's reader can go back.
    pub fn is_forward_only(&self) -> bool {
        self.reader().is_some_and(|reader| reader.file().is_none())
    }

    fn open_reader(&self, by: ReadBy) -> Result<(), Failure> {
        let reads = self.reads.as_ref().ok_or(NOT_NOW)?;
        let stop = Arc::new(Stop::default());
        let stops = Arc::clone(&stop);
        self.film.cancel.when_cancelled(move || stops.stop());
        let begin = reads.begin.clone();
        let packets = reads.packets.filter(|_| by == ReadBy::Packets);
        let (film, began) = (Arc::clone(&self.film), Instant::now());
        let reader = self.film.cancel.aside("bale-film-reader", move || {
            let Some((api, tolerance)) = packets else {
                return MediaReader::open(&begin, &stop);
            };
            // SAFETY: the host's library stays loaded until the process ends.
            unsafe { MediaReader::open_packets(&begin, api.0, tolerance, &stop, &film.cancel) }
        });
        if let Some((_, tolerance)) = packets {
            let place = reads.begin.place;
            self.film
                .log(&packets_line(&reader, began, place, tolerance));
            if reader.is_err() && !self.film.cancel.is_cancelled() {
                self.film.refuses_packets();
            }
        }
        let reader = reader?;
        reader.stop_with(&self.film.cancel, Arc::clone(&self.is_opening));
        *lock(&self.film.reader) = Some(Arc::new(reader));
        Ok(())
    }

    fn open_controls(&self, wants: &Wants) {
        let (film, titles) = (Arc::clone(&self.film), wants.titles.clone());
        self.film
            .on_ui_thread(move || controls::open(&film, &titles));
    }

    fn close_engine(&mut self) {
        if let Some(mut running) = self.running.take() {
            running.end();
        }
        if let Some(session) = self.film.take_session() {
            for line in session.close().lines().filter(|line| !line.is_empty()) {
                self.film.log(&format!("engine: close {line}"));
            }
        }
        self.film.has_closed(Closed::Engine, self.held_device);
    }

    /// The item has the source of Media Foundation's, which FFmpegInteropX's own close doesn't reach.
    fn close_item(&mut self) {
        let Some(item) = self.item.take() else { return };
        let closed = item.Source().and_then(|source| source.Close());
        self.closed("item source", closed);
    }

    fn close_source(&mut self) {
        self.samples = None;
        self.film.forget_found();
        if let Some(source) = self.source.take() {
            self.closed("FFmpeg source", source.Close());
        }
    }

    fn close_bytes(&mut self) {
        if let Some(bytes) = self.bytes.take() {
            self.closed("streams", bytes.close());
        }
    }

    fn closed(&self, part: &str, closed: windows_core::Result<()>) {
        if let Err(error) = closed {
            let code = error.code().0;
            self.film
                .log(&format!("player: dispose {part} hr=0x{code:08X}"));
        }
    }
}

fn packets_line(
    reader: &Result<MediaReader, Failure>,
    began: Instant,
    place: f64,
    tolerance: f64,
) -> String {
    match reader {
        Ok(reader) => {
            let landed = reader.landed().unwrap_or_default();
            format!(
                "player: packet source open ms={} target={} tolerance={tolerance:.0} position={} landed={}",
                began.elapsed().as_millis(),
                thousandths(place),
                thousandths(landed.starts_at),
                thousandths(landed.landed)
            )
        }
        Err(failure) => format!("player: packet source open hr=0x{:08X}", failure.hresult()),
    }
}

/// With as many decimals as it needs, three at most.
fn thousandths(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

impl Parts for FilmParts {
    fn open(&mut self, step: Opens) -> Result<(), Failure> {
        if let Opens::Reader(by) = step {
            return self.open_reader(by);
        }
        // Back in its place whatever happens, so that a film that failed can still say what it was.
        let wants = self.wants.take().ok_or(NOT_NOW)?;
        let went = match step {
            Opens::Reader(_) => Ok(()),
            Opens::Source => self.open_source(&wants),
            Opens::BaseLayer => self.find_base_layer(&wants),
            Opens::Streams => self.read_streams(&wants),
            Opens::Decoders => self.check_decoders(&wants),
            Opens::Item => self.make_item(),
            Opens::OutputGuard => self.guard_output(&wants),
            Opens::RendererDevice => self.hold_device(),
            Opens::Buffer => self.set_buffer(&wants),
            Opens::SystemControls => {
                self.open_controls(&wants);
                Ok(())
            }
            Opens::Engine => self.open_engine(&wants),
            Opens::Picture => self.select_picture(),
            Opens::Sound => self.select_sound(&wants),
            Opens::Place => self.go_to_place(&wants),
        };
        self.wants = Some(wants);
        went
    }

    fn close(&mut self, step: Closes) {
        match step {
            Closes::TakeRendererDevice => {
                self.device = self.device_hold.take().and_then(DeviceHold::take);
                self.held_device = self.device.is_some();
            }
            Closes::OutputGuard => {
                self.film.flush_guard();
                drop(self.film.take_guard());
                #[cfg(feature = "debug-probes")]
                {
                    self.format_watch = None;
                    self.observer = None;
                    let frames = lock(&self.film.frames).take();
                    if let Some(frames) = frames {
                        frames.end();
                    }
                }
            }
            Closes::Engine => self.close_engine(),
            Closes::SystemControls => {
                let film = self.film.number;
                self.film.on_ui_thread(move || controls::close(film));
            }
            Closes::Reader => {
                // The host may still ask for its figures.
                if let Some(reader) = self.reader() {
                    reader.close();
                }
            }
            Closes::Item => self.close_item(),
            Closes::Source => self.close_source(),
            Closes::Streams => self.close_bytes(),
            Closes::RendererDevice => drop(self.device.take()),
        }
    }

    fn has_no_media(&self) -> bool {
        self.reader().is_some_and(|reader| reader.has_no_media())
    }
}

/// The address of an object, for a function of another library that borrows it.
pub fn address(object: &impl Interface) -> *mut std::ffi::c_void {
    object.as_raw()
}

impl FilmParts {
    /// The film has its picture. From here on its engine closes before anything has to stop reading.
    pub fn has_opened(&self) {
        self.is_opening.store(false, Ordering::Release);
    }
}
