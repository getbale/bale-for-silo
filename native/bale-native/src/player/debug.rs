//! What the debug server reads of a visit and sets in it. Only in test builds (`debug-probes`); the C functions are in
//! `debug_abi.rs`.

use std::rc::Rc;
use std::sync::Arc;

use bale_app::debug_server::going::Player;
use bale_app::debug_server::playing::{Reads, Said};
use bale_app::debug_server::screen;
use bale_app::debug_server::stage::Notice;
use bale_app::debug_server::suboverlay::{Drawn, Subtitles};
use bale_app::player_face::PlayerFace;
use bale_app::player_face::debug::{self as rules, PaneKey};
use bale_app::player_flow::debug::{Hang, ProbedFile, Switches};
use bale_app::player_flow::described::Comes;
use bale_app::player_flow::errors::Trouble;
use bale_app::player_flow::order::{Answer, Number};
use bale_app::player_host::debug_file;
use bale_app::window::keys::Key;
use bale_core::api::Stop;
use bale_core::catalog::title::Title;
use bale_core::film_reader::FilmReader;
use bale_core::player_subtitles::Moment;

use super::controls::FaceWork;
use super::visit::Visit;
use super::{on_screen, visit, with};
use crate::abi::{E_HANDLE, debug_server};
use crate::film;
use crate::film::file_probe;

/// `ERROR_INVALID_STATE`: no film plays that a subtitle could be drawn over.
const NO_FILM: i32 = 0x8007_139F_u32.cast_signed();

/// The texts that can be read.
#[derive(Clone, Copy)]
pub enum Text {
    /// The skip pill's marks.
    SkipMarkers,
    /// `where`'s line about the film.
    Playback,
    /// The plan's word for how the film is delivered.
    Delivery,
    /// What there is to know of a file that plays without a server.
    Diagnostics,
    Captions,
    AudioTracks,
    StartBudget,
    SeekWatchdog,
    Buffering,
    HdrOutput,
    /// What the subtitles' layer counts.
    Subtitles,
}

/// Whether there is a player on screen, and not only its place.
pub fn is_there() -> bool {
    on_screen().is_some()
}

/// What the player on screen says of itself for `where`. The rows are there only `with_rows`: they take a reading of the film.
pub fn shown(with_rows: bool) -> Option<screen::Player> {
    let visit = visit(on_screen()?)?;
    visit
        .at_once(|visit| visit.describe(with_rows))
        .or_else(|| Some(screen::Player::default()))
}

/// What the player on screen says of this.
pub fn says(what: Reads) -> Said {
    let Some(visit) = on_screen().and_then(visit) else {
        return Said::NoPlayer;
    };
    let text = match what {
        Reads::Captions => Text::Captions,
        Reads::AudioTracks => Text::AudioTracks,
        Reads::StartBudget => Text::StartBudget,
        Reads::SeekWatchdog => Text::SeekWatchdog,
        Reads::Buffering => Text::Buffering,
        Reads::Subtitles => Text::Subtitles,
    };
    let read = visit.at_once(|visit| visit.read_text(text)).flatten();
    read.map_or(Said::Nothing, Said::This)
}

/// For a key that this player had no use for. True: it was the pane's.
pub fn pane_key(player: u64, key: Key) -> bool {
    let is_used = with(player, |visit| {
        let is_up = visit.controls.read(PlayerFace::is_stats_pane_up) == Some(true);
        match rules::pane_key(key, is_up)? {
            PaneKey::PutsUpOrAway => _ = visit.at_once(|visit| visit.toggle_pane()),
            PaneKey::Scrolls(by) => visit.scroll_pane(by),
            PaneKey::Nothing => {}
        }
        Some(())
    });
    is_used.flatten().is_some()
}

/// The statistics of the player on screen, read anew. One that is at work has its last ones.
pub fn rows() -> Option<Vec<(String, String)>> {
    let visit = visit(on_screen()?)?;
    visit.at_once(|visit| visit.read_figures(true, false));
    Some(visit.rows())
}

/// The host hides other rows of the pane than before.
pub fn show_other_rows() {
    if let Some(visit) = on_screen().and_then(visit) {
        visit.show_other_rows();
    }
}

/// The trace of the pictures that came late in the film that plays, which begins anew with `resets`. None: there is no player.
pub fn frame_trace(resets: bool) -> Option<String> {
    let visit = visit(on_screen()?)?;
    let film = visit.statistics.film().and_then(film::film);
    let frames = film.and_then(|film| film.frames());
    Some(frames.map_or_else(
        || "frame trace unavailable (no software video observer)\n".to_owned(),
        |frames| frames.trace(resets),
    ))
}

