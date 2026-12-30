//! The visit's films, each with a thread of its own (`crate::film`): what they are told, and what they say.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
#[cfg(feature = "debug-probes")]
use std::sync::Mutex;

use bale_app::player_face::facts::Media as Plays;
use bale_app::player_face::headline;
use bale_app::player_flow::films::{
    AudioPick, Button, FilmNews, FilmNow, FilmStart, ForwardReads, Reads,
};
use bale_app::player_flow::order::{Event, FilmOrder, FilmParts};
use bale_app::player_host::Ask;
#[cfg(feature = "debug-probes")]
use bale_core::film_media::NoOwner;
use bale_core::film_media::{Begin, Login, Media, ReaderFigures};
use bale_core::film_opening::StreamKind;
use bale_core::film_order::{Failure, watch::Runs};
use bale_core::route::RouteDecision;
use ui::win::UiThread;
use windows::UI::Composition::ContainerVisual;

use super::visit::{Happened, Visit};
use super::{happen, with};
use crate::app_log;
#[cfg(feature = "debug-probes")]
use crate::debug_server::media::decoder_log;
use crate::film::notice::{self, News, Picked};
use crate::film::{self, Closed, Film, Listener, Moment, OpenRequest, Pointer, Screen};

/// The page has no element for the picture, or the film was never asked how it opens.
const NO_PICTURE: Failure = Failure::Refused {
    hresult: 0x8000_FFFF_u32.cast_signed(),
    is_network: false,
};
/// The plan names nothing that can be read.
const NOTHING_TO_READ: Failure = Failure::Refused {
    hresult: 0x8007_0057_u32.cast_signed(),
    is_network: false,
};

/// How this console opens a film.
#[derive(Clone, Debug, Default)]
pub struct Decided {
    pub route: RouteDecision,
    pub stream: Option<StreamKind>,
    /// rav1g is to decode it.
    #[cfg(feature = "debug-probes")]
    pub is_rav1g: bool,
    /// The processor decodes it, or rav1g does.
    #[cfg(feature = "debug-probes")]
    pub is_software: bool,
    /// bale_gpu's number for the format of its pictures.
    #[cfg(feature = "debug-probes")]
    pub format: u32,
    /// FFmpeg reads it, and could be set up for it.
    #[cfg(feature = "debug-probes")]
    pub has_settings: bool,
}

#[derive(Default)]
struct Mounted {
    decided: Option<Decided>,
    /// What its opening waits with until the page has an element for its picture.
    parts: Option<FilmParts>,
    /// Everything after its reader was asked to open.
    has_player: bool,
    /// It has a picture and a size.
    is_open: bool,
    /// The memory of its pictures counts.
    #[cfg(feature = "debug-probes")]
    is_counted: bool,
    #[cfg(feature = "debug-probes")]
    waits: Waits,
    /// The frame rate that it had at its close, and then how smoothly it played: its thread reads that.
    #[cfg(feature = "debug-probes")]
    end: Arc<Mutex<End>>,
}

/// How often and how long it waited for its bytes.
#[cfg(feature = "debug-probes")]
#[derive(Clone, Copy, Default)]
struct Waits {
    count: i64,
    seconds: f64,
    since: Option<f64>,
}

#[cfg(feature = "debug-probes")]
#[derive(Default)]
struct End {
    meter: Option<Arc<Mutex<bale_core::smoothness::SmoothnessMeter>>>,
    frame_rate: Option<f64>,
    smooth: Option<bale_core::smoothness::NativeSmoothnessSnapshot>,
}

#[derive(Default)]
pub struct Films {
    open: RefCell<HashMap<u64, Mounted>>,
    closing: Cell<usize>,
    /// The film on the page.
    shown: Cell<Option<u64>>,
}

impl Films {
    fn with<T>(&self, film: u64, work: impl FnOnce(&mut Mounted) -> T) -> Option<T> {
        self.open.borrow_mut().get_mut(&film).map(work)
    }

    /// Every film is closed, and said so.
    pub fn are_gone(&self) -> bool {
        self.open.borrow().is_empty() && self.closing.get() == 0
    }

    /// (0, 0) until it is known.
    pub fn picture_size(&self) -> (u32, u32) {
        let shown = self.shown.get();
        let film = shown.filter(|film| self.with(*film, |film| film.is_open) == Some(true));
        let moment = film.and_then(film::film).map(|film| film.moment());
        moment.map_or((0, 0), |moment| (moment.width, moment.height))
    }

