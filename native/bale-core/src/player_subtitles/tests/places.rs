//! The clock and the layout.

use crate::player_subtitles::clock::{ClockPush, milliseconds, usable_rate};
use crate::player_subtitles::layout::{Layout, Panel};

fn layout(panel: (f64, f64), scale: (f64, f64), video: (u32, u32)) -> Layout {
    Layout::of(&Panel {
        width: panel.0,
        height: panel.1,
        scale_x: scale.0,
        scale_y: scale.1,
        video_width: video.0,
        video_height: video.1,
    })
}

#[test]
fn a_video_of_unknown_size_fills_the_panel_in_physical_pixels() {
    // The Xbox has 960 x 540 effective pixels, four to one on a 4K display.
    let whole = Layout {
        width: 3840,
        height: 2160,
        scale: (4.0, 4.0),
        video: [0.0, 0.0, 3840.0, 2160.0],
    };
    assert_eq!(layout((960.0, 540.0), (4.0, 4.0), (0, 0)), whole);
    assert_eq!(layout((960.0, 540.0), (4.0, 4.0), (1920, 0)), whole);
}

#[test]
fn a_video_keeps_its_shape_in_the_middle_of_the_panel() {
    let video = |size| layout((960.0, 540.0), (2.0, 2.0), size).video;
    assert_eq!(video((3840, 2160)), [0.0, 0.0, 1920.0, 1080.0]);
    assert_eq!(video((1920, 800)), [0.0, 140.0, 1920.0, 800.0]);
    assert_eq!(video((1440, 1080)), [240.0, 0.0, 1440.0, 1080.0]);
}

#[test]
fn a_small_video_grows_and_both_scales_count() {
    let layout = layout((960.0, 540.0), (2.0, 1.5), (640, 480));
    assert_eq!((layout.width, layout.height), (1920, 810));
    assert_eq!(layout.scale, (2.0, 1.5));
    assert_eq!(layout.video, [420.0, 0.0, 1080.0, 810.0]);
}

#[test]
fn a_panel_without_a_size_has_one_pixel() {
    let (nan, infinite) = (f64::NAN, f64::INFINITY);
    for (panel, scale) in [
        ((0.0, 0.0), (1.0, 1.0)),
        ((nan, 540.0), (0.0, -1.0)),
        ((-5.0, infinite), (nan, infinite)),
    ] {
        let layout = layout(panel, scale, (1920, 1080));
        assert_eq!(layout.width, 1);
        assert!(layout.height >= 1);
        assert_eq!(layout.scale, (1.0, 1.0));
        assert!(layout.video.iter().all(|side| side.is_finite()));
    }
    assert_eq!(layout((1e9, 540.0), (1.0, 1.0), (0, 0)).width, 16_384);
}

#[test]
fn the_first_clock_is_always_due() {
    let mut clock = ClockPush::default();
    assert!(clock.is_due(false, 1.0, 0, false));
    assert!(!clock.is_due(false, 1.0, 50, false));
}

#[test]
fn a_running_clock_is_corrected_once_a_second() {
    let mut clock = ClockPush::default();
    assert!(clock.is_due(true, 1.0, 0, false));
    for now in (100..1000).step_by(100) {
        assert!(!clock.is_due(true, 1.0, now, false));
    }
    assert!(clock.is_due(true, 1.0, 1000, false));
    assert!(!clock.is_due(true, 1.0, 1900, false));
    assert!(clock.is_due(true, 1.0, 2000, false));
}

#[test]
fn a_paused_clock_stays_as_it_is() {
    let mut clock = ClockPush::default();
    assert!(clock.is_due(false, 1.0, 0, false));
    assert!(!clock.is_due(false, 1.0, 60_000, false));
}

#[test]
fn a_change_a_seek_and_a_new_layer_are_told_at_once() {
    let mut clock = ClockPush::default();
    assert!(clock.is_due(true, 1.0, 0, false));
    assert!(clock.is_due(false, 1.0, 10, false));
    assert!(clock.is_due(true, 1.0, 20, false));
    assert!(clock.is_due(true, 1.5, 30, false));
    assert!(!clock.is_due(true, 1.5, 40, false));
    assert!(clock.is_due(true, 1.5, 50, true));
    // The second counts from there.
    assert!(!clock.is_due(true, 1.5, 1040, false));
    assert!(clock.is_due(true, 1.5, 1050, false));
    clock.reset();
    assert!(clock.is_due(true, 1.5, 1060, false));
}

#[test]
fn seconds_become_whole_milliseconds() {
    assert_eq!(milliseconds(0.0), 0);
    assert_eq!(milliseconds(1.2344), 1234);
    assert_eq!(milliseconds(5025.0006), 5_025_001);
    assert_eq!(milliseconds(f64::MAX), i64::MAX / 2);
    for unknown in [-3.0, f64::NAN, f64::INFINITY] {
        assert_eq!(milliseconds(unknown), 0);
    }
}

#[test]
fn a_rate_that_does_not_go_forward_is_normal_speed() {
    assert_eq!(usable_rate(1.25), 1.25);
    for rate in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(usable_rate(rate), 1.0);
    }
}
