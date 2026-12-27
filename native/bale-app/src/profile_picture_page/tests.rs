use bale_core::test_http::Reply;
use ui::input::Action as Key;

use super::*;
use crate::test_visit::pictures::PicturesScreen;
use crate::test_visit::{Library, Visit, attach};

/// No server is asked for anything.
struct Nobody;

impl Library for Nobody {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        panic!("{target}")
    }
}

type Pictures = Visit<ProfilePicturePage, PicturesScreen, Nobody>;

/// The editor has this filled in.
fn shown_for(form: ProfileForm) -> Pictures {
    let household = Arc::new(Household::default());
    household.become_sample();
    household.keep_draft(form);
    let page = ProfilePicturePage::new(Start::default(), Arc::clone(&household));
    let mut visit = Visit::of(page, Nobody);
    visit.memory.household = household;
    let mut attach = attach();
    attach.look.accent = 0xFF40_90F0;
    visit.enter_as(attach);
    visit
}

fn shown() -> Pictures {
    let mut form = ProfileForm::default();
    form.name = "Ann".to_owned();
    shown_for(form)
}

impl Pictures {
    fn draft(&self) -> ProfileForm {
        self.memory.household.draft().expect("the form is kept")
    }

    fn keys(&self) -> Vec<String> {
        let pictures = self.screen.content().pictures.iter();
        pictures.map(|picture| picture.key.clone()).collect()
    }
}

#[test]
fn it_opens_on_the_profiles_picture() {
    let mut form = ProfileForm::default();
    form.select_picture(&avatar_presets::batch("identicon", 2)[7], 2);
    let visit = shown_for(form);
    let title = "Choose a picture".to_owned();
    assert_eq!(visit.asked, [Request::Page { title }, Request::FocusPage]);
    let content = visit.screen.content();
    assert_eq!(content.title, "Choose a picture");
    assert_eq!(
        visit.screen.pills(),
        [
            "Identicon",
            "Initials",
            "Bottts",
            "Fun emoji",
            "Pixel art",
            "Shuffle"
        ]
    );
    assert_eq!(visit.screen.style(), "Identicon");
    assert_eq!(content.pictures.len(), 18);
    assert_eq!(visit.screen.current(), Some(7));
    assert_eq!(visit.screen.at(), At::Picture(7));
    assert_eq!(
        (&*content.pictures[7].name, &*content.pictures[8].name),
        ("Picture 8, current", "Picture 9")
    );
    assert_eq!(
        visit.said.last(),
        Some(&(None, "Picture 8, current".to_owned()))
    );
    // The big one is the profile's own, over its name.
    assert_eq!(content.preview.as_ref(), Some(&content.pictures[7].key));
    assert_eq!((content.name.as_str(), content.placeholder), ("Name", true));
    assert_eq!((content.mark, content.mark_ink), (0xFF40_90F0, 0xFF14_1417));
}

#[test]
fn a_picture_that_isnt_among_them_leaves_focus_on_the_first() {
    let mut form = ProfileForm::default();
    let preset = Preset {
        style_id: "fun-emoji".to_owned(),
        seed: "somebody".to_owned(),
    };
    form.select_picture(&preset, 0);
    let visit = shown_for(form);
    assert_eq!(visit.screen.current(), None);
    assert_eq!(visit.screen.at(), At::Picture(0));
}

#[test]
fn initials_have_no_pictures() {
    let mut form = ProfileForm::default();
    form.select_style(INITIALS);
    form.name = "Ann".to_owned();
    let visit = shown_for(form);
    let content = visit.screen.content();
    assert!(content.pictures.is_empty() && content.shuffle.is_none());
    assert!(content.preview.as_ref().unwrap().contains("seed=Ann"));
    assert_eq!((content.name.as_str(), content.placeholder), ("Ann", false));
    assert_eq!(visit.screen.at(), At::Pill(1));
}

#[test]
fn a_choice_goes_back_to_the_editor_with_it() {
    let mut visit = shown();
    visit.press_pill("Shuffle");
    let preset = avatar_presets::batch("fun-emoji", 1)[4].clone();
    visit.press_at(At::Picture(4));
    assert_eq!(visit.asked.last(), Some(&Request::GoBack));
    let draft = visit.draft();
    assert_eq!(draft.avatar(), preset.reference());
    assert_eq!((draft.name.as_str(), draft.batch()), ("Ann", 1));
    visit.leave();
    assert!(visit.memory.household.is_managed());
}

