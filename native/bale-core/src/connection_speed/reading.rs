//! What the server says of its speed test and of this connection, and whether that is enough to go by.

use std::fmt;
use std::time::Duration;

use serde::de::{self, Deserialize, Deserializer, Visitor};
use serde::{Deserialize as Read, Serialize, Serializer};

use super::Known;
use crate::api::{ApiError, Stop};
use crate::api_session::ApiSession;
use crate::catalog::wire::{Stamp, Wire};
use crate::connection_settings::{
    ConnectionStateInput, LearnedLimitInput, PlaybackSampleInput, ProbeInput,
};
use crate::http_redirect::{is_same_server, resolve};
use crate::meters::{MAX_KBPS, MIN_KBPS};
use crate::playback_calls::{connection, session};
use crate::player_session::features::{Connection, Limits};

const TICKS_PER_SECOND: i64 = 10_000_000;
/// The .NET ticks of 1970, which is where [`Stamp`] counts from.
const TICKS_OF_1970: i64 = 621_355_968_000_000_000;
/// The server's clock may be this far ahead of the Xbox's.
const CLOCK_MARGIN: i64 = 5 * 60 * TICKS_PER_SECOND;
const USUAL_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The server has a speed test, and takes the estimate that a play sends, for which it needs the other feature.
fn is_offered(offer: &session::Capabilities) -> bool {
    let named = || offer.features.iter().flatten().flatten();
    let has = |name| named().any(|feature| feature == name);
    has("connection_speed_v1") && has("buffering_quality_v1")
}

/// The speed test that the server offers.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Schedule {
    /// Its address, without the size of the answer that is wanted.
    pub probe: String,
    /// A connection this fast needs no exact figure.
    pub target_kbps: Option<i32>,
    /// Bale may test by itself.
    pub is_automatic: bool,
    #[serde(rename = "max_age_seconds", serialize_with = "seconds")]
    pub max_age: Duration,
}

fn seconds<S: Serializer>(time: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_u64(time.as_secs())
}

impl Schedule {
    /// None: the server has no test, or it isn't on this server. The request carries the login, which goes nowhere else.
    pub fn of(offer: &session::Capabilities, server: &str) -> Option<Self> {
        if !is_offered(offer) {
            return None;
        }
        let url = offer.bandwidth_probe_url.as_deref()?;
        let probe = resolve(server, url).filter(|_| !url.trim().is_empty())?;
        // Both ways: a server with encryption is another one than the same without.
        if !(is_same_server(server, &probe) && is_same_server(&probe, server)) {
            return None;
        }
        let positive = |value: Option<i64>| value.filter(|value| *value > 0);
        let target = positive(offer.bandwidth_probe_target_kbps);
        let max_age = positive(offer.bandwidth_probe_max_age_seconds);
        Some(Self {
            probe,
            target_kbps: target.and_then(|kbps| i32::try_from(kbps.min(MAX_KBPS)).ok()),
            is_automatic: offer.bandwidth_probe_automatic.unwrap_or(true),
            max_age: max_age.map_or(USUAL_MAX_AGE, |age| Duration::from_secs(age.unsigned_abs())),
        })
    }

    /// The probe's address with an answer of this many bytes.
    pub(super) fn address(&self, bytes: i64) -> String {
        let (path, query) = self.probe.split_once('?').unwrap_or((&self.probe, ""));
        let parts = query.split('&');
        let kept = parts.filter(|part| !part.is_empty() && !part.starts_with("size="));
        let size = format!("size={bytes}");
        let query: Vec<&str> = kept.chain([size.as_str()]).collect();
        format!("{path}?{}", query.join("&"))
    }

    fn is_current(&self, measured_at: &Moment, now: i64) -> bool {
        let Some(measured_at) = measured_at.ticks() else {
            return false;
        };
        let max_age = i64::try_from(self.max_age.as_secs()).unwrap_or(i64::MAX);
        now - measured_at < max_age.saturating_mul(TICKS_PER_SECOND)
            && measured_at <= now + CLOCK_MARGIN
    }

    /// What a test and a play measured, as far as it still counts.
    fn current<'a>(
        &self,
        state: &'a ConnectionState,
        now: i64,
    ) -> (Option<&'a Probe>, Option<&'a Sample>) {
        let (probe, sample) = (state.probe.as_ref(), state.playback_sample.as_ref());
        (
            probe.filter(|probe| self.is_current(&probe.measured_at, now)),
            sample.filter(|sample| self.is_current(&sample.measured_at, now)),
        )
    }

    /// Whether what is known says enough of the connection. A figure that is only a lower bound, as a play's always is, says
    /// enough while it reaches the target. Without a target any figure does.
    pub fn is_proven_by(&self, state: &ConnectionState, now: i64) -> bool {
        let (probe, sample) = self.current(state, now);
        if probe.is_none() && sample.is_none() {
            return false;
        }
        let Some(target) = self.target_kbps else {
            return true;
        };
        let kbps = [probe.map(|probe| probe.kbps), sample.map(|it| it.kbps)];
        probe.is_some_and(|probe| !probe.lower_bound)
            || kbps.into_iter().flatten().any(|kbps| kbps >= target)
    }

    /// What a start tells the server of the connection's speed: the highest reading that is still current.
    fn estimate(&self, state: &ConnectionState, now: i64) -> Option<i32> {
        let (probe, sample) = self.current(state, now);
        let kbps = [probe.map(|probe| probe.kbps), sample.map(|it| it.kbps)];
        let best = kbps.into_iter().flatten().max()?;
        (MIN_KBPS..=MAX_KBPS)
            .contains(&i64::from(best))
            .then_some(best)
    }

    /// Whether Bale tests by itself now. `held_until`: the server wanted to be left alone until then.
    pub fn is_test_due(&self, state: &ConnectionState, now: i64, held_until: Option<i64>) -> bool {
        self.is_automatic
            && !self.is_proven_by(state, now)
            && held_until.is_none_or(|until| now >= until)
    }
}

