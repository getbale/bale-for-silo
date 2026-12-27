//! The rows' choices: their names, the panel each opens, and what a chosen one does. A panel's title is its row's label.

use bale_core::subtitle_appearance::Appearance;
use bale_core::viewer_settings::{
    AskMode, Change, NextEpisodeMode, ORIGINAL_LANGUAGE, Setting as Known, SubtitleMode,
};
use ui::settings_content::ChoiceData;

use super::facts::{Facts, next_episode};
use super::languages;
use super::rows::RowId;
use super::subtitle_look::{self, LookEdit};
use crate::host::{DecodingMode, Setting};

pub const SAMPLE: &str = "Subtitles will look like this";
pub const PROFILE_SETTING: &str = "Profile setting";
const USE_PROFILE_SETTING: &str = "Use profile setting";
const HINT: &str = "Back closes without a change";
const ORIGINAL_LANGUAGE_NAME: &str = "Original language";

/// What a chosen option does.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    /// Stores it on the server.
    Change(Change),
    /// Keeps it on this Xbox.
    Keep(Setting, String),
    /// Changes the subtitles' look as it is by then.
    Look(LookEdit),
}

/// A choice panel, and what its options do.
pub struct Panel {
    pub data: ChoiceData,
    pub chosen: Vec<Chosen>,
}

struct Choice {
    label: String,
    is_set: bool,
    chosen: Chosen,
}

fn choice(label: impl Into<String>, is_set: bool, chosen: Chosen) -> Choice {
    Choice {
        label: label.into(),
        is_set,
        chosen,
    }
}

const NEXT_EPISODE: [NextEpisodeMode; 3] = [
    NextEpisodeMode::AutoPlay,
    NextEpisodeMode::Ask,
    NextEpisodeMode::Off,
];
const ASK_MODES: [AskMode; 3] = [AskMode::Never, AskMode::Ask, AskMode::Always];
const SUBTITLE_MODES: [SubtitleMode; 3] =
    [SubtitleMode::Off, SubtitleMode::Auto, SubtitleMode::Always];
const DECODING_MODES: [DecodingMode; 2] = [DecodingMode::On, DecodingMode::Above1080p];
/// Before the episode's end; 0 is at its end.
const PROMPT_SECONDS: [i32; 5] = [0, 10, 30, 60, 120];
/// The white of the reference first, then from dim to bright.
const SDR_WHITES: [i32; 7] = [100, 80, 120, 150, 200, 250, 300];

type Named = (&'static str, &'static str);

const FONT_SIZES: [Named; 5] = [
    ("small", "Small"),
    ("medium", "Medium"),
    ("large", "Large"),
    ("xlarge", "X-Large"),
    ("xxlarge", "XX-Large"),
];
const FONTS: [Named; 3] = [
    ("sans-serif", "Sans-serif"),
    ("serif", "Serif"),
    ("monospace", "Monospace"),
];
const FONT_COLOURS: [Named; 9] = [
    ("#ffffff", "White"),
    ("#facc15", "Yellow"),
    ("#22c55e", "Green"),
    ("#06b6d4", "Cyan"),
    ("#d946ef", "Magenta"),
    ("#ef4444", "Red"),
    ("#3b82f6", "Blue"),
    ("#9ca3af", "Gray"),
    ("#000000", "Black"),
];
/// Of the background and the outline.
const DARK_COLOURS: [Named; 5] = [
    ("#000000", "Black"),
    ("#374151", "Dark Gray"),
    ("#1e3a5f", "Navy"),
    ("#7f1d1d", "Dark Red"),
    ("#14532d", "Dark Green"),
];
const BACKGROUND_STYLES: [Named; 4] = [
    ("none", "No background"),
    ("box", "Box"),
    ("shadow", "Drop Shadow"),
    ("outline", "Outline"),
];
const POSITIONS: [Named; 3] = [
    ("bottom", "Bottom"),
    ("lower-third", "Lower Third"),
    ("top", "Top"),
];