#[test]
fn initials_are_a_choice_of_their_own() {
    let mut visit = shown();
    visit.press_pill("Initials");
    assert_eq!(visit.asked.last(), Some(&Request::GoBack));
    assert_eq!(visit.draft().style(), INITIALS);
    assert_eq!(visit.draft().avatar(), "preset:dicebear:initials:Ann");
}

#[test]
fn another_style_or_set_changes_nothing_yet() {
    let mut visit = shown();
    let before = visit.draft().avatar();
    let first = visit.keys();
    visit.press_pill("Bottts");
    assert_eq!(visit.screen.style(), "Bottts");
    assert_eq!(visit.screen.at(), At::Pill(2));
    let bottts = visit.keys();
    assert_ne!(bottts, first);
    assert_eq!(visit.screen.current(), None);
    visit.press_pill("Shuffle");
    assert_ne!(visit.keys(), bottts);
    assert_eq!(visit.screen.at(), At::Pill(5));
    // The profile's own style shows the set its picture is from, and Down goes to that.
    visit.press_pill("Fun emoji");
    assert_eq!(visit.keys(), first);
    assert_eq!(visit.screen.current(), Some(0));
    // The style that is there stays as it is.
    visit.press_pill("Shuffle");
    let shuffled = visit.keys();
    visit.press_pill("Fun emoji");
    assert_eq!(visit.keys(), shuffled);
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.asked.last(), Some(&Request::GoBack));
    assert_eq!(visit.draft().avatar(), before);
}

#[test]
fn down_from_the_styles_goes_to_the_picture_that_was_left() {
    let mut visit = shown();
    for key in [Key::Right, Key::Right, Key::Up] {
        assert!(visit.go(key));
    }
    assert_eq!(visit.screen.at(), At::Pill(3));
    assert!(visit.go(Key::Down));
    assert_eq!(visit.screen.at(), At::Picture(2));
    // Another set starts with its first one.
    visit.press_pill("Shuffle");
    assert!(visit.go(Key::Down));
    assert_eq!(visit.screen.at(), At::Picture(0));
    // Up from the styles is the bar's.
    assert!(visit.go(Key::Up));
    assert!(!visit.go(Key::Up) && !visit.go_on(Key::Up));
}

#[test]
fn focus_comes_back_to_where_it_was() {
    let mut visit = shown();
    assert!(visit.go(Key::Down));
    visit.asked.clear();
    visit.told(Told::RestoreFocus);
    assert_eq!(visit.asked, [Request::FocusPage]);
    assert_eq!(visit.screen.at(), At::Picture(6));
}

#[test]
fn leaving_for_another_page_ends_the_managing() {
    let mut visit = shown();
    visit.leave();
    assert!(!visit.memory.household.is_managed());
}

#[test]
fn a_page_of_a_viewer_who_has_left_shows_nothing() {
    let mut visit = shown();
    visit.leave();
    let mut attach = attach();
    attach.current = false;
    visit.asked.clear();
    visit.enter_as(attach);
    assert!(visit.screen.content.is_none());
    assert!(matches!(&visit.asked[..], [Request::Page { .. }]));
}

#[test]
fn the_pictures_come_from_their_addresses() {
    let mut visit = shown();
    let mut keys = visit.keys();
    keys.push("nobody's".to_owned());
    let place = 0;
    let event = avatars_content::Event::Want(keys);
    let steps = visit.page.step(Event::Drawn { event, place });
    let [Step::Pictures(pictures)] = &steps[..] else {
        panic!("only pictures");
    };
    assert_eq!(pictures.len(), 19);
    let (known, unknown) = pictures.split_at(18);
    let has_own = |(key, address): &(String, Option<_>)| {
        let address: &Option<bale_core::catalog::address::Address> = address;
        address.as_ref().is_some_and(|address| address.url() == key)
    };
    assert!(known.iter().all(has_own));
    assert!(unknown[0].1.is_none());
}

/// ProfilesLayoutTests in C#.
#[test]
fn the_pictures_end_on_the_safe_bottom() {
    let places = places(&TOKENS);
    let near = |a: f32, b: f32| (a - b).abs() < 0.001;
    assert!(near(places.pills.1, 123.0) && near(places.top, 171.0));
    assert!(near(places.pitch, 124.75));
    assert!(near(
        places.bottom,
        places.top + 2.0 * places.pitch + places.size
    ));
    assert!(near(places.pills.0 + places.pills.2, 689.0));
    assert!(near(places.preview.0, 705.0));
    assert_eq!((places.preview.2, places.check), (160.0, 24.0));
    assert_eq!(places.lefts.len(), 6);
}