/// Draws a subtitle file over the film that plays, or takes all of them away. None: there is no player.
pub fn draw_subtitles(given: Option<&Subtitles>) -> Option<Drawn> {
    let visit = visit(on_screen()?)?;
    let hresult = visit.at_once(|visit| {
        given.map_or_else(
            || {
                visit.subtitles.clear();
                0
            },
            |given| visit.load_subtitles(given),
        )
    });
    let report = visit.at_once(|visit| visit.subtitles.report());
    Some(Drawn {
        // At work: it takes nothing now.
        hresult: hresult.unwrap_or(E_HANDLE),
        report: report.unwrap_or_default(),
    })
}

/// The player on screen, for a command that goes somewhere.
pub fn coming() -> Option<Player> {
    let visit = visit(on_screen()?)?;
    let read =
        visit.at_once(|visit| visit.flow(|flow, _| (flow.comes(), flow.debug_start_failure())));
    // One that is at work isn't there yet.
    let (comes, failure) = read.unwrap_or((Comes::NotYet, Default::default()));
    Some(Player {
        number: visit.number,
        comes,
        failure,
    })
}

/// The error and the pane of figures on the player on screen, as far as they are drawn.
pub fn drawn_texts() -> (Option<String>, Option<String>) {
    let Some(visit) = on_screen().and_then(visit) else {
        return (None, None);
    };
    let texts = visit.at_once(|visit| {
        let (error, is_error_drawn) = visit.error.read();
        let pane = visit.controls.read(PlayerFace::describe_stats_pane);
        let pane = pane.filter(|(is_drawn, _)| *is_drawn);
        (is_error_drawn.then_some(error), pane.map(|(_, pane)| pane))
    });
    texts.unwrap_or_default()
}

/// A notice with made-up content, on the player on screen.
pub fn show_sample_notice(notice: Notice) {
    tell_face(Box::new(move |face, now| {
        face.tell(now, |face, now| {
            match notice {
                Notice::Version => face.show_sample_version_notice(now.0.now_ms),
                Notice::Quality => face.show_sample_quality_notice(),
            }
            Vec::new()
        })
    }));
}

/// The controls are drawn anew, if they can be.
pub fn reset_layer() {
    tell_face(Box::new(|face, now| {
        face.tell(now, PlayerFace::reset_layer)
    }));
}

fn tell_face(work: FaceWork) {
    if let Some(visit) = on_screen().and_then(visit) {
        visit.tell_controls(work);
    }
}

impl Visit {
    fn describe(self: &Rc<Self>, with_rows: bool) -> screen::Player {
        let read = |text| self.read_text(text).unwrap_or_default();
        if with_rows {
            // As the film is now, not as it was at the last second.
            self.read_figures(true, false);
        }
        screen::Player {
            playback: read(Text::Playback),
            hdr_output: read(Text::HdrOutput),
            is_pane_up: self.controls.read(PlayerFace::is_stats_pane_up) == Some(true),
            rows: if with_rows { self.rows() } else { Vec::new() },
            error: self.error.read().0,
            skip_markers: self
                .read_text(Text::SkipMarkers)
                .unwrap_or_else(|| "none".to_owned()),
            captions: read(Text::Captions),
            delivery: self.read_text(Text::Delivery),
            diagnostics: read(Text::Diagnostics),
        }
    }

    /// None: there is nothing to say.
    pub fn read_text(self: &Rc<Self>, text: Text) -> Option<String> {
        match text {
            Text::SkipMarkers => self.controls.read(PlayerFace::describe_skip_markers),
            Text::HdrOutput => Some(self.hdr_output()),
            Text::Subtitles => Some(self.subtitles.report()),
            text => self.read_flow_text(text),
        }
    }

    fn read_flow_text(self: &Rc<Self>, text: Text) -> Option<String> {
        self.flow(|flow, turn| match text {
            Text::Playback => Some(flow.describe_playback(turn)),
            Text::Delivery => flow.delivery().map(str::to_owned),
            Text::Diagnostics => Some(flow.debug_diagnostics().to_owned()),
            Text::Captions => Some(flow.describe_captions(turn)),
            Text::AudioTracks => flow.describe_audio_tracks(),
            Text::StartBudget => Some(flow.describe_start_budget(turn.ms)),
            Text::SeekWatchdog => Some(flow.describe_seek_watchdog(turn.ms)),
            Text::Buffering => Some(flow.describe_quality(turn)),
            _ => None,
        })
    }

