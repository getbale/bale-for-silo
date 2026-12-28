//! `bale-cli play-plan`: asks the server to start a play as the app on a Series X would, and says what it decided. The play
//! is the Bale Test profile's, nothing is shown, and it is stopped at the end whatever happens.
//!
//! Addresses, headers and the server's own sentences can contain grants. Only codes and numbers are said.

mod files;
mod hls;
mod options;

use std::fmt::Display;
use std::io::Write;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use bale_app::player_start::{Claims, Wish};
use bale_core::connection_speed::{Known, at_start};
use bale_core::film_media::{Begin, Media, MediaReader};
use bale_core::film_opening::StreamKind;
use bale_core::home_layout::new_id;
use bale_core::playback_calls::session::Capabilities;
use bale_core::playback_plan::{PlaybackDecision, PlaybackPlan, SubtitleDecision};
use bale_core::player_session::asks::Asks;
use bale_core::player_session::attempt::NewPlan;
use bale_core::player_session::connection::Connection;
use bale_core::player_session::error::SessionError;
use bale_core::player_session::features::Limits;
use bale_core::player_session::head_start::admit;
use bale_core::player_session::journal::{Owner, Place};
use bale_core::player_session::plays::{NewPlanQuestion, StartQuestion};
use bale_core::player_session::reporter_queue::{Job, Reported};
use bale_core::player_session::viewer::{Viewer, ViewerArguments};
use bale_core::player_subtitles::drawn::in_brief;
use bale_core::reanchor;
use bale_core::sign_in::Renewal;
use bale_core::title_choice::Launch;

pub use options::Options;

use crate::failure::{Done, Failure};
use crate::session::{Session, TEST_PROFILE, identity};
use crate::title;

/// How often the server hears that the play goes on.
const INTERVAL: Duration = Duration::from_secs(10);
/// How long the end of a play may take.
const STOP_TIME: Duration = Duration::from_secs(15);
const ORIGINAL: &str = "original_http";

pub fn run(session: &Session, id: &str, options: &Options, out: &mut impl Write) -> Done {
    let profile = session.act_as(TEST_PROFILE)?;
    let viewer = viewer(session, profile.clone())?;
    let play = Play::start(session, &viewer, profile, id, options)?;
    let shown = play.show(options, out);
    let stopped = play.stop(out);
    shown.and(stopped)
}

fn viewer(session: &Session, profile_id: String) -> Done<Viewer> {
    let viewer = session.sign_in()?.known().viewer;
    let connection = Connection::new(session.api.clone(), viewer).ok_or(Failure::Usage)?;
    let arguments = ViewerArguments { profile_id, viewer };
    Ok(Viewer::open(
        connection,
        arguments,
        INTERVAL,
        Asks::new(|_, _| ()),
    ))
}

struct Play<'a> {
    session: &'a Session,
    viewer: &'a Viewer,
    decision: PlaybackDecision,
    /// Its number, if the server lets it play.
    attempt: Option<u64>,
    /// The server's name for it, and what came of watching it.
    held: Option<(String, Receiver<Heard>)>,
}

type Heard = Result<Reported, SessionError>;

/// What happens to a play and its plans, in the order in which it is asked for.
enum Number {
    Start = 1,
    FirstSeek,
}

impl<'a> Play<'a> {
    fn start(
        session: &'a Session,
        viewer: &'a Viewer,
        profile: String,
        id: &str,
        options: &Options,
    ) -> Done<Self> {
        let failed = |step| move |error| Failure::of_play(step, &error);
        let offer = viewer.plays().offer(None, None, &session.stop);
        let offer = offer.map_err(failed("play-plan"))?.capabilities;
        let installation = offer.installation_id.clone().unwrap_or_default();
        admit(&offer, &installation).map_err(failed("play-plan"))?;
        let title = title::read(session, id, None)?;
        let launch = Launch {
            file_id: options.file_id.clone(),
            edition_id: None,
            audio_index: None,
            subtitle_index: options.subtitle,
            starts_over: false,
        };
        let wish = Wish {
            title: &title,
            launch: &launch,
            display_match: None,
            place: options.start,
        };
        let claims = Claims::of(&options.claims());
        let arguments = claims
            .and_then(|claims| wish.start(&claims, profile.clone(), new_id(), identity()))
            .map_err(|trouble| Failure::of_trouble("play-plan", &trouble))?;
        // Before the start: what it opens has to be stopped.
        let owner = owner(session, profile, &installation)?;
        let journal = viewer.open_journal(owner, None);
        journal.map_err(failed("play-plan"))?;
        let question = StartQuestion {
            arguments: Some(arguments),
            delivery: options.delivery,
            server_features: offer.features.clone().unwrap_or_default(),
            connection: connection(&offer, session),
            installation,
        };
        let started = (viewer.plays()).start(Number::Start as u64, question, &session.stop);
        let started = started.map_err(failed("play-plan"))?;
        let mut play = Self {
            session,
            viewer,
            attempt: started.attempt,
            held: None,
            decision: started.decision,
        };
        play.hold();
        Ok(play)
    }

