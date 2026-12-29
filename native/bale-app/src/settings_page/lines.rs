//! The categories and their lines, top to bottom, as they are now (ui-pages.md B.2 item 8).

use bale_core::connection_settings::ConnectionSettingsViewDto;
use bale_core::viewer_settings::NextEpisodeMode;
use ui::settings_content::{Category, Content, Line, Row};

use super::accent;
use super::choices::{
    PROFILE_SETTING, SAMPLE, audio_language, decoding_mode, intro_mode, look_value,
    next_episode_mode, on_off, profile_launch, prompt_time, sdr_white, subtitle_language,
    subtitle_mode,
};
use super::facts::{Facts, Reset, next_episode};
use super::rows::{self, CategoryId, Kind, RowId};
use super::subtitle_look;

const CAPTION_LOCK: &str = "Turn off Use Xbox caption settings to adjust Bale’s subtitle look.";
const NEXT_UP_LOCK: &str = "Locked while Next episode is Off: no prompt appears then. Set it to Auto-play or Ask to choose the time.";

/// What the page shows, and the rows it consists of.
#[derive(Default)]
pub struct Shown {
    pub content: Content,
    /// Of each category, in its order.
    pub rows: Vec<Vec<RowId>>,
}

impl Shown {
    pub fn of(facts: &Facts) -> Self {
        let mut shown = Self {
            content: Content {
                title: "Settings".to_owned(),
                ..Content::default()
            },
            rows: Vec::new(),
        };
        for category in CategoryId::ALL {
            let lines = lines(category, facts);
            shown.rows.push(lines.rows);
            shown.content.categories.push(Category {
                label: category.label().to_owned(),
                plus: false,
                lines: lines.lines,
            });
        }
        shown
    }

    pub fn rows_of(&self, category: CategoryId) -> &[RowId] {
        self.rows.get(category as usize).map_or(&[], Vec::as_slice)
    }

    /// The category and the place in it; None for a row that doesn't show.
    pub fn place(&self, row: RowId) -> Option<(CategoryId, usize)> {
        CategoryId::ALL.into_iter().find_map(|category| {
            let mut rows = self.rows_of(category).iter();
            Some((category, rows.position(|shown| *shown == row)?))
        })
    }

    pub fn is_locked(&self, row: RowId) -> bool {
        let Some((category, index)) = self.place(row) else {
            return false;
        };
        let lines = self.content.categories[category as usize].lines.iter();
        let mut rows = lines.filter_map(|line| match line {
            Line::Row(row) => Some(row),
            _ => None,
        });
        rows.nth(index).is_some_and(|row| row.locked)
    }
}

/// The lines of one category.
#[derive(Default)]
struct Lines {
    lines: Vec<Line>,
    rows: Vec<RowId>,
}

impl Lines {
    fn header(&mut self, title: &str) {
        self.lines.push(Line::Header(title.to_owned()));
    }

    fn row(&mut self, id: RowId, value: impl Into<String>) {
        self.described_row(id, value, id.description());
    }

    fn described_row(&mut self, id: RowId, value: impl Into<String>, description: &str) {
        self.add(id, value.into(), None, description);
    }

    /// `lock`: why the viewer can't change it now.
    fn lockable_row(&mut self, id: RowId, value: impl Into<String>, lock: Option<&str>) {
        self.add(id, value.into(), lock, id.description());
    }

    fn add(&mut self, id: RowId, value: String, lock: Option<&str>, description: &str) {
        self.rows.push(id);
        self.lines.push(Line::Row(Row {
            label: id.label().to_owned(),
            value,
            chevron: id.kind() == Kind::Opens,
            destructive: id.kind() == Kind::Destructive,
            locked: lock.is_some(),
            description: lock.unwrap_or(description).to_owned(),
            account: None,
        }));
    }

    /// A line under the row before it.
    fn result(&mut self, text: Option<&str>) {
        let text = text.filter(|text| !text.is_empty());
        self.lines
            .extend(text.map(|text| Line::Result(text.to_owned())));
    }
}

fn lines(category: CategoryId, facts: &Facts) -> Lines {
    let mut lines = Lines::default();
    match category {
        CategoryId::Account => account(&mut lines, facts),
        CategoryId::Playback => {
            let connection = facts.connection();
            quality(&mut lines, facts, &connection);
            speed(&mut lines, facts, &connection);
            lines.header("VIDEO");
            let decoding = decoding_mode(facts.xbox.hardware_decoding);
            lines.row(RowId::HardwareDecoding, decoding);
            lines.row(RowId::SdrBrightness, sdr_white(facts.xbox.sdr_white_nits));
            episodes(&mut lines, facts);
            lines.result(facts.errors.playback.as_deref());
        }
        CategoryId::Audio => audio(&mut lines, facts),
        CategoryId::Subtitles => subtitles(&mut lines, facts),
        CategoryId::Appearance => {
            lines.row(RowId::Accent, accent::label(facts.xbox.accent.as_deref()));
            lines.row(RowId::HomeSections, "");
            lines.header("TOP MENU");
            lines.row(RowId::Audiobooks, on_off(facts.shows_audiobooks));
            lines.result(facts.errors.appearance.as_deref());
        }
        CategoryId::About => {
            lines.row(RowId::Version, &facts.xbox.app_version);
            lines.row(RowId::Privacy, "");
            lines.row(RowId::Licences, "");
        }
    }
    lines
}