/// The panel of this row; None for a row that opens none.
pub fn panel(row: RowId, facts: &Facts) -> Option<Panel> {
    let choices = choices(row, facts)?;
    let look = &facts.known.subtitles.appearance.value;
    let previews: Vec<_> = choices
        .iter()
        .filter_map(|choice| match &choice.chosen {
            Chosen::Look(edit) => Some(subtitle_look::sample(&edit.of(look))),
            _ => None,
        })
        .collect();
    Some(Panel {
        data: ChoiceData {
            title: row.label().to_owned(),
            hint: HINT.to_owned(),
            selected: choices.iter().position(|choice| choice.is_set),
            sample: if previews.is_empty() { "" } else { SAMPLE }.to_owned(),
            previews,
            checks: None,
            options: choices.iter().map(|choice| choice.label.clone()).collect(),
        },
        chosen: choices.into_iter().map(|choice| choice.chosen).collect(),
    })
}

fn choices(row: RowId, facts: &Facts) -> Option<Vec<Choice>> {
    let playback = &facts.known.playback;
    let look = &facts.known.subtitles.appearance.value;
    Some(match row {
        RowId::ProfileLaunch => [true, false]
            .map(|automatic| {
                let is_set = facts.xbox.opens_last_profile == automatic;
                let chosen = Chosen::Keep(Setting::OpensLastProfile, automatic.to_string());
                choice(profile_launch(automatic), is_set, chosen)
            })
            .into(),
        RowId::HardwareDecoding => DECODING_MODES
            .map(|mode| {
                let is_set = facts.xbox.hardware_decoding == mode;
                let chosen = Chosen::Keep(Setting::HardwareDecoding, mode.name().to_owned());
                choice(decoding_mode(mode), is_set, chosen)
            })
            .into(),
        RowId::SdrBrightness => SDR_WHITES
            .map(|nits| {
                let chosen = Chosen::Keep(Setting::SdrWhiteNits, nits.to_string());
                choice(sdr_white(nits), facts.xbox.sdr_white_nits == nits, chosen)
            })
            .into(),
        RowId::NextEpisode => next_episode_choices(facts),
        RowId::NextUpPrompt => of_this_device(
            &playback.next_up_prompt_seconds,
            &PROMPT_SECONDS,
            prompt_time,
            Change::NextUpPromptSeconds,
        ),
        RowId::SkipIntros => of_this_device(
            &playback.intro_skip_mode,
            &ASK_MODES,
            intro_mode,
            Change::IntroSkipMode,
        ),
        RowId::SkipCredits => of_this_device(
            &playback.auto_skip_credits,
            &[true, false],
            on_off,
            Change::AutoSkipCredits,
        ),
        RowId::BufferingQuality => of_this_device(
            &facts.buffering_quality(),
            &ASK_MODES,
            buffering_mode,
            Change::BufferingQualityMode,
        ),
        RowId::AudioLanguage => audio_languages(facts),
        RowId::SubtitleMode => SUBTITLE_MODES
            .map(|mode| {
                let is_set = facts.known.subtitles.mode.value == mode;
                let chosen = Chosen::Change(Change::SubtitleMode(mode));
                choice(subtitle_mode(mode), is_set, chosen)
            })
            .into(),
        RowId::SubtitleLanguage => subtitle_languages(facts),
        RowId::FontSize => looks(&FONT_SIZES, &look.font_size, LookEdit::FontSize),
        RowId::Font => looks(&FONTS, &look.font_family, LookEdit::Font),
        RowId::Colour => looks(&FONT_COLOURS, &look.font_color, LookEdit::Colour),
        // Text that is fully transparent couldn't be found again.
        RowId::Opacity => percentages(5, look.text_opacity, LookEdit::Opacity),
        RowId::OutlineColour => looks(
            &DARK_COLOURS,
            &look.text_outline_color,
            LookEdit::OutlineColour,
        ),
        RowId::BackgroundStyle => looks(
            &BACKGROUND_STYLES,
            &look.background_style,
            LookEdit::BackgroundStyle,
        ),
        RowId::BackgroundOpacity => {
            percentages(0, look.background_opacity, LookEdit::BackgroundOpacity)
        }
        RowId::BackgroundColour => looks(
            &DARK_COLOURS,
            &look.background_color,
            LookEdit::BackgroundColour,
        ),
        RowId::Position => looks(&POSITIONS, &look.position, LookEdit::Position),
        _ => return None,
    })
}

