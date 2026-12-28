//! Texts that are read and written: codes for signing in, server addresses, subtitle colours, who the app says it is, and what
//! a log may say.

use serde::Deserialize;

use super::*;
use crate::client_identity::ClientIdentity;
use crate::{device_code, dotnet, log_redaction, problem_log, saved_servers, subtitle_appearance};

#[derive(Deserialize)]
struct Number {
    #[serde(deserialize_with = "crate::dotnet::double")]
    value: f64,
    decimals: usize,
}

type Mask = fn(&[u16]) -> Option<Vec<u16>>;

/// A line as the log has it: the same one if there is nothing to mask.
fn logged(line: &Value, mask: Mask) -> Value {
    let line = line.as_str().expect("a line");
    let masked = mask(&line.encode_utf16().collect::<Vec<_>>());
    masked.map_or(json!(line), |masked| {
        json!(String::from_utf16_lossy(&masked))
    })
}

fn run(name: &str, with: &Value, _: Api, _: &Memory) -> Outcome {
    let text = |name: &str| with[name].as_str();
    let some = |name| text(name).expect("a text");
    let answer = match name {
        "device_code.normalize" => json!(device_code::normalize(some("input"))),
        "device_code.display" => json!(device_code::display(some("input"))),
        "device_code.activate_text" => {
            json!(device_code::activate_text(text("uri"), some("complete")))
        }
        "server_address.try_parse" => {
            json!(saved_servers::try_parse_server_address(text("input")))
        }
        "server_address.to_base_url" => json!(saved_servers::to_base_url(some("url"))),
        "server_address.id_for" => json!(saved_servers::id_for(some("url"))),
        "server_address.display_name" => {
            let (fetched, chosen) = (text("fetched_name"), text("user_override_name"));
            json!(saved_servers::server_display_name(
                some("url"),
                fetched,
                chosen
            ))
        }
        "subtitle_appearance.hex" => json!(subtitle_appearance::hex(text("input"))),
        "subtitle_appearance.rgb" => json!(subtitle_appearance::rgb(some("input"))),
        "subtitle_appearance.sanitized" => json!(subtitle_appearance::sanitized(read(with))),
        "client_identity.headers" => json!(read::<ClientIdentity>(with).headers()),
        "dotnet.format_fixed" => {
            let number: Number = read(with);
            json!(dotnet::format_fixed(number.value, number.decimals))
        }
        "log.credentials" => logged(with, log_redaction::mask_credentials),
        "log.production" => logged(with, log_redaction::for_production),
        "problem_log.describe" => json!(problem_log::describe(&read(with))),
        name => panic!("no call {name}"),
    };
    Ok((answer, None))
}

#[test]
fn texts_are_read_and_written_as_recorded() {
    let fixture = include_str!("../../tests/fixtures/text-answers.txt");
    replay(fixture, 700, run);
}

#[test]
fn a_log_says_no_more_than_recorded() {
    let fixture = include_str!("../../tests/fixtures/log-answers.txt");
    replay(fixture, 700, run);
}