fn account(lines: &mut Lines, facts: &Facts) {
    let xbox = &facts.xbox;
    let server = format!("{} · {}", xbox.server_name, xbox.server_address);
    lines.row(RowId::Server, server);
    lines.row(RowId::Accounts, "");
    lines.row(RowId::Profile, facts.viewer_name());
    let launch = profile_launch(xbox.opens_last_profile);
    lines.row(RowId::ProfileLaunch, launch);
    lines.row(RowId::SignOut, "");
}

fn quality(lines: &mut Lines, facts: &Facts, connection: &ConnectionSettingsViewDto) {
    let reset = facts.speed.reset;
    let limit = connection.learned_limit.as_deref();
    if connection.mode_shown || limit.is_some() || reset == Reset::Done {
        lines.header("QUALITY");
    }
    if connection.mode_shown {
        lines.row(RowId::BufferingQuality, &connection.mode_value);
    }
    if let Some(limit) = limit {
        lines.row(RowId::LearnedLimit, limit);
    }
    lines.result(match reset {
        Reset::Done => Some("Learned connection speed cleared."),
        Reset::Failed if limit.is_some() => Some("Couldn’t reset the limit. Try again."),
        _ => None,
    });
}

/// The lines under Test speed also show on a server that can't measure it, where there is no such row.
fn speed(lines: &mut Lines, facts: &Facts, connection: &ConnectionSettingsViewDto) {
    if connection.connection_shown {
        lines.header("CONNECTION");
    }
    if connection.connection_shown && !connection.skipped {
        lines.row(RowId::TestSpeed, "");
    }
    if connection.skipped {
        let skipped = "Speed tests are skipped on metered networks.";
        lines.row(RowId::SpeedTestSkipped, skipped);
    }
    let is_testing = facts.xbox.connection.is_testing;
    lines.result(is_testing.then_some("Testing…"));
    lines.result(connection.speed_line.as_deref());
    lines.result(connection.notice.as_deref());
    lines.result(connection.budget.as_deref());
}

fn episodes(lines: &mut Lines, facts: &Facts) {
    let playback = &facts.known.playback;
    let (mode, is_own) = next_episode(playback);
    lines.header("EPISODES");
    lines.described_row(
        RowId::NextEpisode,
        of_profile(is_own, next_episode_mode(mode)),
        rows::next_episode_description(playback.next_up_enabled.known),
    );
    lines.lockable_row(
        RowId::NextUpPrompt,
        prompt_time(playback.next_up_prompt_seconds.value),
        (mode == NextEpisodeMode::Off).then_some(NEXT_UP_LOCK),
    );
    let intros = &playback.intro_skip_mode;
    let mode = intro_mode(intros.value);
    lines.row(RowId::SkipIntros, of_profile(intros.device_override, &mode));
    let credits = &playback.auto_skip_credits;
    let skips = on_off(credits.value);
    let credits = of_profile(credits.device_override, &skips);
    lines.row(RowId::SkipCredits, credits);
}

/// Says so when this Xbox has no value of its own.
fn of_profile(is_own: bool, value: &str) -> String {
    if is_own {
        value.to_owned()
    } else {
        format!("{PROFILE_SETTING} · {value}")
    }
}

fn audio(lines: &mut Lines, facts: &Facts) {
    let playback = &facts.known.playback;
    let language = &playback.audio_language;
    let value = if language.device_override {
        audio_language(&language.value)
    } else {
        PROFILE_SETTING.to_owned()
    };
    lines.described_row(
        RowId::AudioLanguage,
        value,
        rows::audio_language_description(playback.offers_original_language),
    );
    lines.result(facts.errors.audio.as_deref());
}

fn subtitles(lines: &mut Lines, facts: &Facts) {
    let settings = &facts.known.subtitles;
    let mode = subtitle_mode(settings.mode.value);
    lines.row(RowId::SubtitleMode, mode);
    let language = subtitle_language(&settings.language.value);
    lines.row(RowId::SubtitleLanguage, language);
    lines.row(RowId::ForcedSubtitles, on_off(settings.show_forced.value));

    lines.header("LOOK");
    let sample = subtitle_look::sample(&facts.shown_look());
    lines
        .lines
        .push(Line::Sample(SAMPLE.to_owned(), Some(sample)));
    let captions = facts.xbox.uses_xbox_captions;
    lines.row(RowId::XboxCaptions, on_off(captions));
    let lock = captions.then_some(CAPTION_LOCK);
    let is_own = settings.appearance.device_override;
    lines.lockable_row(RowId::DeviceOnly, on_off(is_own), lock);
    for row in LOOK_ROWS {
        if row != RowId::Opacity || settings.text_opacity_supported {
            let value = look_value(row, &settings.appearance.value);
            lines.lockable_row(row, value, lock);
        }
    }
    lines.row(RowId::ResetLook, "");
    lines.result(facts.errors.subtitles.as_deref());
}

const LOOK_ROWS: [RowId; 10] = [
    RowId::FontSize,
    RowId::Font,
    RowId::Colour,
    RowId::Opacity,
    RowId::Outline,
    RowId::OutlineColour,
    RowId::BackgroundStyle,
    RowId::BackgroundOpacity,
    RowId::BackgroundColour,
    RowId::Position,
];