    pub fn decide(&self, film: u64, decided: Decided) {
        self.with(film, |mounted| mounted.decided = Some(decided));
    }

    pub fn decided(&self, film: u64) -> Option<Decided> {
        self.with(film, |mounted| mounted.decided.clone()).flatten()
    }

    pub fn has_player(&self, film: u64) -> bool {
        self.with(film, |mounted| mounted.has_player) == Some(true)
    }

    #[cfg(feature = "debug-probes")]
    pub fn has_opened(&self, film: u64) -> bool {
        self.with(film, |mounted| mounted.is_open) == Some(true)
    }

    /// How often it waited for its bytes, and for how many seconds.
    #[cfg(feature = "debug-probes")]
    pub fn waits(&self, film: u64) -> (i64, f64) {
        let waits = self.with(film, |mounted| mounted.waits).unwrap_or_default();
        let now = waits.since.map_or(0.0, |since| film::seconds() - since);
        (waits.count, waits.seconds + now.max(0.0))
    }
}

pub fn now(film: u64) -> FilmNow {
    let Some(film) = film::film(film) else {
        return FilmNow::default();
    };
    let Moment {
        position,
        duration,
        width,
        height,
        runs,
        is_rav1g,
        ..
    } = film.moment();
    FilmNow {
        media: match runs {
            Runs::Opening => Plays::Opening,
            Runs::Buffering => Plays::Buffering,
            Runs::Playing => Plays::Playing,
            Runs::Paused => Plays::Paused,
        },
        position,
        duration,
        width,
        height,
        is_rav1g,
        packets_may_be_the_reason: (film.reader())
            .is_some_and(|reader| reader.packets_may_be_the_reason()),
    }
}

pub fn reads(film: u64) -> Reads {
    let Some(reader) = film::film(film).and_then(|film| film.reader()) else {
        return Reads::default();
    };
    let count = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
    match reader.figures() {
        ReaderFigures::File(stats) => Reads {
            has_given_up: reader.last_read_failed(),
            forward: None,
            downloaded: Some(count(stats.downloaded_bytes)),
        },
        ReaderFigures::Forward(stats) => Reads {
            has_given_up: false,
            forward: Some(ForwardReads {
                is_complete: stats.completed != 0,
                has_broken: stats.faulted != 0,
                has_no_media: stats.no_media != 0,
                transferred: count(stats.transfer_bytes),
                transfer_us: count(stats.transfer_us),
            }),
            downloaded: Some(count(stats.downloaded_bytes)),
        },
    }
}

impl Visit {
    /// 0: there is no thread for it. Such a film never opens, and closes at once.
    pub fn new_film(&self) -> u64 {
        #[cfg(feature = "debug-probes")]
        let end = Arc::<Mutex<End>>::default();
        let listener = Hears {
            visit: self.number,
            ui: self.ui.clone(),
            #[cfg(feature = "debug-probes")]
            end: Arc::clone(&end),
        };
        let Some(number) = film::create(Arc::new(listener)) else {
            return 0;
        };
        let mounted = Mounted {
            #[cfg(feature = "debug-probes")]
            end,
            ..Mounted::default()
        };
        self.films.open.borrow_mut().insert(number, mounted);
        number
    }

    pub fn tell_film(&self, number: u64, order: FilmOrder) {
        let film = film::film(number);
        match (order, film) {
            (FilmOrder::Read(start), Some(film)) => self.read_film(number, &film, &start),
            (FilmOrder::Open(parts), Some(_)) => self.open_film(number, parts),
            (FilmOrder::Read(_) | FilmOrder::Open(_), None) => {
                self.film_fails(number, Failure::OUT_OF_THREADS);
            }
            (FilmOrder::Seek(place), Some(film)) => film.seek(place),
            (FilmOrder::ChooseAudio(track), Some(film)) => film.choose_audio(track.into()),
            (FilmOrder::Interrupt, Some(film)) => film.interrupt(),
            (FilmOrder::Close, _) => self.close_film(number),
            (FilmOrder::Seek(_) | FilmOrder::ChooseAudio(_) | FilmOrder::Interrupt, None) => {}
        }
    }

    fn film_fails(&self, film: u64, failure: Failure) {
        self.note(Happened::Flow(Event::Film(
            film,
            FilmNews::NotOpened {
                failure,
                was_engine: false,
            },
        )));
    }

    // ---- Opening

