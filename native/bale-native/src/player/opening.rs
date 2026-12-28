//! How this console opens a film: bale-core decides it from everything that is known about the plan, the attempt and the
//! console (`bale_core::film_opening`).

use std::rc::Rc;

#[cfg(feature = "debug-probes")]
use bale_app::player_flow::debug::DebugRoute;
use bale_app::player_flow::world::{OpeningQuestion, Opens};
#[cfg(feature = "debug-probes")]
use bale_core::film_opening::DebugFileRoute;
use bale_core::film_opening::{AttemptFacts, ConsoleFacts, DisplayFacts, Opening, Question};
use bale_core::models::DecodeClaim;

use super::attempt::Attempt;
use super::films::Decided;
use super::visit::Visit;
use crate::console::{self, Console};
use crate::film;

impl Visit {
    /// The film keeps the answer for its opening. Without a film or a console nothing plays.
    pub fn ask_opening(self: &Rc<Self>, asked: &OpeningQuestion<'_>) -> Opens {
        self.statistics.mounts(asked.mount, asked.plan);
        // The display may be another by now, and so may some of the debug server's switches.
        #[cfg(feature = "debug-probes")]
        {
            self.statistics.note_withdrawn(asked.rav1g_withdrawn);
            let now = self.debug_settings();
            self.attempts
                .with(|attempt| attempt.settings.take_for_next_film(&now));
        }
        let (Some(film), Some(console)) = (film::film(asked.mount), console::here()) else {
            return Opens::default();
        };
        let question = self
            .attempts
            .with(|attempt| question(asked, attempt, console));
        let Some(question) = question else {
            return Opens::default();
        };
        #[cfg(feature = "debug-probes")]
        let copy = question.clone();
        let title = self.title.borrow().clone();
        let (decided, opens) = film.ask(question, &title, |opening| {
            let opens = opens(opening);
            #[cfg(feature = "debug-probes")]
            let opens = Opens {
                debug: self.debug_route(&copy, opening, console),
                ..opens
            };
            (decided(opening, asked), opens)
        });
        self.films.decide(asked.mount, decided);
        opens
    }

    #[cfg(feature = "debug-probes")]
    fn debug_route(
        &self,
        question: &Question,
        opening: &Opening,
        console: &Console,
    ) -> Option<DebugRoute> {
        let file = self.request.debug_file.as_ref()?;
        let route = DebugFileRoute {
            question,
            opening,
            overrides: question.overrides.as_ref()?,
            has_subtitle: file.subtitle.is_some(),
            rav1g: console.rav1g_detail(),
        };
        Some(DebugRoute {
            words: route.words(),
            refused: route.refused(),
        })
    }
}

fn decided(opening: &Opening, asked: &OpeningQuestion<'_>) -> Decided {
    #[cfg(feature = "debug-probes")]
    let source = opening.source.as_ref();
    Decided {
        route: opening.route.clone(),
        stream: Some(asked.stream),
        #[cfg(feature = "debug-probes")]
        is_rav1g: source.is_some_and(|source| source.rav1g),
        #[cfg(feature = "debug-probes")]
        is_software: source.is_some_and(|source| source.software_video),
        #[cfg(feature = "debug-probes")]
        format: opening.engine.code,
        #[cfg(feature = "debug-probes")]
        has_settings: source.is_some_and(|source| source.refused.is_none()),
    }
}

fn opens(opening: &Opening) -> Opens {
    let source = opening.source.as_ref();
    Opens {
        route: opening.route.clone(),
        route_words: opening.route_words,
        refused: opening.refused,
        has_source: source.is_some(),
        is_rav1g: source.is_some_and(|source| source.rav1g),
        opens_at_start: source.is_some_and(|source| source.opens_at_start),
        debug: None,
    }
}

fn question(
    asked: &OpeningQuestion<'_>,
    attempt: &mut Attempt,
    console: &'static Console,
) -> Question {
    // Windows answers this one slowly: the last answer counts, and the next film has the new one.
    let dolby_output = console.sound_output();
    console.read_sound_output();
    let stage = console.stage();
    // The claims as they stand: a new plan may have withdrawn some of the software ones.
    let claims = &asked.asked.video_decode;
    #[cfg(feature = "debug-probes")]
    let (ffmpeg_enabled, force_ffmpeg, overrides) = {
        let settings = &attempt.settings;
        let (is_on, is_forced) = (settings.is_ffmpeg_on(), settings.forces_ffmpeg);
        (is_on, is_forced, Some(settings.overrides.clone()))
    };
    #[cfg(not(feature = "debug-probes"))]
    let (ffmpeg_enabled, force_ffmpeg, overrides) = (true, false, None);
    Question {
        plan: asked.plan.clone(),
        file: asked.file.map(str::to_owned),
        stream: asked.stream,
        place: asked.place,
        resumes: asked.resumes,
        paused: asked.is_paused,
        attempt: AttemptFacts {
            ffmpeg_enabled,
            force_ffmpeg,
            hls_through_ffmpeg: true,
            hardware_only_above_1080p: attempt.hardware_only_above_1080p,
            has_hdr_output: asked.asked.has_hdr_output,
            hardware_decode: attempt.hardware_decode.clone(),
            software_decode: claims.iter().map(DecodeClaim::from).collect(),
            sdr_downscale_declined: asked.downscale_declined,
            av1_decoder: if attempt.asks_rav1g() {
                "rav1g"
            } else {
                "dav1d"
            }
            .to_owned(),
            rav1g_withdrawn: asked.rav1g_withdrawn,
            sdr_white_nits: attempt.sdr_white_nits,
        },
        display: display_of(console),
        console: ConsoleFacts {
            wrapper: console.wrapper().to_owned(),
            stage: stage.is_available,
            stage_p010: stage.p010,
            stage_downscale: stage.downscale,
            stage_sdr_downscale: stage.sdr_downscale,
            stage_dithered_nv12: stage.dithered_nv12,
            rav1g_usable: console.is_rav1g_usable(),
            dolby_output,
        },
        overrides,
    }
}

/// The mode that HDMI is in now.
fn display_of(console: &Console) -> DisplayFacts {
    let (width, height) = console.display_size().unwrap_or_default();
    DisplayFacts {
        width: width.into(),
        height: height.into(),
        bits_per_pixel: console.display_bits_per_pixel().map(i32::from),
    }
}