    // ---- The controls

    /// Puts the pane of figures up or away. True: it is up.
    pub fn toggle_pane(self: &Rc<Self>) -> Option<bool> {
        let is_up = self.enter_controls(|face, now| {
            face.wake();
            face.enter(now, false, PlayerFace::toggle_stats_pane)
        });
        self.is_pane_put_up(is_up == Some(true));
        is_up
    }

    pub(super) fn scroll_pane(self: &Rc<Self>, by: f64) {
        self.tell_controls(Box::new(move |face, now| {
            face.tell(now, |face, now| face.scroll_stats_pane(by, now))
        }));
    }

    // ---- The subtitles

    fn load_subtitles(self: &Rc<Self>, given: &Subtitles) -> i32 {
        let now: Moment = self.flow(|flow, turn| flow.moment(turn));
        let fonts = given.fonts.iter();
        let fonts: Vec<_> = fonts
            .map(|(name, data)| (name.as_str(), data.as_slice()))
            .collect();
        let script = given.script.as_bytes();
        let loaded = self
            .subtitles
            .load_by_hand(given.format, script, &fonts, &now);
        loaded.unwrap_or(NO_FILM)
    }

    // ---- What the flows ask in a test build

    pub(super) fn film_comes(&self) {
        debug_server::media::decoder_log().film_comes();
        self.measures_of_a_new_film();
    }

    /// As the attempt under way has them. The two limits count from the next mount and the next seek on.
    pub(super) fn switches(&self) -> Switches {
        let now = self.debug_settings().switches();
        let switches = self.attempts.with(|attempt| attempt.settings.switches());
        Switches {
            start_budget_ms: now.start_budget_ms,
            seek_watchdog_ms: now.seek_watchdog_ms,
            ..switches.unwrap_or_default()
        }
    }

    pub(super) fn take_hang(&self) -> Option<Hang> {
        debug_server::take_hang()
    }

    pub(super) fn take_seek_hang(&self) -> bool {
        debug_server::take_seek_hang()
    }

    /// The file of a debug play was read: this is its title.
    pub(super) fn take_debug_title(&self, title: Arc<Title>) {
        *self.title.borrow_mut() = Arc::clone(&title);
        self.controls.take_debug_title(title);
    }

    /// Of the film that plays, if rav1g was to decode it.
    pub(super) fn rav1g_trouble(&self) -> Option<String> {
        let asks = self.attempts.with(|attempt| attempt.asks_rav1g());
        if asks != Some(true) || !self.plays_av1() {
            return None;
        }
        let trouble = debug_server::media::decoder_log().rav1g().trouble()?;
        Some(format!("; rav1g={trouble}"))
    }

    pub(super) fn describe_captions(&self, film: Option<String>) -> String {
        self.subtitles.describe_captions(film.as_deref())
    }

    /// What the debug server's file is, or why it can't be played: FFmpeg looks into it, through the reader that then plays it.
    pub fn look_into_file(&self, number: Number, film: u64) {
        let reader = film::film(film).and_then(|film| film.reader());
        let address = self.file_address().map(str::to_owned);
        self.away(number, move |stop| {
            let no_file = || Trouble::impossible("No debug file plays.");
            let file = reader.as_ref().and_then(|reader| reader.file());
            let file = file.ok_or_else(no_file)?;
            let facts = file_probe::look(file_probe::packaged(), &FileBytes { file, stop });
            let probed = facts.map(|facts| {
                Some(ProbedFile {
                    title: debug_file::title(Some(&facts))?,
                    plan: debug_file::plan(address.as_deref()?, Some(&facts)),
                    words: facts.words(),
                })
            });
            Ok(Some(Answer::Probed(match probed {
                Ok(probed) => Ok(Box::new(probed.ok_or_else(no_file)?)),
                Err(why) => Err(why),
            })))
        });
    }

    fn file_address(&self) -> Option<&str> {
        let file = self.request.debug_file.as_ref()?;
        file.plan.stream.as_ref()?.url.as_deref()
    }
}

/// The file as its reader has it, until the question is over.
struct FileBytes<'a> {
    file: &'a FilmReader,
    stop: &'a Stop,
}

impl file_probe::Bytes for FileBytes<'_> {
    fn length(&self) -> u64 {
        self.file.length()
    }

    fn read(&self, position: u64, buffer: &mut [u8]) -> Option<usize> {
        if self.stop.is_stopped() {
            return None;
        }
        self.file.read(position, buffer).ok()
    }
}