    /// HuitzilAV's demuxers read this file, until one of the attempt's films was refused or failed. H.264, HEVC and AV1 only:
    /// the engine refuses the rest, and FFmpeg would open those films later than it could. What a file of the debug server
    /// holds isn't known yet: the engine looks.
    fn reads_film_packets(&self, media: &Media) -> bool {
        let wanted = self
            .attempts
            .with(|attempt| !attempt.refuses_packets && !attempt.ffmpeg_reads_files());
        wanted == Some(true)
            && media.kind == StreamKind::File
            && (matches!(media.video_codec.as_deref(), Some("h264" | "hevc" | "av1"))
                || self.request.is_debug_file())
    }

    fn read_film(&self, number: u64, film: &Film, start: &FilmStart) {
        let Some((media, login)) = self.media(start) else {
            return self.film_fails(number, NOTHING_TO_READ);
        };
        #[cfg(feature = "debug-probes")]
        let (packets, older) = (
            self.packets(media.kind),
            self.attempts
                .with(|attempt| attempt.settings.tuning.older_reader),
        );
        #[cfg(not(feature = "debug-probes"))]
        let (packets, older) = (None::<(Pointer, f64)>, None);
        let from_film_packets = older.flatten().is_none() && self.reads_film_packets(&media);
        film.read(film::Reads {
            begin: Begin {
                media,
                login,
                place: start.place,
                look_ahead: start.needed_to,
                older: older.flatten(),
            },
            packets,
            from_film_packets,
        });
    }

    fn media(&self, start: &FilmStart) -> Option<(Media, Arc<dyn Login>)> {
        #[cfg(feature = "debug-probes")]
        if let Some(file) = self.request.debug_file.as_ref().filter(|_| start.play == 0) {
            let address = file.plan.stream.as_ref()?.url.clone()?;
            return Some((Media::debug_file(address, &file.plan), Arc::new(NoOwner)));
        }
        let viewer = &self.questions.prepared()?.viewer;
        let connection = viewer.connection();
        let (plan, _) = viewer.playing(start.play)?;
        let media = Media::of(&plan, connection.address())?;
        Some((media, connection))
    }

    /// The page makes an element for it and calls back with the visual in there ([`Self::show_film`]).
    fn open_film(&self, number: u64, parts: FilmParts) {
        self.films.with(number, |mounted| {
            mounted.parts = Some(parts);
            mounted.has_player = true;
        });
        self.films.shown.set(Some(number));
        #[cfg(feature = "debug-probes")]
        if self.films.decided(number).is_some_and(|film| film.is_rav1g) {
            decoder_log().rav1g_comes();
        }
        film::ffmpeg_log::begin();
        self.host.ask(&Ask::ShowPicture { film: number });
        let is_left = self
            .films
            .with(number, |mounted| mounted.parts.take().is_some());
        if is_left == Some(true) {
            self.film_fails(number, NO_PICTURE);
        }
    }

    /// The film opens everything after its reader and shows in `place`. False: nobody waits for that.
    pub fn show_film(&self, number: u64, place: ContainerVisual, size: (u32, u32)) -> bool {
        let parts = self.films.with(number, |mounted| mounted.parts.take());
        let (Some(Some(parts)), Some(film)) = (parts, film::film(number)) else {
            return false;
        };
        let title = self.title.borrow().clone();
        let is_episode = title.kind == "episode";
        let (subtitle_stream, subtitle_token) = parts.pictures.unzip();
        #[cfg(feature = "debug-probes")]
        let tuning = self.tuning(number);
        let request = OpenRequest {
            title: headline(&title).to_owned(),
            subtitle: is_episode.then(|| title.title.clone()),
            subtitle_stream,
            subtitle_token: subtitle_token.unwrap_or_default(),
            caption_token: parts.captions,
            begins: parts.begins_at,
            #[cfg(feature = "debug-probes")]
            tuning,
        };
        let meter = self.attempts.with(|attempt| Arc::clone(&attempt.meter));
        let screen = Screen { place, size };
        let is_asked = meter.is_some_and(|meter| film.open(request, meter, screen));
        if !is_asked {
            self.film_fails(number, NO_PICTURE);
        }
        is_asked
    }

    // ---- The end