    /// Tells the server that the play goes on, from now until its end.
    fn hold(&mut self) {
        let id = self.decision.session_id.clone();
        let Some(id) = id.filter(|id| !id.is_empty()) else {
            return;
        };
        let place = Place {
            position: 0.0,
            is_paused: true,
        };
        // If it fails, so does the watch.
        self.viewer.report(
            Job::Attach {
                session: id.clone(),
                place,
            },
            Arc::default(),
            |_| (),
        );
        let (heard, watch) = channel();
        self.viewer.report(
            Job::Watch {
                session: id.clone(),
                renews: false,
            },
            Arc::default(),
            // Nobody may listen any more.
            move |over| _ = heard.send(over),
        );
        self.held = Some((id, watch));
    }

    fn show(&self, options: &Options, out: &mut impl Write) -> Done {
        let decision = &self.decision;
        let terminal = decision.terminal.as_ref().and_then(|it| it.reason.as_ref());
        writeln!(
            out,
            "outcome={} terminal={}",
            or_empty(&decision.outcome),
            terminal.map_or("", String::as_str)
        )?;
        let first = decision.playback_plan.as_ref();
        let first = first.filter(|plan| plan.stream.is_some());
        let Some(first) = first else {
            return Err(Failure::said("There is no stream to play."));
        };
        plan(first, self.session.api.address(), out)?;
        let mut plan = first.clone();
        self.inspect(&plan, options, out)?;
        for (place, &target) in options.reanchors.iter().enumerate() {
            plan = self.seek(place, target, out)?;
            self.inspect(&plan, options, out)?;
        }
        if let Some(path) = &options.url_file {
            let address = self.original(&plan, "url not written")?.address;
            files::write_address(path, &address)?;
            writeln!(out, "url written")?;
        }
        if let Some(head) = &options.head {
            let reader = self.reader(&plan, "head not saved")?;
            writeln!(out, "head saved bytes={}", files::copy(&reader, head)?)?;
        }
        if let Some(range) = &options.range {
            let reader = self.reader(&plan, "range not saved")?;
            writeln!(out, "range saved bytes={}", files::copy(&reader, range)?)?;
        }
        self.wait(options.hold_seconds, out)
    }

    fn inspect(&self, plan: &PlaybackPlan, options: &Options, out: &mut impl Write) -> Done {
        if !options.inspects_hls {
            return Ok(());
        }
        let server = self.session.api.address();
        let media = Media::of(plan, server).filter(|media| media.kind == StreamKind::Hls);
        let media = media.ok_or_else(|| Failure::said("--inspect-hls needs an HLS plan."))?;
        let line = hls::describe(&media.address, server, |address| self.playlist(address))?;
        Ok(writeln!(out, "{line}")?)
    }

    /// `address`: on the server's media routes.
    fn playlist(&self, address: &str) -> Done<String> {
        let path = address.strip_prefix(self.session.api.address());
        let path = path.ok_or_else(|| Failure::said("The playlist isn't on the server."))?;
        let connection = self.viewer.connection();
        let read = connection.ask(&self.session.stop, Renewal::Once, |api| {
            api.get_bytes(path, &[])
        });
        let text = read.map_err(|error| Failure::of_play("hls", &error))?;
        Ok(String::from_utf8_lossy(&text).into_owned())
    }

    /// As the player's seek on the server: the same route, tracks and count of recoveries.
    fn seek(&self, place: usize, target: f64, out: &mut impl Write) -> Done<PlaybackPlan> {
        let features = self.decision.server_features.iter().flatten().flatten();
        let mut features = features.map(String::as_str);
        let offered = features.any(|feature| feature == reanchor::FEATURE);
        let attempt = self.attempt.filter(|_| offered);
        let attempt = attempt.ok_or_else(|| Failure::said("The server has no seek for it."))?;
        let question = NewPlanQuestion {
            attempt,
            wanted: NewPlan::Seek {
                position: Some(target),
            },
            lowered: None,
            limits: Limits::default(),
        };
        let failed = |error| Failure::of_play("reanchor", &error);
        let plays = self.viewer.plays();
        let number = Number::FirstSeek as u64 + place as u64;
        let answer = plays.new_plan(number, question, &self.session.stop);
        let answer = answer.map_err(failed)?;
        if !answer.keeps_route {
            return Err(Failure::said(
                "reanchor rejected: the answer is another route or can't play",
            ));
        }
        plays.take_plan(attempt, answer.number).map_err(failed)?;
        let gone = || Failure::said("The play is over.");
        let (plan, _) = plays.playing(attempt).ok_or_else(gone)?;
        let timeline = plan.timeline.clone().unwrap_or_default();
        writeln!(
            out,
            "reanchor target={} same_route=yes attempt_count={} source={} player={} offset={}",
            brief(target),
            answer.attempt_count,
            seconds(timeline.source_start_seconds),
            seconds(timeline.player_start_seconds),
            seconds(timeline.timeline_offset_seconds)
        )?;
        Ok(plan)
    }

