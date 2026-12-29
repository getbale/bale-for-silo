//! What this Xbox keeps, and the pages and dialogs that the host shows.

use super::*;
use crate::host::CaptionStyle;

fn saved(setting: Setting, value: &str) -> Request {
    Request::SaveSetting {
        setting,
        value: Some(value.to_owned()),
    }
}

/// The host has done what it was asked for last.
fn kept(visit: &mut Visit, is_kept: bool, value: &str) {
    let Some(Request::SaveSetting { setting, .. }) = visit.asked.last() else {
        panic!("{:?}", visit.asked);
    };
    let told = Told::SettingKept {
        setting: *setting,
        is_kept,
        value: Some(value.to_owned()),
    };
    visit.told(told);
}

#[test]
fn a_choice_is_kept_on_this_xbox() {
    let cases = [
        (
            ("Account", "Profile at launch", Some("Every Time")),
            saved(Setting::OpensLastProfile, "false"),
            ("Appearance", "the profile preference"),
            ("Automatic", "true"),
        ),
        (
            ("Playback", "Hardware decoding", Some("4K Only")),
            saved(Setting::HardwareDecoding, "above_1080p"),
            ("Playback", "the hardware decoding preference"),
            ("On", "on"),
        ),
        (
            ("Playback", "SDR brightness", Some("250 nits")),
            saved(Setting::SdrWhiteNits, "250"),
            ("Playback", "the SDR brightness preference"),
            ("Default (100 nits)", "100"),
        ),
        (
            ("Subtitles", "Use Xbox caption settings", None),
            saved(Setting::UsesXboxCaptions, "true"),
            ("Subtitles", "Use Device Settings"),
            ("Off", "false"),
        ),
        (
            ("Appearance", "Show audiobooks", None),
            saved(Setting::Audiobooks, "false"),
            ("Appearance", "the top menu preference"),
            ("On", "true"),
        ),
    ];
    for ((category, row, option), request, (error_in, name), (before, stored)) in cases {
        let mut visit = open(Library::new());
        let mut choose = || {
            visit.select(category, row);
            if let Some(option) = option {
                visit.choose_option(option);
            }
            assert_eq!(visit.asked.last(), Some(&request));
        };
        choose();
        assert_ne!(value(&visit, category, row), before);
        kept(&mut visit, false, stored);
        assert_eq!(value(&visit, category, row), before);
        let error = format!("Bale couldn’t save {name} on this Xbox. Try again.");
        assert!(visit.screen.results(error_in).contains(&error), "{row}");
        assert_eq!(visit.on(), format!("{row}, {before}"));

        let Request::SaveSetting {
            value: Some(new), ..
        } = &request
        else {
            unreachable!();
        };
        visit.select(category, row);
        if let Some(option) = option {
            visit.choose_option(option);
        }
        kept(&mut visit, true, new);
        assert_ne!(value(&visit, category, row), before);
        assert!(!visit.screen.results(error_in).contains(&error), "{row}");
    }
}

#[test]
fn an_error_under_appearance_stays_for_a_return() {
    let mut visit = open(Library::new());
    visit.select("Appearance", "Show audiobooks");
    kept(&mut visit, false, "true");
    visit.leave();
    enter(&mut visit, xbox());
    assert_eq!(visit.screen.results("Appearance").len(), 1);
}

#[test]
fn the_xboxs_captions_show_in_the_sample() {
    let mut visit = open(Library::new());
    visit.select("Subtitles", "Use Xbox caption settings");
    let style = CaptionStyle {
        font_scale: Some(2.0),
        ..CaptionStyle::default()
    };
    visit.told(Told::CaptionStyle { style: Some(style) });
    kept(&mut visit, true, "true");
    let size = |visit: &Visit| {
        let lines = &visit.screen.content.categories[3].lines;
        lines.iter().find_map(|line| match line {
            settings_content::Line::Sample(_, look) => Some(look.as_ref().unwrap().size),
            _ => None,
        })
    };
    assert_eq!(size(&visit), Some(25.39));
    visit.select("Subtitles", "Use Xbox caption settings");
    kept(&mut visit, true, "false");
    assert_eq!(size(&visit), Some(17.34));
}

#[test]
fn the_host_opens_the_other_pages_and_dialogs() {
    for (category, row, request) in [
        ("Account", "Accounts", Request::Accounts),
        ("Account", "Profile", Request::SwitchProfile),
        ("Account", "Sign out", Request::SignOut),
        ("Appearance", "Home sections", Request::HomeSections),
    ] {
        let mut visit = open(Library::new());
        visit.select(category, row);
        assert_eq!(visit.asked.last(), Some(&request));
    }
}

#[test]
fn the_links() {
    let mut visit = open(Library::new());
    let mut link = |row| {
        visit.select("About", row);
        match visit.asked.last() {
            Some(Request::LinkCode {
                title,
                address,
                code,
                ..
            }) => (*title, *address, *code),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        link("Privacy policy"),
        (
            "Privacy policy",
            "https://github.com/getbale/bale-for-silo/blob/main/PRIVACY.md",
            "Scan to read the privacy policy on your phone"
        )
    );
    assert_eq!(
        link("Licences"),
        (
            "Licences",
            "https://github.com/getbale/bale-for-silo",
            "Scan to open Bale's source code and licences on your phone"
        )
    );
}

#[test]
fn a_row_that_only_informs_does_nothing() {
    let mut visit = open(Library::new());
    let asked = visit.asked.len();
    visit.select("Account", "Server name and address");
    visit.select("About", "App version");
    assert_eq!(visit.asked.len(), asked);
}
