//! A start's questions: who watches, what this console claims, and what the server makes of both.

use std::sync::Arc;

#[cfg(feature = "debug-probes")]
use bale_app::debug_server::player_switches::delivery_word;
#[cfg(feature = "debug-probes")]
use bale_app::player_flow::debug_file::DEBUG_FILE;
use bale_app::player_flow::errors::Trouble;
use bale_app::player_flow::order::{Answer, Number, StartQuestion, Started};
use bale_app::player_flow::request::PlayRequest;
use bale_app::player_start::{Claims, Wish, times};
use bale_core::connection_speed;
use bale_core::evidence::{Asked as AskedOfConsole, ClaimsOfConsole};
use bale_core::home_layout::new_id;
#[cfg(feature = "debug-probes")]
use bale_core::player_session::attempt::Asked;
#[cfg(feature = "debug-probes")]
use bale_core::player_session::delivery_choice::DeliveryChoice;
use bale_core::player_session::error::SessionError;
use bale_core::player_session::keeper::{HeadStart, Prepared};
use bale_core::player_session::plays::{StartQuestion as PlayQuestion, Starting};
use bale_core::player_session::start_body::StartArguments;
#[cfg(feature = "debug-probes")]
use bale_core::tone_map::has_hdr_output;

use super::attempt::Attempt;
use super::visit::Visit;
use super::{session, with};
use crate::console::{self, Console};
use crate::pages::window::{connection, session as login};

const NO_CONSOLE: &str = "Nobody has said how to ask the console.";

/// The viewer's journal, and the server's own id.
pub fn prepare(head_start: Option<&HeadStart>) -> Result<Arc<Prepared>, SessionError> {
    const NOBODY: SessionError = SessionError::Impossible("Playback needs an active profile.");
    let login = login::open().ok_or(NOBODY)?;
    session::keeper().prepare(&login, head_start)
}

impl Visit {
    // ---- What this console can play

    /// The hardware's decoders and rav1g.dll are looked at once, soon after the app's start. The first play may have to wait.
    pub fn read_claims(&self, number: Number, request: PlayRequest) {
        let Some(console) = console::here() else {
            let trouble = Trouble::impossible(NO_CONSOLE);
            return self.answer_later(number, Answer::Failed(trouble));
        };
        let asks_rav1g = self.attempts.with(|attempt| attempt.asks_rav1g());
        let asks_rav1g = asks_rav1g.unwrap_or(true);
        if console.is_known(asks_rav1g) {
            let answer = self.claims(console, &request);
            return self.answer_later(number, answer);
        }
        let (visit, ui) = (self.number, self.ui.clone());
        self.away(number, move |_| {
            console.wait(asks_rav1g);
            ui.post(move || {
                with(visit, |visit| {
                    let answer = visit.claims(console, &request);
                    visit.answer(number, answer);
                });
            });
            Ok(None)
        });
    }

    fn claims(&self, console: &Console, request: &PlayRequest) -> Answer {
        let claimed = self.attempts.with(|attempt| {
            let claims = claims_of(console, attempt, |line| self.host.write(line));
            let claims = Claims::of(&claims.capabilities)?;
            attempt.claims(claims.device());
            self.names_file(console, &claims, request, attempt)
        });
        let nothing = Err(Trouble::impossible("There is no attempt."));
        claimed.unwrap_or(nothing).unwrap_or_else(Answer::Failed)
    }

    fn names_file(
        &self,
        console: &Console,
        claims: &Claims,
        request: &PlayRequest,
        attempt: &mut Attempt,
    ) -> Result<Answer, Trouble> {
        #[cfg(feature = "debug-probes")]
        if request.is_debug_file() {
            let device = claims.device();
            return Ok(Answer::Claims {
                file: DEBUG_FILE.to_owned(),
                without_server: Some(Box::new(Asked {
                    file_id: DEBUG_FILE.to_owned(),
                    audio_track_id: None,
                    audio_track_index: None,
                    subtitle_track_index: None,
                    quality_preference: "auto".to_owned(),
                    has_hdr_output: has_hdr_output(&device.hdr),
                    video_decode: device.video_decode.clone(),
                })),
            });
        }
        let prepared = self.questions.prepared();
        let prepared = prepared.ok_or(Trouble::impossible("Nobody watches."))?;
        let identity = console.identity().map_err(Trouble::of_hresult)?;
        let title = self.title.borrow().clone();
        let display_match = console.display_match();
        let wish = Wish {
            title: &title,
            launch: &request.launch,
            display_match: display_match.as_ref(),
            place: None,
        };
        let start = wish.start(claims, prepared.profile.clone(), new_id(), identity)?;
        let file = start.file_id.clone();
        attempt.start = Some(start);
        Ok(Answer::Claims {
            file,
            #[cfg(feature = "debug-probes")]
            without_server: None,
        })
    }

