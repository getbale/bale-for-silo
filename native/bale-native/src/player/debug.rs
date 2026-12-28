//! What the debug server reads of a visit and sets in it. Only in test builds (`debug-probes`); the C functions are in
//! `debug_abi.rs`.

use std::rc::Rc;
use std::sync::Arc;

use bale_app::debug_server::going::Player;
use bale_app::debug_server::playing::{Reads, Said};
use bale_app::debug_server::screen;
use bale_app::player_face::PlayerFace;
use bale_app::player_flow::debug::{Hang, ProbedFile, Switches};
use bale_app::player_flow::described::Comes;
use bale_app::player_flow::errors::Trouble;
use bale_app::player_flow::order::{Answer, Number};
use bale_app::player_host::Ask;
use bale_app::player_host::debug_file::{self, FileFacts};
use bale_core::catalog::title::Title;
use bale_core::player_subtitles::Moment;

use super::controls::FaceWork;
use super::visit::Visit;
use super::{on_screen, visit};
use crate::abi::debug_server;

/// `ERROR_INVALID_STATE`: no film plays that a subtitle could be drawn over.
const NO_FILM: i32 = 0x8007_139F_u32.cast_signed();

/// The texts that can be read, by C#'s number for each (`PlayerDebugText`).
#[derive(Clone, Copy)]
pub enum Text {
    /// How the pane of figures is drawn, "true" or "false" in front.
    Pane,
    /// The skip pill's marks.
    SkipMarkers,
    /// `where`'s line about the film.
    Playback,
    /// The error that shows, or showed last, with "true" in front if it is drawn.
    Error,
    /// The plan's word for how the film is delivered.
    Delivery,
    /// What there is to know of a file that plays without a server.
    Diagnostics,
    /// Why a start failed: a status and a text, on a line each.
    Failure,
    /// Whether the play is there: "not yet", "there" or "failed".
    Comes,
    Captions,
    AudioTracks,
    StartBudget,
    SeekWatchdog,
    Buffering,
    HdrOutput,
    Subtitles,
    /// What the visit opened with: the title, and the version of it on a line of its own, "auto" when nobody chose one.
    Plays,
}

impl Text {
    pub fn of(number: u32) -> Option<Self> {
        const ALL: [Text; 16] = [
            Text::Pane,
            Text::SkipMarkers,
            Text::Playback,
            Text::Error,
            Text::Delivery,
            Text::Diagnostics,
            Text::Failure,
            Text::Comes,
            Text::Captions,
            Text::AudioTracks,
            Text::StartBudget,
            Text::SeekWatchdog,
            Text::Buffering,
            Text::HdrOutput,
            Text::Subtitles,
            Text::Plays,
        ];
        ALL.get(number as usize).copied()
    }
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
    };
    let read = visit.at_once(|visit| visit.read_text(text)).flatten();
    read.map_or(Said::Nothing, Said::This)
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
            rows: if with_rows {
                self.statistics.rows()
            } else {
                Vec::new()
            },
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
            Text::Pane => {
                let (is_drawn, pane) = self.controls.read(PlayerFace::describe_stats_pane)?;
                Some(format!("{is_drawn} {pane}"))
            }
            Text::SkipMarkers => self.controls.read(PlayerFace::describe_skip_markers),
            Text::Error => {
                let (message, is_drawn) = self.error.read();
                Some(format!("{is_drawn} {message}"))
            }
            Text::HdrOutput => Some(self.hdr_output()),
            Text::Subtitles => Some(self.subtitles.report()),
            Text::Plays => {
                let file = self.request.launch.file_id.as_deref();
                let title = self.title.borrow();
                Some(format!("{}\n{}", title.content_id, file.unwrap_or("auto")))
            }
            text => self.read_flow_text(text),
        }
    }

    fn read_flow_text(self: &Rc<Self>, text: Text) -> Option<String> {
        self.flow(|flow, turn| match text {
            Text::Playback => Some(flow.describe_playback(turn)),
            Text::Delivery => flow.delivery().map(str::to_owned),
            Text::Diagnostics => Some(flow.debug_diagnostics().to_owned()),
            Text::Failure => {
                let (status, body) = flow.debug_start_failure();
                Some(format!("{status}\n{body}"))
            }
            Text::Comes => {
                let word = match flow.comes() {
                    Comes::NotYet => "not yet",
                    Comes::IsThere => "there",
                    Comes::Failed => "failed",
                };
                Some(word.to_owned())
            }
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
        self.enter_controls(|face, now| {
            face.wake();
            face.enter(now, false, PlayerFace::toggle_stats_pane)
        })
    }

    /// The pane's rows, a label and a value each.
    pub fn fill_pane(self: &Rc<Self>, rows: Vec<(String, String)>) {
        let fill: FaceWork =
            Box::new(|face, now| face.tell(now, |face, now| face.fill_stats_pane(rows, now)));
        // The figures come from inside a step, which goes on first.
        self.tell_controls(fill);
    }

    // ---- The subtitles

    pub fn load_subtitles(
        self: &Rc<Self>,
        format: u32,
        script: &[u8],
        fonts: &[(&str, &[u8])],
    ) -> i32 {
        let now: Moment = self.flow(|flow, turn| flow.moment(turn));
        let loaded = self.subtitles.load_by_hand(format, script, fonts, &now);
        loaded.unwrap_or(NO_FILM)
    }

    // ---- What the flows ask in a test build

    pub(super) fn film_comes(&self) {
        self.host.ask(&Ask::FilmComes);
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
        let trouble = self.debug_settings().rav1g_trouble?;
        Some(format!("; rav1g={trouble}"))
    }

    pub(super) fn describe_captions(&self, film: Option<String>) -> String {
        self.subtitles.describe_captions(film.as_deref())
    }

    /// What the page read of the debug server's file, or why it can't be played.
    pub fn probed(self: &Rc<Self>, number: Number, facts: Result<FileFacts, String>) {
        let answer = match facts.map(|facts| self.probed_file(&facts)) {
            Ok(Some(file)) => Answer::Probed(Ok(Box::new(file))),
            Ok(None) => Answer::Failed(Trouble::impossible("No debug file plays.")),
            Err(reason) => Answer::Probed(Err(reason)),
        };
        self.answer(number, answer);
    }

    fn probed_file(&self, facts: &FileFacts) -> Option<ProbedFile> {
        let file = self.request.debug_file.as_ref()?;
        let address = file.plan.stream.as_ref()?.url.as_deref()?;
        Some(ProbedFile {
            title: debug_file::title(Some(facts))?,
            plan: debug_file::plan(address, Some(facts)),
            words: facts.words(),
        })
    }
}