    /// The film as the server has it. `failed`: what doesn't happen without it.
    fn original(&self, plan: &PlaybackPlan, failed: &str) -> Done<Media> {
        let is_original = self.held.is_some() && plan.delivery.as_deref() == Some(ORIGINAL);
        let media = Media::of(plan, self.session.api.address()).filter(|_| is_original);
        media.ok_or_else(|| Failure::said(format!("{failed}: no playable {ORIGINAL} session")))
    }

    fn reader(&self, plan: &PlaybackPlan, failed: &str) -> Done<MediaReader> {
        let begin = Begin {
            media: self.original(plan, failed)?,
            login: self.viewer.connection(),
            place: 0.0,
            look_ahead: 0.0,
            older: None,
        };
        let reader = MediaReader::open(&begin, &self.session.stop);
        reader.map_err(|failure| Failure::of_film(failed, &failure))
    }

    /// Until the time is up, somebody stops it, or the server ends the play.
    fn wait(&self, hold_seconds: u64, out: &mut impl Write) -> Done {
        let Some((_, watch)) = &self.held else {
            return Ok(());
        };
        for _ in 0..hold_seconds {
            if let Ok(over) = watch.try_recv() {
                let why = match over {
                    Ok(Reported::Over(Some(end))) => end.name().to_owned(),
                    Ok(_) => "it is lost".to_owned(),
                    Err(error) => return Err(Failure::of_play("heartbeat", &error)),
                };
                return Ok(writeln!(out, "the server ended the play: {why}")?);
            }
            if !self.session.stop.wait(Duration::from_secs(1)) {
                break;
            }
        }
        Ok(())
    }

    /// Also after Ctrl+C, which ends only what came before. The time that passed isn't told as watched.
    fn stop(self, out: &mut impl Write) -> Done {
        let Some((id, _)) = self.held else {
            return Ok(());
        };
        let position = stop_place();
        let place = Place {
            position,
            is_paused: true,
        };
        let (stop, (hears, stopped)) = (Arc::default(), channel());
        let job = Job::Stop { session: id, place };
        self.viewer
            .report(job, Arc::clone(&stop), move |done| _ = hears.send(done));
        match stopped.recv_timeout(STOP_TIME) {
            Ok(Ok(_)) => Ok(writeln!(out, "session stopped at {}", brief(position))?),
            Ok(Err(error)) => Err(Failure::of_play("stop", &error)),
            Err(_) => {
                stop.stop();
                Err(Failure::said(
                    "stop failed: the server didn't answer in time",
                ))
            }
        }
    }
}

/// Where the play ends for the server.
fn stop_place() -> f64 {
    let said = std::env::var("BALE_STOP_AT").ok();
    let said = said.and_then(|place| place.parse::<f64>().ok());
    said.filter(|place| place.is_finite() && *place >= 0.0)
        .unwrap_or(0.0)
}

fn owner(session: &Session, profile_id: String, installation: &str) -> Done<Owner> {
    let account = session.account()?.and_then(|account| account.id);
    let unknown = || Failure::said("The server doesn't say whose account it is.");
    Ok(Owner {
        origin: session.api.shown_address().to_owned(),
        // The journal is forgotten with this program: nobody else looks for its owner.
        login_id: "bale-cli".to_owned(),
        account_id: account.ok_or_else(unknown)?,
        profile_id,
        installation_id: installation.to_owned(),
    })
}

/// As the app's first play after a start: nothing is known of the connection yet.
fn connection(
    offer: &Capabilities,
    session: &Session,
) -> bale_core::player_session::features::Connection {
    at_start(
        &Known::default(),
        offer,
        session.api.address(),
        Limits::default(),
        0,
    )
}

