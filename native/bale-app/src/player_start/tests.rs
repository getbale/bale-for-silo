use bale_core::catalog::title::Title;
use bale_core::client_identity::{ClientIdentity, DeviceFacts};
use bale_core::display::hdr_of;
use bale_core::evidence::{Asked, Decoders, Stage, claims_of};
use bale_core::title_choice::Launch;
use serde_json::{Value, json};

use super::{Claims, Wish, times};

fn claims() -> Claims {
    let decoders = Decoders {
        hardware: None,
        software_video: true,
        rav1g: false,
    };
    let asked = Asked {
        rav1g: false,
        hardware_only_above_1080p: false,
    };
    let claims = claims_of(decoders, Stage::default(), hdr_of(None).0, asked);
    Claims::of(&claims.capabilities).unwrap()
}

fn title(files: Value) -> Title {
    let answer =
        json!({ "content_id": "film", "type": "movie", "title": "Night Drive", "versions": files });
    Title::read(answer.to_string().as_bytes(), "https://silo.example").unwrap()
}

fn film() -> Title {
    title(json!([
        { "file_id": "small", "resolution": "720p" },
        { "file_id": "large", "resolution": "1080p" },
    ]))
}

fn launch(file: Option<&str>) -> Launch {
    Launch {
        file_id: file.map(str::to_owned),
        edition_id: None,
        audio_index: Some(1),
        subtitle_index: Some(-1),
        starts_over: false,
    }
}

fn identity() -> ClientIdentity {
    let facts = DeviceFacts {
        is_xbox: true,
        friendly_name: "Den".to_owned(),
        product_name: "Xbox Series X".to_owned(),
        version: [0, 2, 9],
    };
    ClientIdentity::of(&facts, "device".to_owned(), true)
}

fn start(title: &Title, launch: &Launch) -> Result<super::StartArguments, super::Trouble> {
    let wish = Wish {
        title,
        launch,
        display_match: None,
        place: Some(61.5),
    };
    wish.start(&claims(), "own".to_owned(), "new".to_owned(), identity())
}

#[test]
fn a_start_names_the_file_the_picks_and_the_console() {
    let asked = start(&film(), &launch(Some("small"))).unwrap();
    assert_eq!(asked.file_id, "small");
    assert_eq!(
        (asked.audio_index, asked.subtitle_index),
        (Some(1), Some(-1))
    );
    assert_eq!(asked.start_position, Some(61.5));
    assert_eq!(
        (asked.profile_id.as_str(), asked.attempt_id.as_str()),
        ("own", "new")
    );
    let client = asked.client;
    assert_eq!(client.platform, "xbox");
    assert_eq!(client.client_version.as_deref(), Some("0.2.9"));
    assert_eq!(client.client_build.as_deref(), Some("9"));
    assert_eq!(client.client_channel.as_deref(), Some("sideload"));
    assert_eq!(client.device_model.as_deref(), Some("Xbox Series X"));
    assert!(
        asked
            .device
            .audio_decode_codecs
            .iter()
            .any(|codec| codec == "aac")
    );
}

#[test]
fn without_a_picked_file_it_is_the_one_auto_takes() {
    let auto = start(&film(), &launch(None)).unwrap();
    assert_eq!(
        auto.file_id, "small",
        "the server's first, while the display isn't known"
    );
}

#[test]
fn a_file_that_went_or_no_file_at_all_starts_nothing() {
    let gone = start(&film(), &launch(Some("gone"))).err().unwrap();
    assert_eq!(
        gone.line("start"),
        "player: start type=ArgumentException hr=0x80070057"
    );
    assert_eq!(
        gone.reason,
        Some("The selected version is no longer available.")
    );
    let empty = start(&title(json!([])), &launch(None)).err().unwrap();
    assert_eq!(empty.name, "InvalidOperationException");
    assert_eq!(empty.reason, Some("This item has no playable version."));
}

#[test]
fn the_log_has_whole_milliseconds() {
    assert_eq!(
        times(true, 12.5, 33.4),
        "capabilities=13ms (early=yes) start=33ms"
    );
    assert_eq!(
        times(false, 0.0, 1200.0),
        "capabilities=0ms (early=no) start=1200ms"
    );
}
