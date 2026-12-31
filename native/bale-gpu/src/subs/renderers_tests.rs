//! libass and ass-rs in one process: the same scripts at the same times, and what happens when ass-rs fails. Made-up scripts, with
//! the app's own fonts as the film's.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::*;
use crate::subs::ass_rs::fonts::{Installed, SystemFonts};
use crate::subs::premultiplied;

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;
const FONTS: [&[u8]; 2] = [
    include_bytes!("../../../../assets/app/Fonts/InterTight-Black.ttf"),
    include_bytes!("../../../../assets/app/Fonts/PlusJakartaSans.ttf"),
];
const HEAD: &str = "[Script Info]
ScriptType: v4.00+
PlayResX: 640
PlayResY: 360
ScaledBorderAndShadow: yes

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Inter Tight Black,36,&H00FFFFFF,&H000000FF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,2,2,2,10,10,20,1
Style: Box,Plus Jakarta Sans,28,&H0010C0F0,&H000000FF,&H00402010,&H00000000,0,0,0,0,100,100,0,0,3,4,0,8,10,10,20,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
";

/// Which renderer comes next is the process's, so one test at a time.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn renderers(layout: &Layout) -> Renderers {
    let renderers = Renderers::new(layout).expect("libass");
    for (at, font) in FONTS.iter().enumerate() {
        renderers.add_font(&format!("font {at}"), font.to_vec());
    }
    renderers
}

fn load<'a>(renderers: &'a Renderers, choice: Choice, script: &str) -> Loaded<'a> {
    counts().choose(choice);
    let loaded = renderers.load(script.as_bytes());
    counts().choose(Choice::Libass);
    loaded.expect("a script")
}

/// The masks at `now_ms` over each other, as the overlay's blending does it: premultiplied RGBA for each pixel.
fn picture<'a>(
    renderers: &'a Renderers,
    track: &mut Loaded<'a>,
    layout: &Layout,
    now_ms: i64,
) -> Vec<[f32; 4]> {
    let (width, height) = (layout.width as i32, layout.height as i32);
    let mut pixels = vec![[0.0; 4]; (width * height) as usize];
    renderers.ensure_fonts(track);
    renderers.render(track, now_ms, true, |masks| {
        for mask in masks {
            let color = premultiplied(mask.color);
            for (row, y) in mask.rows().zip(mask.y..) {
                for (&covered, x) in row.iter().zip(mask.x..) {
                    if !(0..width).contains(&x) || !(0..height).contains(&y) {
                        continue;
                    }
                    let covered = f32::from(covered) / 255.0;
                    let below = 1.0 - color[3] * covered;
                    let pixel = &mut pixels[(y * width + x) as usize];
                    for (channel, color) in pixel.iter_mut().zip(color) {
                        *channel = color * covered + *channel * below;
                    }
                }
            }
        }
    });
    pixels
}

/// How many pixels differ by more than a rounding error, and the largest difference in 255ths.
fn difference(one: &[[f32; 4]], other: &[[f32; 4]]) -> (usize, u32) {
    let steps = one.iter().zip(other).map(|(one, other)| {
        let steps = one.iter().zip(other).map(|(a, b)| (a - b).abs() * 255.0);
        steps.fold(0.0, f32::max).round() as u32
    });
    steps.fold((0, 0), |(count, largest), step| {
        (count + usize::from(step > 0), largest.max(step))
    })
}

