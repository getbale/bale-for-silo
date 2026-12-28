//! Signing in with a code, the account, its profiles and libraries, and signing out.

use super::*;
use crate::account_calls::{device, profiles, session};

fn run(name: &str, with: &Value, api: Api, _: &Memory) -> Outcome {
    match name {
        "device.capability" => written(device::capability(api)),
        "device.start" => written(device::start(api, &read(with))),
        "device.poll" => written(device::poll(api, &read(with))),
        "device.cancel" => written(device::cancel(api, &read(with))),
        "account.me" => written(session::account(api)),
        "account.libraries" => written(profiles::libraries(api)),
        "profiles.list" => written(profiles::list(api)),
        "session.logout" => written(session::logout(api)),
        name => panic!("no call {name}"),
    }
}

#[test]
fn accounts_and_codes_are_read_as_recorded() {
    let fixture = include_str!("../../tests/fixtures/account-answers.txt");
    replay(fixture, 200, run);
}