    fn close_film(&self, number: u64) {
        #[cfg(feature = "debug-probes")]
        let frame_rate = self.frame_rate();
        self.statistics.unmounts(number);
        let mounted = self.films.open.borrow_mut().remove(&number);
        let Some(mounted) = mounted else {
            return self.note(Happened::Flow(Event::FilmClosed(number)));
        };
        if mounted.has_player {
            #[cfg(feature = "debug-probes")]
            self.attempts.with(|attempt| {
                *lock(&mounted.end) = End {
                    meter: Some(Arc::clone(&attempt.meter)),
                    frame_rate,
                    smooth: None,
                };
            });
            let shown = self.films.shown.get();
            self.films.shown.set(shown.filter(|shown| *shown != number));
            self.host.ask(&Ask::HidePicture { film: number });
        }
        self.films.closing.update(|closing| closing + 1);
        let refuses_packets = film::close(number);
        if refuses_packets == Some(true) {
            self.attempts.with(|attempt| attempt.refuses_packets = true);
        }
        if refuses_packets.is_none() {
            self.film_closed(number);
        }
    }

    fn film_closed(&self, number: u64) {
        self.films
            .closing
            .update(|closing| closing.saturating_sub(1));
        self.note(Happened::Flow(Event::FilmClosed(number)));
    }
}

#[cfg(feature = "debug-probes")]
fn lock(end: &Mutex<End>) -> std::sync::MutexGuard<'_, End> {
    end.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

// ---- What a film says

/// The visit's ears at one film.
struct Hears {
    visit: u64,
    ui: UiThread,
    #[cfg(feature = "debug-probes")]
    end: Arc<Mutex<End>>,
}

impl Listener for Hears {
    fn log(&self, lines: &str) {
        app_log::lines(lines);
    }

    fn hear(&self, film: u64, news: News) {
        if let Some(news) = self.news(film, news) {
            happen(self.visit, Event::Film(film, news));
            #[cfg(feature = "debug-probes")]
            with(self.visit, |visit| visit.note_picture(film));
        }
    }

    fn closed(&self, film: u64, closed: Closed, held_device: bool) {
        #[cfg(feature = "debug-probes")]
        if closed == Closed::Engine {
            self.read_smoothness();
        }
        if closed != Closed::Everything {
            return;
        }
        #[cfg(feature = "debug-probes")]
        let end = std::mem::take(&mut *lock(&self.end));
        let visit = self.visit;
        self.ui.post(move || {
            with(visit, |visit| {
                #[cfg(feature = "debug-probes")]
                visit.log_end(&end, held_device);
                #[cfg(not(feature = "debug-probes"))]
                let _ = held_device;
                visit.film_closed(film);
                visit.carry_on();
            });
        });
    }
}

impl Hears {
    /// What the flows hear of it. None: it is something for this side.
    fn news(&self, film: u64, news: News) -> Option<FilmNews> {
        Some(match news {
            News::ReaderOpened { starts_at } => FilmNews::ReaderOpened { starts_at },
            News::Opened { subtitles } => {
                with(self.visit, |visit| {
                    visit.films.with(film, |mounted| mounted.is_open = true);
                });
                FilmNews::Opened { subtitles }
            }
            News::NotOpened {
                failure,
                was_engine,
            } => FilmNews::NotOpened {
                failure,
                was_engine,
            },
            News::Broke => FilmNews::Broke,
            News::WrongPicture => FilmNews::WrongPicture,
            News::Runs => FilmNews::Runs,
            News::PictureSize => FilmNews::PictureSize,
            News::SeekLanded => FilmNews::SeekLanded,
            News::SeekRefused(hresult) => FilmNews::SeekRefused(hresult),
            News::Ended => FilmNews::Ended,
            News::Button(button) => FilmNews::Button(match button {
                notice::Button::Play => Button::Play,
                notice::Button::Pause => Button::Pause,
                notice::Button::Forward => Button::Forward,
                notice::Button::Back => Button::Back,
            }),
            News::Audio(picked) => FilmNews::Audio(match picked {
                Picked::Plays { is_fed } => AudioPick::Plays { is_fed },
                Picked::Reopens { from } => AudioPick::Reopens {
                    from: i32::try_from(from).ok(),
                },
                Picked::Failed(failure) => AudioPick::Failed {
                    is_decoder: matches!(
                        failure,
                        Failure::Audio {
                            decoder_unsupported: true
                        }
                    ),
                },
            }),
            News::WaitBegan(at) => {
                self.note_wait(film, at, true);
                return None;
            }
            News::WaitEnded(at) => {
                self.note_wait(film, at, false);
                return None;
            }
        })
    }

    #[cfg(not(feature = "debug-probes"))]
    fn note_wait(&self, _: u64, _: f64, _: bool) {}