/// "Use profile setting", then the values that this Xbox can have of its own.
fn of_this_device<T: Copy + PartialEq>(
    setting: &Known<T>,
    values: &[T],
    name: impl Fn(T) -> String,
    change: impl Fn(Option<T>) -> Change,
) -> Vec<Choice> {
    let own = setting.device_override.then_some(setting.value);
    let profile = [use_profile_setting(own.is_none(), change(None))];
    let values = values.iter().map(|value| {
        let is_set = own == Some(*value);
        choice(name(*value), is_set, Chosen::Change(change(Some(*value))))
    });
    profile.into_iter().chain(values).collect()
}

fn use_profile_setting(is_set: bool, change: Change) -> Choice {
    choice(USE_PROFILE_SETTING, is_set, Chosen::Change(change))
}

/// Off is there only on a server that has it.
fn next_episode_choices(facts: &Facts) -> Vec<Choice> {
    let playback = &facts.known.playback;
    let (value, device_override) = next_episode(playback);
    let setting = Known {
        value,
        device_override,
        known: true,
    };
    let count = if playback.next_up_enabled.known { 3 } else { 2 };
    let name = |mode| next_episode_mode(mode).to_owned();
    of_this_device(&setting, &NEXT_EPISODE[..count], name, Change::NextEpisode)
}

fn audio_languages(facts: &Facts) -> Vec<Choice> {
    let playback = &facts.known.playback;
    let setting = &playback.audio_language;
    let own = setting.device_override.then_some(setting.value.as_str());
    // Its name here is the row's value, not "Use profile setting" as in the other panels.
    let profile = Chosen::Change(Change::AudioLanguage(None));
    let mut choices = vec![choice(PROFILE_SETTING, own.is_none(), profile)];
    let change = |tag: String| Chosen::Change(Change::AudioLanguage(Some(tag)));
    if playback.offers_original_language {
        let chosen = change(ORIGINAL_LANGUAGE.to_owned());
        choices.push(choice(ORIGINAL_LANGUAGE_NAME, own == Some(""), chosen));
    }
    let tags = languages::choices(
        own.unwrap_or_default(),
        &playback.audio_language_suggestions,
    );
    choices.extend(tags.into_iter().map(|tag| {
        let is_set = own == Some(tag.as_str());
        choice(languages::name(&tag), is_set, change(tag))
    }));
    choices
}

fn subtitle_languages(facts: &Facts) -> Vec<Choice> {
    let subtitles = &facts.known.subtitles;
    let own = subtitles.language.value.as_str();
    let tags = languages::choices(own, &subtitles.suggestions);
    let tags = [String::new()].into_iter().chain(tags);
    tags.map(|tag| {
        let chosen = Chosen::Change(Change::SubtitleLanguage(tag.clone()));
        choice(subtitle_language(&tag), own == tag, chosen)
    })
    .collect()
}

fn looks(values: &[Named], own: &str, edit: impl Fn(&'static str) -> LookEdit) -> Vec<Choice> {
    let choices = values
        .iter()
        .map(|(value, name)| choice(*name, *value == own, Chosen::Look(edit(value))));
    choices.collect()
}

/// In steps of 5, with the one that is set wherever it lies.
fn percentages(first: i32, own: i32, edit: impl Fn(i32) -> LookEdit) -> Vec<Choice> {
    let mut steps: Vec<i32> = (first..=100).step_by(5).collect();
    if let Err(at) = steps.binary_search(&own) {
        steps.insert(at, own);
    }
    let choices = steps
        .into_iter()
        .map(|value| choice(percent(value), value == own, Chosen::Look(edit(value))));
    choices.collect()
}

// ---- Names, which are the rows' values too

pub fn profile_launch(automatic: bool) -> &'static str {
    if automatic { "Automatic" } else { "Every Time" }
}

