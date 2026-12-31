//! ass-rs in the overlay's terms, with made-up scripts and the app's own font.

use super::fonts::tests::{FAMILY, FONT, OneFont};
use super::*;

const HEAD: &str = "[Script Info]
ScriptType: v4.00+
PlayResX: 640
PlayResY: 360

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Gone,36,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,10,10,20,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
";
/// A square of 100 pixels from 40, 60 in the script's 640 x 360.
const SQUARE: &str = "{\\an7\\pos(40,60)\\p1}m 0 0 l 100 0 100 100 0 100";

/// A line from 1 to 3 seconds for each text.
fn script(texts: &[&str]) -> String {
    let line = |text: &&str| format!("Dialogue: 0,0:00:01.00,0:00:03.00,Default,,0,0,0,,{text}\n");
    HEAD.to_owned() + &texts.iter().map(line).collect::<String>()
}

fn session(layout: &Layout) -> Session {
    Session::new(Arc::new(OneFont), layout)
}

fn load(session: &Session, texts: &[&str]) -> Track {
    let loaded = session.load(script(texts).as_bytes(), "Arial");
    loaded.expect("no failure").expect("a script")
}

/// Where the masks are, how large, and in which colour.
fn places(track: &Track) -> Vec<(i32, i32, u32, u32, u32)> {
    let masks = track.masks();
    masks
        .map(|mask| (mask.x, mask.y, mask.width, mask.height, mask.color))
        .collect()
}

/// The first column and row that a mask covers, and the ones after its last.
fn covered(track: &Track) -> (i32, i32, i32, i32) {
    let mut area = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for mask in track.masks() {
        for (row, y) in mask.rows().zip(mask.y..) {
            for (_, x) in row.iter().zip(mask.x..).filter(|(each, _)| **each > 127) {
                area = (
                    area.0.min(x),
                    area.1.min(y),
                    area.2.max(x + 1),
                    area.3.max(y + 1),
                );
            }
        }
    }
    area
}

#[test]
fn a_line_is_drawn_in_its_time_only() {
    let mut session = session(&Layout::full(640, 360));
    let mut track = load(&session, &["Line"]);
    assert_eq!(track.events(), 1);
    for (now_ms, is_changed, is_shown) in [
        (-5, true, false),
        (0, false, false),
        (999, false, false),
        (1000, true, true),
        (2999, false, true),
        (3000, true, false),
        (9000, false, false),
    ] {
        assert_eq!(
            session.render(&mut track, now_ms),
            Ok(is_changed),
            "{now_ms}"
        );
        assert_eq!(track.masks().next().is_some(), is_shown, "{now_ms}");
    }
}

#[test]
fn a_colour_has_transparency_last_and_not_opacity() {
    let mut session = session(&Layout::full(640, 360));
    // The script's colours are written blue first, and its alpha is transparency.
    let text = SQUARE.replace("\\p1", "\\1c&H102030&\\1a&H40&\\p1");
    let mut track = load(&session, &[&text]);
    session.render(&mut track, 1000).expect("a picture");
    let colors: Vec<u32> = track.masks().map(|mask| mask.color).collect();
    assert_eq!(colors, [0x3020_1040]);
}

#[test]
fn black_bars_move_the_picture_and_dont_stretch_it() {
    // Twice as large as the script, with bars of 100 rows above and below, and columns of 40 and 20 at the sides.
    let layout = Layout {
        video_x: 40.0,
        video_y: 100.0,
        video_w: 1280.0,
        video_h: 720.0,
        ..Layout::full(1340, 920)
    };
    let mut session = session(&layout);
    let mut track = load(&session, &[SQUARE]);
    session.render(&mut track, 1000).expect("a picture");
    let (left, top) = (40 + 2 * 40, 100 + 2 * 60);
    assert_eq!(covered(&track), (left, top, left + 200, top + 200));

    // Another place for the same video is another picture, though ass-rs draws the same.
    session.set_layout(&Layout {
        video_y: 0.0,
        ..layout
    });
    assert_eq!(session.render(&mut track, 1000), Ok(true));
    assert_eq!(covered(&track).1, 2 * 60);
    assert_eq!(session.render(&mut track, 1000), Ok(false));

    // Another size.
    session.set_layout(&Layout::full(640, 360));
    assert_eq!(session.render(&mut track, 1000), Ok(true));
    assert_eq!(covered(&track), (40, 60, 140, 160));
}

