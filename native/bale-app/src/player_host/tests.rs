use bale_core::playback_plan::PlaybackPlan;
use bale_core::player_session::delivery_choice::DeliveryChoice;

use serde_json::{Value, json};

use super::debug::Settings;
use super::*;

fn plan(plan: Value) -> PlaybackPlan {
    serde_json::from_value(plan).unwrap()
}

#[test]
fn a_display_goes_by_what_the_server_makes_of_the_film() {
    let size = |delivery: &str| {
        let wish = DisplayWish::of(&plan(json!({
            "delivery": delivery,
            "source": { "width": 3840, "height": 2160, "frame_rate": 24.0 },
            "effective_recipe": { "width": 1920, "frame_rate": 30.0 },
        })));
        (wish.width, wish.height, wish.frame_rate)
    };
    // The file itself comes as it is. A size that the recipe leaves out is the file's.
    assert_eq!(size("original_http"), (Some(3840), Some(2160), Some(24.0)));
    assert_eq!(
        size("server_transcode_hls"),
        (Some(1920), Some(2160), Some(30.0))
    );
    let unknown = DisplayWish::of(&plan(json!({ "delivery": "original_http" })));
    assert_eq!((unknown.width, unknown.frame_rate), (None, None));
}

#[test]
fn without_a_word_of_the_debug_servers_the_player_is_a_viewers() {
    let settings = Settings::default();
    assert_eq!(settings.switches(), Default::default());
    assert!(settings.claims.asks_rav1g());
    assert!(settings.delivery == DeliveryChoice::Auto && !settings.ignores_limits);
}

#[test]
fn some_switches_hold_for_the_next_film() {
    let mut settings = Settings::default();
    settings.overrides.rav1g = vec![("bale_rav1g_perf".to_owned(), "1".to_owned())];
    let mut now = Settings::default();
    now.overrides.tone_map_words = vec!["fixedpeak".to_owned()];
    now.overrides.fast_seek = Some(true);
    settings.take_for_next_film(&now);
    assert_eq!(settings.overrides.tone_map_words, ["fixedpeak"]);
    assert!(settings.overrides.rav1g.is_empty());
    // The attempt's own tuning stays.
    assert_eq!(settings.overrides.fast_seek, None);
}