pub fn decoding_mode(mode: DecodingMode) -> &'static str {
    match mode {
        DecodingMode::On => "On",
        DecodingMode::Above1080p => "4K Only",
    }
}

pub fn sdr_white(nits: i32) -> String {
    if nits == SDR_WHITES[0] {
        format!("Default ({nits} nits)")
    } else {
        format!("{nits} nits")
    }
}

pub fn next_episode_mode(mode: NextEpisodeMode) -> &'static str {
    match mode {
        NextEpisodeMode::AutoPlay => "Auto-play",
        NextEpisodeMode::Ask => "Ask",
        NextEpisodeMode::Off => "Off",
    }
}

/// In whole minutes from the first one on.
pub fn prompt_time(seconds: i32) -> String {
    match seconds {
        ..=0 => "At end".to_owned(),
        1 => "1 second before end".to_owned(),
        2..60 => format!("{seconds} seconds before end"),
        60..120 => "1 minute before end".to_owned(),
        _ => format!("{} minutes before end", seconds / 60),
    }
}

pub fn intro_mode(mode: AskMode) -> String {
    match mode {
        AskMode::Never => "Never",
        AskMode::Ask => "Ask to skip",
        AskMode::Always => "Skip automatically",
    }
    .to_owned()
}

fn buffering_mode(mode: AskMode) -> String {
    match mode {
        AskMode::Never => "Never",
        AskMode::Ask => "Ask first",
        AskMode::Always => "Automatically",
    }
    .to_owned()
}

/// As the server spells it.
pub fn mode_name(mode: AskMode) -> &'static str {
    match mode {
        AskMode::Never => "never",
        AskMode::Ask => "ask",
        AskMode::Always => "always",
    }
}

pub fn on_off(on: bool) -> String {
    if on { "On" } else { "Off" }.to_owned()
}

/// `tag` is empty for a title's original language.
pub fn audio_language(tag: &str) -> String {
    if tag.is_empty() {
        ORIGINAL_LANGUAGE_NAME.to_owned()
    } else {
        languages::name(tag)
    }
}

pub fn subtitle_language(tag: &str) -> String {
    if languages::is_language(tag) {
        languages::name(tag)
    } else {
        "None".to_owned()
    }
}

pub fn subtitle_mode(mode: SubtitleMode) -> &'static str {
    match mode {
        SubtitleMode::Off => "Off",
        SubtitleMode::Auto => "Auto",
        SubtitleMode::Always => "Always",
    }
}

fn percent(value: i32) -> String {
    format!("{value}%")
}

/// The value of one of the look's rows. What another app has set shows itself when it is none of the choices.
pub fn look_value(row: RowId, look: &Appearance) -> String {
    let (names, value) = match row {
        RowId::FontSize => (&FONT_SIZES[..], &look.font_size),
        RowId::Font => (&FONTS[..], &look.font_family),
        RowId::Colour => (&FONT_COLOURS[..], &look.font_color),
        RowId::Opacity => return percent(look.text_opacity),
        RowId::Outline => return on_off(look.text_outline),
        RowId::OutlineColour => (&DARK_COLOURS[..], &look.text_outline_color),
        RowId::BackgroundStyle => (&BACKGROUND_STYLES[..], &look.background_style),
        RowId::BackgroundOpacity => return percent(look.background_opacity),
        RowId::BackgroundColour => (&DARK_COLOURS[..], &look.background_color),
        RowId::Position => (&POSITIONS[..], &look.position),
        _ => return String::new(),
    };
    let name = names.iter().find(|(known, _)| known == value);
    name.map_or(value.as_str(), |(_, name)| name).to_owned()
}
