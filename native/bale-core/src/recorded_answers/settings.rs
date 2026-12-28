//! What the viewer set: the films' and the subtitles' settings, the pictures, and the badges on the cards.

use super::*;
use crate::settings_calls;

fn run(name: &str, with: &Value, api: Api, memory: &Memory) -> Outcome {
    let (settings, viewer) = (&memory.settings, memory.settings.viewer());
    match name {
        "settings.artwork" => written(crate::artwork_settings::read(
            api,
            &memory.settings_contract,
        )),
        "settings.playback" => written(
            settings
                .read_playback(api, viewer)
                .map(|()| settings.known().playback),
        ),
        "settings.subtitles" => written(
            settings
                .read_subtitles(api, viewer)
                .map(|()| settings.known().subtitles),
        ),
        "settings.card_overlays" => written(settings_calls::card_overlays(api, &read(with))),
        name => panic!("no call {name}"),
    }
}

#[test]
fn settings_are_read_as_recorded() {
    replay(
        include_str!("../../tests/fixtures/settings-answers.txt"),
        80,
        run,
    );
}

#[test]
fn badges_and_pictures_are_read_as_recorded() {
    replay(
        include_str!("../../tests/fixtures/look-answers.txt"),
        25,
        run,
    );
}