fn plan(plan: &PlaybackPlan, server: &str, out: &mut impl Write) -> Done {
    let stream = plan.stream.clone().unwrap_or_default();
    writeln!(
        out,
        "delivery={} protocol={} container={} mime={}",
        or_empty(&plan.delivery),
        or_empty(&stream.protocol),
        or_empty(&stream.container),
        or_empty(&stream.mime_type)
    )?;
    let quirks = plan.applied_quirks.iter().flatten();
    let warnings = plan.degradation_warnings.iter().flatten();
    writeln!(
        out,
        "reason={} quirks=[{}] warnings=[{}]",
        or_empty(&plan.decision_reason),
        list(quirks.map(|quirk| or_empty(&quirk.id))),
        list(warnings.map(|warning| or_empty(&warning.code)))
    )?;
    // The player lowers the quality to these; none means that it can't.
    let qualities = plan.available_qualities.iter().flatten();
    writeln!(
        out,
        "qualities=[{}] active={}",
        list(qualities.map(|it| format!("{}:{}", or_empty(&it.label), or_empty(&it.bitrate_kbps)))),
        or_empty(&plan.active_quality)
    )?;
    let source = plan.source.clone().unwrap_or_default();
    writeln!(
        out,
        "source container={} video={} profile={} level={} bits={} {}x{}@{} range={} kbps={} audio={} ch={} layout={}",
        or_empty(&source.container),
        or_empty(&source.video_codec),
        or_empty(&source.video_profile),
        or_empty(&source.video_level),
        or_empty(&source.bit_depth),
        or_empty(&source.width),
        or_empty(&source.height),
        or_empty(&source.frame_rate),
        or_empty(&source.dynamic_range),
        or_empty(&source.bitrate_kbps),
        or_empty(&source.audio_codec),
        or_empty(&source.audio_channels),
        or_empty(&source.audio_layout)
    )?;
    let recipe = plan.effective_recipe.clone().unwrap_or_default();
    let corrections = plan.runtime_corrections.iter().flatten();
    writeln!(
        out,
        "recipe video={} sample={} {}x{} audio={} ch={} seg={} kbps={} quality={} corrections=[{}]",
        or_empty(&recipe.video_codec),
        or_empty(&recipe.video_sample_entry),
        or_empty(&recipe.width),
        or_empty(&recipe.height),
        or_empty(&recipe.audio_codec),
        or_empty(&recipe.audio_channels),
        or_empty(&recipe.segment_container),
        or_empty(&recipe.bitrate_kbps),
        or_empty(&plan.active_quality),
        list(corrections.map(or_empty))
    )?;
    let timeline = plan.timeline.clone().unwrap_or_default();
    writeln!(
        out,
        "timeline source={} player={} offset={} duration={}",
        or_empty(&timeline.source_start_seconds),
        or_empty(&timeline.player_start_seconds),
        or_empty(&timeline.timeline_offset_seconds),
        or_empty(&source.duration_seconds)
    )?;
    let overlay = in_brief(plan, server);
    subtitle(&plan.subtitle.clone().unwrap_or_default(), &overlay, out)
}

/// Whether there are files, never where: their addresses carry the session.
fn subtitle(subtitle: &SubtitleDecision, overlay: &str, out: &mut impl Write) -> Done {
    let artifact = subtitle.artifact.clone().unwrap_or_default();
    writeln!(
        out,
        "subtitle mode={} track={} format={} mime={} origin={} artifact={} embedded={} overlay={overlay}",
        or_empty(&subtitle.mode),
        or_empty(&subtitle.track_id),
        or_empty(&artifact.format),
        or_empty(&artifact.mime_type),
        or_empty(&artifact.timing_origin_seconds),
        is_there(&artifact.url),
        if subtitle.embedded.is_some() {
            "yes"
        } else {
            "no"
        }
    )?;
    for row in subtitle.inventory.iter().flatten().flatten() {
        writeln!(
            out,
            "  subtitle #{} {} codec={} lang={} source={} delivery={} forced={} default={} sidecar={} fonts={}",
            or_empty(&row.combined_index),
            or_empty(&row.track_id),
            or_empty(&row.codec),
            or_empty(&row.language),
            or_empty(&row.source),
            or_empty(&row.delivery),
            or_empty(&row.forced),
            or_empty(&row.default),
            is_there(&row.url),
            is_there(&row.font_bundle_url)
        )?;
    }
    Ok(())
}

/// What the server leaves out is empty.
fn or_empty(value: &Option<impl Display>) -> String {
    value.as_ref().map(ToString::to_string).unwrap_or_default()
}

fn is_there(address: &Option<String>) -> &'static str {
    match address {
        Some(address) if !address.is_empty() => "yes",
        _ => "no",
    }
}

fn list(names: impl Iterator<Item = String>) -> String {
    names.collect::<Vec<_>>().join(",")
}

/// With three decimals at most.
fn brief(value: f64) -> String {
    ((value * 1000.0).round() / 1000.0).to_string()
}

fn seconds(value: Option<f64>) -> String {
    value.map(brief).unwrap_or_default()
}