#[test]
fn without_a_video_nothing_is_drawn() {
    let layout = Layout {
        video_w: 0.0,
        video_h: 0.0,
        ..Layout::full(640, 360)
    };
    let mut session = session(&layout);
    let mut track = load(&session, &["Line"]);
    assert_eq!(session.render(&mut track, 1000), Ok(true));
    assert_eq!(places(&track), []);
    session.set_layout(&Layout::full(640, 360));
    assert_eq!(session.render(&mut track, 1000), Ok(true));
    assert_ne!(places(&track), []);
}

#[test]
fn blur_goes_by_the_videos_size() {
    let blurred = SQUARE.replace("\\p1", "\\blur8\\p1");
    let width = |storage_width: f32| {
        let mut session = session(&Layout::full(640, 360));
        session.place.storage = (storage_width as u32, storage_width as u32 * 9 / 16);
        let mut track = load(&session, &[&blurred]);
        session.render(&mut track, 1000).expect("a picture");
        track.masks().next().expect("a square").width
    };
    // A blur is as wide as in the video: narrower in a frame that shows it smaller.
    assert!(width(1920.0) < width(640.0));
}

#[test]
fn only_another_picture_is_a_change() {
    let mut session = session(&Layout::full(640, 360));
    let moving = "{\\move(40,60,240,60)\\an7}Moves";
    let mut track = load(&session, &["Stays", moving]);
    assert_eq!(session.render(&mut track, 1000), Ok(true));
    let first = places(&track);
    assert_eq!(session.render(&mut track, 1000), Ok(false));
    assert_eq!(session.render(&mut track, 2000), Ok(true));
    assert_ne!(places(&track), first);

    let fading = "{\\fad(1000,0)}Fades";
    let mut track = load(&session, &[fading]);
    assert_eq!(session.render(&mut track, 1500), Ok(true));
    let (half, places_before) = (places(&track), places(&track).len());
    assert_eq!(session.render(&mut track, 1700), Ok(true));
    assert_eq!(places(&track).len(), places_before);
    assert_ne!(places(&track)[0].4, half[0].4, "the colour's transparency");
}

#[test]
fn a_mask_is_the_same_only_with_the_same_place_size_colour_and_buffer() {
    let mask = |x, color, coverage: &Arc<Vec<u8>>| RenderBitmap::Coverage {
        width: 2,
        height: 1,
        coverage: Arc::clone(coverage),
        x,
        y: 0,
        color,
    };
    let (white, red) = ([255; 4], [255, 0, 0, 255]);
    let (one, alike) = (Arc::new(vec![1, 2]), Arc::new(vec![1, 2]));
    assert!(is_same(&mask(1, white, &one), &mask(1, white, &one)));
    assert!(!is_same(&mask(1, white, &one), &mask(2, white, &one)));
    assert!(!is_same(&mask(1, white, &one), &mask(1, red, &one)));
    assert!(!is_same(&mask(1, white, &one), &mask(1, white, &alike)));
}

#[test]
fn what_cant_be_drawn_is_no_mask() {
    let coverage = |width, height, bytes: usize| RenderBitmap::Coverage {
        width,
        height,
        coverage: Arc::new(vec![255; bytes]),
        x: i32::MAX,
        y: -3,
        color: [1, 2, 3, 255],
    };
    let shown = [
        coverage(0, 4, 0),
        coverage(4, 0, 0),
        // Fewer bytes than pixels.
        coverage(2, 2, 3),
        RenderBitmap::Rgba {
            width: 1,
            height: 1,
            pixels: Arc::new(vec![255; 4]),
            x: 0,
            y: 0,
        },
        coverage(2, 2, 4),
    ];
    let masks: Vec<Mask<'_>> = Masks {
        rest: shown.iter(),
        corner: (10, 10),
    }
    .collect();
    let expected = Mask {
        x: i32::MAX,
        y: 7,
        width: 2,
        height: 2,
        stride: 2,
        coverage: &[255; 4],
        color: 0x0102_0300,
    };
    assert_eq!(masks, [expected]);
}

