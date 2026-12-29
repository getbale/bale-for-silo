//! Does what the flows order, one thing after the other.

use bale_app::player_face::request::Request;
use bale_app::player_flow::order::Order;
use bale_app::player_host::Ask;

use super::super::app_abi::window::connection;
use super::session;
use super::visit::Visit;
#[cfg(feature = "debug-probes")]
use crate::film;
use crate::film::holders;

impl Visit {
    /// Nothing here calls the flows back but with what is noted for later.
    pub fn carry_order(&self, order: Order) {
        match order {
            Order::Log(line) => self.host.write(&line),
            Order::Ask(number, question) => self.ask(number, *question),
            Order::CallOff(number) => self.questions.call_off(number),
            Order::Film(film, order) => self.tell_film(film, order),
            Order::NotePlace(place) => self.note_place(place),
            Order::Controls(request) => self.do_for_controls(request),
            Order::Reply(number, status, body) => self.reply(number, &status, &body),
            order => self.carry_plain_order(order),
        }
    }

    fn carry_plain_order(&self, order: Order) {
        match order {
            Order::BeginAttempt(_) => {
                self.statistics.forget();
                self.begin_attempt();
            }
            Order::EndAttempt(_) => self.statistics.forget(),
            Order::BeginHeadStart(number) => session::begin_head_start_as(number),
            Order::BeginNextHeadStart(number) => {
                self.controls.outputs_changed();
                session::begin_head_start_as(number);
            }
            Order::WarmConnection => session::warm_connection(),
            Order::SetDisplayActive(is_active) => self.set_display_active(is_active),
            Order::MediaStarts => connection::film(true),
            Order::MediaEnds => connection::film(false),
            Order::ShowError(message) => self.show_error(message),
            Order::HideError => self.hide_error(),
            Order::ClearPageName => self.clear_page_name(),
            Order::RunClock(runs) => self.run_clock(runs),
            Order::CloseControls => self.close_controls(),
            Order::CloseSubtitles => self.subtitles.close(),
            Order::HideVersionNotice => self.hide_version_notice(),
            Order::Toast(words) => self.toast(words),
            Order::TitleChanged => self.title_changed(),
            Order::TracksSaved(write) => self.tracks_saved(&write),
            Order::LeaveWindow => self.leave_window(),
            Order::OpenNext(next, head_start) => self.open_next(*next, head_start),
            Order::FinishLeave(leave) => self.finish_leave(leave),
            Order::ReadFigures { samples, shows } => self.read_figures(samples, shows),
            order => self.carry_page_order(&order),
        }
    }

    /// What .NET has to do.
    fn carry_page_order(&self, order: &Order) {
        let ask = match order {
            Order::TakeResources => {
                holders::took_resources();
                Ask::TakeResources
            }
            Order::EndResources => {
                holders::gave_resources_back();
                Ask::EndResources
            }
            Order::TakeGcLease => Ask::TakeGcLease,
            Order::EndGcLease => Ask::EndGcLease,
            Order::FreePlaybackMemory => Ask::FreePlaybackMemory,
            Order::ReleaseIdleMemory => Ask::ReleaseIdleMemory,
            Order::RefusePackets => {
                self.attempts.with(|attempt| attempt.refuses_packets = true);
                return;
            }
            order => return self.carry_debug_order(order),
        };
        self.host.ask(&ask);
    }

    /// Of the controls, what concerns only the page and what is drawn. The flows keep the rest to themselves.
    pub fn do_for_controls(&self, request: Request) {
        let ask = match &request {
            Request::ShowHost(is_shown) => Ask::ShowHost {
                is_shown: *is_shown,
            },
            Request::LetHostFocus(takes_focus) => Ask::LetHostFocus {
                takes_focus: *takes_focus,
            },
            Request::FocusHost => Ask::FocusHost,
            Request::FocusPage => Ask::FocusPage,
            Request::Announce(name) => Ask::Announce { name },
            Request::HideSubtitles(is_hidden) => Ask::HideSubtitles {
                is_hidden: *is_hidden,
            },
            _ => return self.do_without_page(request),
        };
        self.host.ask(&ask);
    }

    fn do_without_page(&self, request: Request) {
        match request {
            Request::Log(line) => self.host.write(&line),
            Request::RecordReturn(series) => self.record_return(series),
            Request::CoverSubtitles {
                is_covered,
                milliseconds,
            } => self.subtitles.cover(is_covered, milliseconds),
            Request::Toast(words) => self.toast(words),
            Request::ShowVersionNotice(words) => self.show_version_notice(words),
            Request::HideVersionNotice => self.hide_version_notice(),
            // What closes the controls has nothing more to ask of the film.
            _ => {}
        }
    }
}

#[cfg(feature = "debug-probes")]
impl Visit {
    fn carry_debug_order(&self, order: &Order) {
        match *order {
            Order::ForgetFigures => self.reset_debug_rows(),
            Order::LogPretendedHdr => self.log_pretended_hdr(),
            Order::LogReads(film) => self.log_reads(film),
            Order::NoteSeek { film, runs } => {
                if let Some(frames) = film::film(film).and_then(|film| film.frames()) {
                    frames.mark_seek(runs);
                }
            }
            _ => {}
        }
    }

    fn reply(&self, number: u64, status: &str, body: &str) {
        super::debug_commands::replied(number, status, body);
    }
}

/// Only the debug server has more.
#[cfg(not(feature = "debug-probes"))]
impl Visit {
    fn carry_debug_order(&self, _: &Order) {}

    fn reply(&self, _: u64, _: &str, _: &str) {}
}
