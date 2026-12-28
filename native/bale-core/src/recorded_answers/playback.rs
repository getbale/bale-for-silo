//! What a player asks: what the server offers, its plans, and how fast the connection is.

use super::*;
use crate::api_session::ApiSession;
use crate::connection_speed::{self, ConnectionState};
use crate::playback_calls::session;

fn run(name: &str, with: &Value, api: Api, _: &Memory) -> Outcome {
    let body = || with["body"].as_str().expect("a body");
    match name {
        "playback.capabilities" => written(session::capabilities(api)),
        "playback.start" => written(session::start(api, body())),
        "playback.replan" => {
            let id = with["session"].as_str().expect("a session").to_owned();
            let asked = session::SessionArguments::new(id, body().to_owned());
            written(session::replan(api, &asked))
        }
        "connection.read" => {
            let session = ApiSession::of_device(api.server.to_owned(), api.headers.to_vec());
            let (_, state) = connection_speed::read(&session)?;
            Ok((json!(state.as_ref().map(state_as_recorded)), None))
        }
        name => panic!("no call {name}"),
    }
}

/// Times in 100 ns since 1970; none for one that the server left out.
fn state_as_recorded(state: &ConnectionState) -> Value {
    json!({
        "connection": state.connection,
        "probe": state.probe.as_ref().map(|probe| json!({
            "kbps": probe.kbps, "lower_bound": probe.lower_bound,
            "measured_at": probe.measured_at.ticks(), "transport": probe.transport,
        })),
        "playback_sample": state.playback_sample.as_ref()
            .map(|sample| json!({ "kbps": sample.kbps, "measured_at": sample.measured_at.ticks() })),
        "learned_limit": state.learned_limit.as_ref()
            .map(|limit| json!({ "kbps": limit.kbps, "observed_at": limit.observed_at.ticks() })),
        "auto_budget_kbps": state.auto_budget_kbps,
    })
}

#[test]
fn offers_and_plans_are_read_as_recorded() {
    replay(
        include_str!("../../tests/fixtures/playback-answers.txt"),
        70,
        run,
    );
}

#[test]
fn the_connection_is_read_as_recorded() {
    replay(
        include_str!("../../tests/fixtures/connection-answers.txt"),
        15,
        run,
    );
}