    /// The news has the time of its own, so that a busy UI thread doesn't make a wait longer.
    #[cfg(feature = "debug-probes")]
    fn note_wait(&self, film: u64, at: f64, begins: bool) {
        with(self.visit, |visit| {
            let now = visit.at_once(|visit| visit.flow(|flow, turn| flow.moment(turn).mount));
            if now != Some(film) {
                return;
            }
            visit.films.with(film, |mounted| {
                let waits = &mut mounted.waits;
                if begins && waits.since.is_none() {
                    waits.count += 1;
                    waits.since = Some(at);
                } else if let Some(since) = waits.since.take_if(|_| !begins) {
                    waits.seconds += (at - since).max(0.0);
                }
            });
        });
    }
}

#[cfg(feature = "debug-probes")]
mod debug {
    use std::sync::PoisonError;

    use bale_app::player_stats::smoothness_summary;

    use super::*;
    use crate::film::Tuning;

    /// How far before its place an attempt's first film may start: that saves the segment in between. A seek, a skip or a
    /// reconnect lands as exactly as it can.
    const PACKETS_RESUME_TOLERANCE: f64 = 6.0;

    impl Hears {
        /// The next film goes on with this meter, maybe before an old decoder has shut down.
        pub(super) fn read_smoothness(&self) {
            let mut end = lock(&self.end);
            let frame_rate = end.frame_rate;
            let smooth = end.meter.take().map(|meter| {
                let mut meter = meter.lock().unwrap_or_else(PoisonError::into_inner);
                meter.read(film::seconds(), frame_rate)
            });
            end.smooth = smooth;
        }
    }

    impl Visit {
        /// `packet-source on`: a library reads this playlist and hands over its packets.
        pub(super) fn packets(&self, kind: StreamKind) -> Option<(Pointer, f64)> {
            if kind != StreamKind::Hls {
                return None;
            }
            let found = self.attempts.with(|attempt| {
                let wanted = attempt.settings.packets.clone();
                let wanted = wanted.filter(|_| !attempt.refuses_packets)?;
                if wanted.functions == 0 {
                    attempt.refuses_packets = true;
                    return Some(Err(wanted.detail));
                }
                let had_packets = std::mem::replace(&mut attempt.had_packets, true);
                let tolerance = if had_packets {
                    0.0
                } else {
                    PACKETS_RESUME_TOLERANCE
                };
                let functions = std::ptr::with_exposed_provenance_mut(wanted.functions as usize);
                Some(Ok((Pointer(functions), tolerance)))
            });
            found
                .flatten()?
                .inspect_err(|detail| {
                    self.host
                        .write(&format!("player: packet source unavailable ({detail})"));
                })
                .ok()
        }

        pub(super) fn tuning(&self, film: u64) -> Tuning {
            let has_settings = self
                .films
                .decided(film)
                .is_some_and(|film| film.has_settings);
            let tuning = self.attempts.with(|attempt| {
                // Once per attempt the log has the settings.
                let is_new = has_settings && !attempt.is_tuning_told;
                attempt.is_tuning_told |= is_new;
                let tuning = attempt.settings.tuning.clone();
                Tuning {
                    is_debug_file: self.request.is_debug_file(),
                    reopens_for_dolby: !tuning.keeps_dolby_open,
                    frame_log: tuning.frame_log,
                    decoder: tuning.decoder,
                    tone_map: tuning.tone_map,
                    color_info: tuning.color_info,
                    is_new,
                    older_reader: tuning.older_reader,
                }
            });
            tuning.unwrap_or_default()
        }

        /// The memory of the pictures counts from the first one on.
        pub(super) fn note_picture(&self, film: u64) {
            let is_new = self.films.with(film, |mounted| {
                mounted.is_open && !std::mem::replace(&mut mounted.is_counted, true)
            });
            if is_new == Some(true)
                && let Some(decided) = self.films.decided(film)
                && let Some(film) = film::film(film)
            {
                film.has_picture(decided.format);
            }
        }

        pub(super) fn log_end(&self, end: &End, held_device: bool) {
            if let Some(smooth) = &end.smooth {
                let (begins, ends) = smoothness_summary(smooth);
                let counts = decoder_log().counts();
                let line = counts.smoothness_line(&begins, &ends, end.frame_rate);
                self.host.write(&line);
            }
            let device = if held_device {
                "released"
            } else {
                "unavailable"
            };
            self.host.write(&format!(
                "player resources: mount released=player,item-source,ffmpeg,streams,observer,video-presenter \
                 renderer_device={device}"
            ));
        }
    }
}
