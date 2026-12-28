//! What the viewer set in Windows, the network, the pictures' folder and links.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use bale_core::connection_speed::{Link, Network, Transport};
use bale_core::system_captions::CaptionProperties;
use serde_json::json;

use super::super::lock;
use super::fake::{Facts, REFUSED, console, series_x};

fn is_offline(connectivity: Result<Vec<i32>, i32>) -> bool {
    let facts = Facts {
        connectivity,
        ..series_x()
    };
    let (console, ..) = console(facts);
    console.follow_network(|| {});
    console.is_offline()
}

#[test]
fn any_connection_that_reaches_something_will_do() {
    // A server on the same network needs no internet.
    for levels in [vec![1], vec![0, 2], vec![3], vec![0, 0, 1]] {
        assert!(!is_offline(Ok(levels)));
    }
    assert!(is_offline(Ok(vec![0, 0])));
    assert!(is_offline(Ok(vec![])));
    // What Windows can't say isn't taken for an outage.
    assert!(!is_offline(Err(REFUSED)));
}

#[test]
fn the_network_is_read_once_and_with_each_change() {
    let (console, fake, _) = console(series_x());
    lock(&fake.facts).connectivity = Ok(vec![]);
    assert!(!console.is_offline());
    let heard = Arc::new(AtomicU32::new(0));
    let follow = || {
        let heard = Arc::clone(&heard);
        console.follow_network(move || {
            // Whoever hears of it finds the new state.
            assert!(!console.is_offline());
            heard.fetch_add(1, Ordering::Relaxed);
        });
    };
    follow();
    assert!(console.is_offline());
    lock(&fake.facts).connectivity = Ok(vec![3]);
    // Until Windows says that something changed, nothing is asked again.
    assert!(console.is_offline());
    assert_eq!(console.network_changes(), 0);
    // The shell comes again.
    follow();
    assert_eq!(fake.network_changes(), 1);
    assert_eq!(
        (console.network_changes(), heard.load(Ordering::Relaxed)),
        (1, 1)
    );
    assert!(!console.is_offline());
}

#[test]
fn a_test_of_the_speed_knows_the_connection() {
    let network = |link| {
        let facts = Facts { link, ..series_x() };
        console(facts).0.network()
    };
    assert_eq!(network(Err(REFUSED)), Network::default());
    assert_eq!(network(Ok(None)), Network::default());
    let mobile = Link {
        is_cellular: true,
        ..Link::default()
    };
    let expected = Network {
        is_metered: true,
        transport: Transport::Cellular,
    };
    assert_eq!(network(Ok(Some(mobile))), expected);
}

#[test]
fn captions_are_read_each_time() {
    let (console, fake, _) = console(Facts {
        captions: Err(REFUSED),
        ..series_x()
    });
    assert_eq!(console.caption_style(), None);
    assert!(
        console
            .answer(&json!({ "ask": "caption_style" }))
            .unwrap()
            .is_null()
    );
    let line = "System captions: read FAILS (0x80004005)";
    assert_eq!(fake.lines(), [line, line]);
    lock(&fake.facts).captions = Ok(CaptionProperties {
        font_opacity: 1,
        ..CaptionProperties::default()
    });
    let style = console.answer(&json!({ "ask": "caption_style" })).unwrap();
    assert_eq!(style["font_opacity"], 100);
}

#[test]
fn high_contrast_is_followed() {
    let (console, fake, _) = console(Facts {
        high_contrast_text: Some(0xFFFF_FFFF),
        ..series_x()
    });
    assert_eq!(console.high_contrast_text(), Some(0xFFFF_FFFF));
    let heard = Arc::new(AtomicU32::new(0));
    let hears = Arc::clone(&heard);
    console.follow_high_contrast(move || _ = hears.fetch_add(1, Ordering::Relaxed));
    assert_eq!(
        (fake.contrast_changes(), heard.load(Ordering::Relaxed)),
        (1, 1)
    );
}

#[test]
fn what_windows_doesnt_follow_is_in_the_log() {
    let (console, fake, _) = console(Facts {
        watched: Err(REFUSED),
        ..series_x()
    });
    console.follow_network(|| {});
    console.follow_high_contrast(|| {});
    let lines = fake.lines();
    assert!(
        lines
            .iter()
            .all(|line| line.ends_with("isn't followed: 0x80004005"))
    );
    assert_eq!(lines.len(), 2);
}

#[test]
fn a_link_is_answered_later_and_never_logged() {
    let (console, fake, ui) = console(series_x());
    let answers = Arc::new(AtomicU32::new(0));
    for opens in [Ok(true), Err(REFUSED)] {
        lock(&fake.facts).opens = opens;
        let answered = Arc::clone(&answers);
        console.open_link("https://first.example/trailer", move |opened| {
            assert_eq!(opened, opens);
            answered.fetch_add(1, Ordering::Relaxed);
        });
    }
    assert_eq!(answers.load(Ordering::Relaxed), 0);
    ui.run_one();
    ui.run_one();
    assert_eq!(answers.load(Ordering::Relaxed), 2);
    assert!(fake.lines().is_empty());
}

/// The folder of the process is opened here and nowhere else.
#[test]
fn the_pictures_folder_is_opened_once() {
    let folder = std::env::temp_dir().join(format!("bale-art-{}", std::process::id()));
    let (console, fake, _) = console(series_x());
    let line = "Pictures: the cache folder can't be used";
    console.open_pictures();
    assert_eq!(fake.lines(), [line]);
    lock(&fake.facts).picture_folder = Ok(folder.join("art"));
    console.open_pictures();
    assert_eq!(fake.lines(), [line]);
    assert!(folder.join("art").is_dir());
    _ = std::fs::remove_dir_all(folder);
}