    // ---- The server

    pub fn start(&self, number: Number, question: StartQuestion) {
        let prepared = self.questions.prepared();
        let start = self.attempts.with(|attempt| {
            (self.start_arguments(attempt, question.place)).map(|start| (start, attempt.delivery()))
        });
        let (Some(prepared), Some(Some((arguments, delivery)))) = (prepared, start) else {
            let trouble = Trouble::impossible("There is nothing to start.");
            return self.answer_later(number, Answer::Failed(trouble));
        };
        #[cfg(feature = "debug-probes")]
        self.log_debug_start();
        let limits = self.limits();
        let known = connection::known_here().unwrap_or_default();
        let head_start = question.head_start.and_then(session::head_start);
        self.away(number, move |stop| {
            let Prepared {
                viewer,
                profile,
                installation,
                ..
            } = prepared.as_ref();
            let head_start = head_start.and_then(|begun| begun.of(viewer));
            let starting = Starting {
                profile_id: profile.clone(),
                installation: installation.clone(),
            };
            let plays = viewer.plays();
            let offer = plays.offer(head_start, Some(starting), stop)?;
            let server = viewer.connection();
            let (offered, now) = (offer.capabilities.as_ref(), connection_speed::now());
            let connection =
                connection_speed::at_start(&known, offered, server.address(), limits, now);
            let question = PlayQuestion {
                arguments: Some(arguments),
                delivery,
                installation: installation.clone(),
                server_features: offered.features.clone().unwrap_or_default(),
                connection,
            };
            let started = plays.start(number, question, stop)?;
            Ok(Some(Answer::Started(Box::new(Started {
                decision: started.decision,
                play: started.attempt.zip(started.asked),
                estimate_kbps: started.estimate_kbps,
                times: times(offer.is_early, offer.took_ms, started.took_ms),
            }))))
        });
    }

    fn start_arguments(&self, attempt: &mut Attempt, place: Option<f64>) -> Option<StartArguments> {
        let mut start = attempt.start.take()?;
        start.start_position = place;
        Some(start)
    }

    #[cfg(feature = "debug-probes")]
    fn log_debug_start(&self) {
        let forced = self
            .attempts
            .with(|attempt| (attempt.delivery(), attempt.ignores_limits()));
        let Some((delivery, ignores_limits)) = forced else {
            return;
        };
        if delivery != DeliveryChoice::Auto {
            let delivery = delivery_word(delivery);
            self.host
                .write(&format!("player: delivery forced={delivery}"));
        }
        if ignores_limits {
            self.host.write("player: network limits off (debugging)");
        }
    }
}

fn claims_of(console: &Console, attempt: &Attempt, log: impl Fn(&str)) -> ClaimsOfConsole {
    let asked = AskedOfConsole {
        rav1g: attempt.asks_rav1g(),
        hardware_only_above_1080p: attempt.hardware_only_above_1080p,
    };
    #[cfg(feature = "debug-probes")]
    let mut claims = console.claims(asked);
    #[cfg(not(feature = "debug-probes"))]
    let claims = console.claims(asked);
    let rav1g = (!console.is_rav1g_usable()).then(|| console.rav1g_detail());
    #[cfg(feature = "debug-probes")]
    let line = attempt.settings.claims.apply(
        &mut claims,
        &attempt.settings.overrides,
        console.hardware(),
        attempt.hardware_only_above_1080p,
        rav1g,
    );
    #[cfg(not(feature = "debug-probes"))]
    let line = claims.software_video.then(|| {
        let claim = if claims.rav1g {
            "2160p60 40 Mbps (rav1g)".to_owned()
        } else {
            format!("1080p60 (dav1d; {})", console.rav1g_detail())
        };
        _ = rav1g;
        format!("player: av1 claim={claim}")
    });
    if let Some(line) = line {
        log(&line);
    }
    claims
}