#[test]
fn what_libass_doesnt_take_is_refused() {
    let session = session(&Layout::full(640, 360));
    for refused in ["not a script", "[Script Info]\n[Events]\n"] {
        let loaded = session.load(refused.as_bytes(), "Arial");
        assert!(matches!(loaded, Ok(None)), "{refused}");
    }
}

#[test]
fn a_font_of_the_films_is_used_before_the_systems() {
    /// A system without fonts.
    struct NoFonts;

    impl SystemFonts for NoFonts {
        fn installed(&self) -> Arc<fonts::Installed> {
            let none =
                fonts::Installed::new(fontdb::Database::new(), fonts::Way::Folder, Duration::ZERO);
            Arc::new(none)
        }

        fn fallback(&self, _: Option<char>) -> Option<String> {
            None
        }
    }

    let mut session = Session::new(Arc::new(NoFonts), &Layout::full(640, 360));
    let line = format!("{{\\fn{FAMILY}}}Line");
    let mut track = load(&session, &[&line]);
    // Without any font there is no picture, and libass gets the script.
    assert_eq!(session.render(&mut track, 1000), Err(Why::RenderError));
    session.add_font(FONT.to_vec());
    session.add_font(b"not a font".to_vec());
    session.add_font(Vec::new());
    let mut track = load(&session, &[&line]);
    session.render(&mut track, 1000).expect("a picture");
    assert_ne!(places(&track), []);
    // They stay for the scripts after one that libass drew.
    session.rest();
    let mut track = load(&session, &[&line]);
    session.render(&mut track, 1000).expect("a picture");
    assert_ne!(places(&track), []);
}

#[test]
fn a_script_gets_its_own_default_family() {
    let mut session = session(&Layout::full(640, 360));
    let mut first = load(&session, &["Line"]);
    session.render(&mut first, 1000).expect("a picture");
    let text = script(&["Line"]);
    let other = session.load(text.as_bytes(), "Yu Gothic UI");
    let mut other = other.expect("no failure").expect("a script");
    session.render(&mut other, 1000).expect("a picture");
    let family = session.drawing.as_ref().map(|each| each.default_family);
    assert_eq!(family, Some("Yu Gothic UI"));
}

#[test]
fn a_panic_ends_as_a_reason_and_the_next_script_is_drawn() {
    /// A system that fails while text looks for a font, or while the fonts are listed.
    struct Broken {
        lists: bool,
    }

    impl SystemFonts for Broken {
        fn installed(&self) -> Arc<fonts::Installed> {
            assert!(self.lists, "no list");
            OneFont.installed()
        }

        fn fallback(&self, _: Option<char>) -> Option<String> {
            panic!("no fallback")
        }
    }

    let layout = Layout::full(640, 360);
    let mut session = Session::new(Arc::new(Broken { lists: false }), &layout);
    let mut track = load(&session, &["Line"]);
    assert_eq!(session.render(&mut track, 1000), Err(Why::StartPanic));
    assert_eq!(track.text(), script(&["Line"]));

    let mut session = Session::new(Arc::new(Broken { lists: true }), &layout);
    let mut track = load(&session, &["Line"]);
    assert_eq!(session.render(&mut track, 1000), Err(Why::RenderPanic));
    assert!(session.drawing.is_none());
    // A drawing needs no font.
    let mut track = load(&session, &[SQUARE]);
    assert_eq!(session.render(&mut track, 1000), Ok(true));
    assert_eq!(covered(&track), (40, 60, 140, 160));
}

/// Every frame has letters of its own, which would pile up to twice the limit in ass-rs's caches. The limit is checked between
/// frames, so that one frame can go beyond it.
#[test]
fn what_is_kept_between_frames_has_a_limit() {
    let mut session = session(&Layout::full(3840, 2160));
    let growing = "{\\an5\\fs150\\bord4\\t(1000,3000,\\fscx200\\fscy200)}GROWS";
    let mut track = load(&session, &[growing]);
    let mut most = 0;
    for now_ms in (1000..3000).step_by(40) {
        session.render(&mut track, now_ms).expect("a picture");
        let drawing = session.drawing.as_ref().expect("a renderer");
        most = most.max(drawing.renderer.cache_usage().masks);
    }
    let limit = CACHE_LIMITS.masks;
    assert!(most > limit / 2, "{most} bytes are too few to tell");
    assert!(most < limit + limit / 4, "{most} bytes");
}
