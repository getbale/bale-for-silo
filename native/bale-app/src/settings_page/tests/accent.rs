//! The accent chooser. The samples are those that the app's first version showed.

use ui::settings_content::Paint;

use super::super::accent::chooser;
use super::*;

/// For the server's accent #8a0011, the presets, and Custom on #14B8A6.
const SAMPLES: [u32; 10] = [
    0xFF3E_181F,
    0xFF23_215B,
    0xFF1B_3948,
    0xFF18_3D33,
    0xFF42_341D,
    0xFF59_2022,
    0xFF59_213E,
    0xFF35_265B,
    0xFF2F_3641,
    0xFF17_3938,
];
const CUSTOM_SAMPLES: [u32; 36] = [
    0xFF51_2A2C,
    0xFF59_2022,
    0xFF59_2022,
    0xFF4A_311E,
    0xFF4A_2F1E,
    0xFF4D_2E1F,
    0xFF3E_341C,
    0xFF42_341D,
    0xFF46_331E,
    0xFF3A_341B,
    0xFF3E_351C,
    0xFF41_351D,
    0xFF2D_3B1B,
    0xFF2D_3B1B,
    0xFF2B_3A1A,
    0xFF1A_3B28,
    0xFF18_3D28,
    0xFF18_3D28,
    0xFF18_3B39,
    0xFF17_3938,
    0xFF17_3B3A,
    0xFF19_3A41,
    0xFF19_3941,
    0xFF19_3A44,
    0xFF22_3750,
    0xFF20_365B,
    0xFF20_325B,
    0xFF30_3458,
    0xFF29_2A5B,
    0xFF23_215B,
    0xFF40_2F54,
    0xFF3F_245B,
    0xFF3E_205B,
    0xFF4D_293E,
    0xFF59_213E,
    0xFF59_203C,
];

#[test]
fn it_has_the_servers_the_presets_and_custom() {
    let data = chooser(Some("#14b8a6"), "#8a0011");
    assert_eq!(data.title, "Accent colour");
    assert_eq!(data.custom_title, "Custom accent");
    let hint = "Left and Right change the colour, Up and Down the shade";
    assert_eq!(data.custom_hint, hint);
    let swatch = |index: usize| (data.swatches[index].0, data.swatches[index].1.as_str());
    assert_eq!(data.swatches.len(), 10);
    assert_eq!(swatch(0), (Paint::Server, "Server · your server’s colour"));
    assert_eq!(swatch(1), (Paint::Color(0xFF4F_46E5), "#4F46E5"));
    assert_eq!(swatch(8), (Paint::Color(0xFF64_748B), "#64748B"));
    assert_eq!(swatch(9), (Paint::Wheel, "Custom"));
    assert_eq!(data.custom[19], (0xFF14_B8A6, "#14B8A6".to_owned()));
    assert_eq!(data.shades, 3);
    assert_eq!(data.samples, SAMPLES);
    assert_eq!(data.custom_samples, CUSTOM_SAMPLES);
}

#[test]
fn the_check_is_on_the_accent_that_counts() {
    let places = |own| {
        let data = chooser(own, "#E3B54B");
        (data.selected, data.custom_selected, data.custom_focus)
    };
    assert_eq!(places(None), (0, None, 1));
    assert_eq!(places(Some("nothing")), (0, None, 1));
    assert_eq!(places(Some("#10b981")), (3, None, 1));
    assert_eq!(places(Some("#4F46E5")), (1, Some(29), 29));
    assert_eq!(places(Some("#22C55E")), (9, Some(16), 16));
    assert_eq!(places(Some("#123456")), (9, None, 1));
}

fn open_on(accent: Option<&str>) -> Visit {
    let accent = accent.map(str::to_owned);
    open_with(Library::new(), OnThisXbox { accent, ..xbox() })
}

#[test]
fn the_row_names_the_accent() {
    let label = |own| value(&open_on(own), "Appearance", "Accent colour").to_owned();
    assert_eq!(label(None), "Server");
    assert_eq!(label(Some("#4f46e5")), "#4F46E5");
    assert_eq!(label(Some("#14B8A6")), "Custom");
}

fn saved(accent: Option<&str>) -> Request {
    Request::SaveSetting {
        setting: Setting::Accent,
        value: accent.map(str::to_owned),
    }
}

#[test]
fn a_swatch_is_kept_on_this_xbox() {
    let mut visit = open_on(Some("#4F46E5"));
    visit.select("Appearance", "Accent colour");
    assert_eq!(visit.on(), "#4F46E5");
    visit.key(Action::Left);
    assert_eq!(visit.on(), "Server · your server’s colour");
    visit.key(Action::Select);
    assert_eq!(visit.asked.last(), Some(&saved(None)));
    assert_eq!(visit.on(), "Accent colour, Server");

    visit.key(Action::Select);
    visit.key(Action::Right);
    visit.key(Action::Right);
    visit.key(Action::Select);
    assert_eq!(visit.asked.last(), Some(&saved(Some("#0EA5E9"))));
    let told = Told::SettingKept {
        setting: Setting::Accent,
        is_kept: false,
        value: None,
    };
    visit.told(told);
    assert_eq!(visit.on(), "Accent colour, Server");
    let error = "Bale couldn’t save the accent colour on this Xbox. Try again.";
    assert_eq!(visit.screen.results("Appearance"), [error]);
}

#[test]
fn a_custom_colour_and_back() {
    let mut visit = open_on(Some("#14B8A6"));
    visit.select("Appearance", "Accent colour");
    assert_eq!(visit.on(), "Custom");
    visit.key(Action::Select);
    assert_eq!(visit.on(), "#14B8A6");
    visit.key(Action::Back);
    assert_eq!(visit.on(), "Custom");
    let asked = |visit: &Visit| {
        let asked = visit.asked.iter();
        asked
            .filter(|asked| {
                matches!(
                    asked,
                    Request::SaveSetting {
                        setting: Setting::Accent,
                        ..
                    }
                )
            })
            .count()
    };
    visit.key(Action::Back);
    assert_eq!(visit.on(), "Accent colour, Custom");
    assert_eq!(asked(&visit), 0);
    visit.key(Action::Select);
    visit.key(Action::Select);
    visit.key(Action::Down);
    visit.key(Action::Select);
    assert_eq!(visit.asked.last(), Some(&saved(Some("#0D9488"))));
    assert_eq!(asked(&visit), 1);
}