/// What a start says of the connection. A metered one says nothing, and without a reading the server fills in its own.
/// `offer`: what `server` offers now, whose conditions count rather than the ones that `known` came with.
pub fn at_start(
    known: &Known,
    offer: &session::Capabilities,
    server: &str,
    limits: Limits,
    now: i64,
) -> Connection {
    let sends_estimates = is_offered(offer) && !known.is_metered;
    let estimate = || Schedule::of(offer, server)?.estimate(known.state.as_ref()?, now);
    Connection {
        sends_estimates,
        estimate_kbps: (sends_estimates && !limits.ignored)
            .then(estimate)
            .flatten(),
        limits,
    }
}

/// What the server knows of the connection that this device uses.
#[derive(Clone, Debug, Default, PartialEq, Read, Serialize)]
#[serde(default)]
pub struct ConnectionState {
    pub connection: Option<String>,
    pub probe: Option<Probe>,
    pub playback_sample: Option<Sample>,
    pub learned_limit: Option<LearnedLimit>,
    pub auto_budget_kbps: Option<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Read, Serialize)]
#[serde(default)]
pub struct Probe {
    pub kbps: i32,
    pub lower_bound: bool,
    #[serde(skip_serializing_if = "Moment::is_missing")]
    pub measured_at: Moment,
    pub transport: Option<String>,
}

/// What a play saw: at least this much.
#[derive(Clone, Debug, Default, PartialEq, Read, Serialize)]
#[serde(default)]
pub struct Sample {
    pub kbps: i32,
    #[serde(skip_serializing_if = "Moment::is_missing")]
    pub measured_at: Moment,
}

#[derive(Clone, Debug, Default, PartialEq, Read, Serialize)]
#[serde(default)]
pub struct LearnedLimit {
    pub kbps: i32,
    #[serde(skip_serializing_if = "Moment::is_missing")]
    pub observed_at: Moment,
    pub expires_at: Option<Moment>,
}

/// A time that the server gives, or leaves out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment(Option<Stamp>);

impl Moment {
    /// In 100 ns since 1970.
    pub fn ticks(&self) -> Option<i64> {
        let ticks = self.0.as_ref()?.instant();
        // The first moment of the calendar stands for none.
        (ticks != -TICKS_OF_1970).then_some(ticks)
    }

    fn is_missing(&self) -> bool {
        self.0.is_none()
    }

    fn dotnet_ticks(&self) -> Option<i64> {
        self.ticks().map(|ticks| ticks + TICKS_OF_1970)
    }
}

impl Serialize for Moment {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            Some(stamp) => serializer.serialize_str(&stamp.text),
            None => serializer.serialize_none(),
        }
    }
}

impl<'de> Deserialize<'de> for Moment {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Text;
        impl Visitor<'_> for Text {
            type Value = Moment;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a time")
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<Moment, E> {
                let stamp = Stamp::text(text.into()).ok_or_else(|| E::custom("not a time"))?;
                Ok(Moment(Some(stamp)))
            }
        }
        deserializer.deserialize_str(Text)
    }
}

impl ConnectionState {
    /// As Settings shows it. `limit_day`: the month and the day, where the viewer is, on which the server learned its limit.
    pub fn shown(&self, limit_day: Option<(u32, u32)>) -> ConnectionStateInput {
        let probe = self.probe.as_ref().map(|probe| ProbeInput {
            kbps: probe.kbps,
            lower_bound: probe.lower_bound,
            measured_at_ticks: probe.measured_at.dotnet_ticks(),
            transport: probe.transport.clone(),
        });
        let sample = self.playback_sample.as_ref();
        let playback_sample = sample.map(|sample| PlaybackSampleInput {
            kbps: sample.kbps,
            measured_at_ticks: sample.measured_at.dotnet_ticks(),
        });
        let limit = self.learned_limit.as_ref();
        let learned_limit = limit.map(|limit| LearnedLimitInput {
            kbps: limit.kbps,
            observed_month: limit_day.map(|(month, _)| month),
            observed_day: limit_day.map(|(_, day)| day),
        });
        ConnectionStateInput {
            probe,
            playback_sample,
            learned_limit,
            auto_budget_kbps: self.auto_budget_kbps,
        }
    }

    /// When the server learned its limit, in Unix seconds.
    pub fn limit_learned_at(&self) -> Option<i64> {
        let ticks = self.learned_limit.as_ref()?.observed_at.ticks()?;
        Some(ticks.div_euclid(TICKS_PER_SECOND))
    }
}

/// Asks the server for both, one after the other. Without a schedule there is no state either. A server that refuses the state
/// has none to show, which is not a failure.
pub fn read(session: &ApiSession) -> Result<(Option<Schedule>, Option<ConnectionState>), ApiError> {
    let stop = Stop::default();
    let offer = session.with_login(&stop, session::capabilities)?;
    // An answer without a body isn't one.
    let offer = offer.ok_or(ApiError::Unreadable)?;
    let Some(schedule) = Schedule::of(&offer, &session.server) else {
        return Ok((None, None));
    };
    let state = match session.with_login(&stop, connection::state) {
        Ok(json) => serde_json::from_str(json.get()).map_err(|_| ApiError::Unreadable)?,
        Err(ApiError::Refused(_)) => None,
        Err(error) => return Err(error),
    };
    Ok((Some(schedule), state))
}