#[test]
fn both_draw_the_same() {
    let _alone = alone();
    let bars = Layout {
        video_y: 45.0,
        video_h: 270.0,
        ..Layout::full(WIDTH, HEIGHT)
    };
    let mut lines = vec![
        ("a line", "Default", "A line of text, and\\Nanother one"),
        ("a box", "Box", "In a box"),
        (
            "colours",
            "Default",
            "{\\1c&H2040C0&\\3c&H00F0F0&\\1a&H60&}See {\\1c&HFF0000&}through",
        ),
        (
            "a place",
            "Default",
            "{\\an7\\pos(33.3,44.4)\\fscx150\\frz20}Turned",
        ),
        ("blur", "Default", "{\\blur3\\bord5}Blurred"),
        ("a move", "Default", "{\\move(100,100,500,250)}Moves"),
        ("a fade", "Default", "{\\fad(1000,500)}Fades"),
        ("karaoke", "Default", "{\\k50}One {\\kf80}two {\\ko40}three"),
        (
            "a clip",
            "Default",
            "{\\clip(200,250,400,330)}Cut at its sides",
        ),
        (
            "a drawing",
            "Default",
            "{\\an7\\pos(40,60)\\p1}m 0 0 b 50 -30 100 30 120 90 l 0 100",
        ),
        (
            "letters",
            "Default",
            "{\\fnPlus Jakarta Sans\\b1}\u{0104}\u{00E9}\u{0151} fi ffl",
        ),
    ];
    if DirectWrite::new().fallback(Some('a')).is_some() {
        // Wine by itself has no font to stand in for others.
        lines.push(("a missing font", "Default", "{\\fnNobody Has This}Line"));
        lines.push(("no family", "Default", "{\\fnsans-serif}Line"));
    }
    let mut wrong = Vec::new();
    for layout in [Layout::full(WIDTH, HEIGHT), bars] {
        let renderers = renderers(&layout);
        for (name, style, text) in &lines {
            let script =
                format!("{HEAD}Dialogue: 0,0:00:01.00,0:00:04.00,{style},,0,0,0,,{text}\n");
            let mut libass = load(&renderers, Choice::Libass, &script);
            let mut ass_rs = load(&renderers, Choice::AssRs, &script);
            assert!(matches!(ass_rs, Loaded::AssRs(_)), "{name}");
            assert_eq!(libass.events(), ass_rs.events(), "{name}");
            assert_eq!(libass.schedule(), ass_rs.schedule(), "{name}");
            for now_ms in [500, 1000, 1437, 2500, 3999, 4000] {
                let one = picture(&renderers, &mut libass, &layout, now_ms);
                let other = picture(&renderers, &mut ass_rs, &layout, now_ms);
                assert!(matches!(ass_rs, Loaded::AssRs(_)), "{name}: ass-rs failed");
                let is_shown = one.iter().any(|pixel| pixel[3] > 0.0);
                assert!(
                    is_shown || !(1001..4000).contains(&now_ms),
                    "{name} {now_ms}"
                );
                let (pixels, largest) = difference(&one, &other);
                if pixels > 0 {
                    wrong.push(format!(
                        "{name} at {now_ms} in {} rows: {pixels} pixels, by {largest} at most",
                        layout.video_h
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_choice_counts_from_the_next_script() {
    let _alone = alone();
    let layout = Layout::full(WIDTH, HEIGHT);
    let renderers = renderers(&layout);
    let script = format!("{HEAD}Dialogue: 0,0:00:01.00,0:00:04.00,Default,,0,0,0,,Line\n");
    let mut track = load(&renderers, Choice::Libass, &script);
    counts().choose(Choice::AssRs);
    picture(&renderers, &mut track, &layout, 1000);
    assert!(matches!(track, Loaded::Libass(_)));
    let next = renderers.load(script.as_bytes()).expect("a script");
    assert!(matches!(next, Loaded::AssRs(_)));
    // Not for live captions, and not for what isn't a script.
    let live = renderers.load_live(HEAD.as_bytes()).expect("a header");
    assert!(matches!(live, Loaded::Libass(_)));
    assert!(renderers.load(b"not a script").is_none());
    counts().choose(Choice::Libass);
}

#[test]
fn libass_takes_a_script_over_in_the_same_frame() {
    /// Its fonts can't be listed.
    struct Broken;

    impl SystemFonts for Broken {
        fn installed(&self) -> Arc<Installed> {
            panic!("no list")
        }

        fn fallback(&self, _: Option<char>) -> Option<String> {
            None
        }
    }

    let _alone = alone();
    let layout = Layout::full(WIDTH, HEIGHT);
    let renderers = renderers(&layout);
    *renderers.ass_rs.borrow_mut() = ass_rs::Session::new(Arc::new(Broken), &layout);
    let script = format!("{HEAD}Dialogue: 0,0:00:01.00,0:00:04.00,Default,,0,0,0,,Line\n");
    let mut libass = load(&renderers, Choice::Libass, &script);
    let expected = picture(&renderers, &mut libass, &layout, 1000);
    let mut track = load(&renderers, Choice::AssRs, &script);
    assert!(matches!(track, Loaded::AssRs(_)));

    renderers.ensure_fonts(&track);
    let mut drawn = 0;
    let masks = renderers.render(&mut track, 1000, false, |masks| drawn = masks.count());
    assert!(drawn > 0 && drawn == masks as usize);
    assert!(matches!(track, Loaded::Libass(_)));
    assert!(renderers.has_taken_over() && !renderers.has_taken_over());
    assert_eq!(track.events(), 1);
    assert!(counts().report().contains("last=start-panic"));
    let taken_over = picture(&renderers, &mut track, &layout, 1000);
    assert_eq!(difference(&expected, &taken_over), (0, 0));
}
