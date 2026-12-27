//! What a row does when it is chosen, and what a choice stores.

use bale_core::subtitle_appearance::Appearance;
use bale_core::viewer_settings::Change;

use super::calls::{Call, ChangeKind, PLAYBACK_READ, SUBTITLES_READ};
use super::choices::{Chosen, panel};
use super::facts::Reset;
use super::rows::RowId;
use super::{Draw, Open, Resetting, SettingsPage, Target, accent};
use crate::host::{Button, DecodingMode, Request, Setting};
use crate::page::Step;

const PRIVACY_POLICY: &str = "https://github.com/getbale/bale-for-silo/blob/main/PRIVACY.md";
const SOURCE: &str = "https://github.com/getbale/bale-for-silo";

impl SettingsPage {
    /// A locked row says why and does nothing.
    pub(super) fn select(&mut self, row: RowId) {
        if self.shown.is_locked(row) {
            return;
        }
        match row {
            RowId::Server | RowId::SpeedTestSkipped | RowId::Version => {}
            RowId::Accounts => self.ask(Request::Accounts),
            RowId::Profile => self.ask(Request::SwitchProfile),
            RowId::SignOut => self.ask(Request::SignOut),
            RowId::HomeSections => self.ask(Request::HomeSections),
            RowId::Privacy => self.ask(privacy_policy()),
            RowId::Licences => self.ask(licences()),
            RowId::TestSpeed => self.test_speed(),
            RowId::LearnedLimit => self.reset_learned_limit(),
            RowId::ResetLook => self.ask_to_reset_look(),
            RowId::Accent => {
                let xbox = &self.facts.xbox;
                let chooser = accent::chooser(xbox.accent.as_deref(), &xbox.server_accent);
                self.open = Some(Open::Accent);
                self.draw(Draw::Accent(chooser));
            }
            RowId::Audiobooks => {
                self.keep_switch(Setting::Audiobooks, !self.facts.shows_audiobooks);
            }
            RowId::XboxCaptions => {
                self.keep_switch(
                    Setting::UsesXboxCaptions,
                    !self.facts.xbox.uses_xbox_captions,
                );
            }
            RowId::ForcedSubtitles => {
                let shows = self.facts.known.subtitles.show_forced.value;
                self.change(Change::ShowForcedSubtitles(!shows));
            }
            RowId::DeviceOnly => {
                let is_own = self.facts.known.subtitles.appearance.device_override;
                self.change(Change::AppearanceOfThisDevice(!is_own));
            }
            RowId::Outline => {
                let look = self.facts.known.subtitles.appearance.value.clone();
                self.change(Change::SubtitleAppearance(Appearance {
                    text_outline: !look.text_outline,
                    ..look
                }));
            }
            _ => self.open_panel(row),
        }
    }

    fn open_panel(&mut self, row: RowId) {
        if let Some(panel) = panel(row, &self.facts) {
            self.open = Some(Open::Choices {
                row,
                chosen: panel.chosen,
            });
            self.draw(Draw::Choices(panel.data));
        }
    }

    /// The panel closed itself with this option.
    pub(super) fn choose(&mut self, index: usize) {
        let Some(Open::Choices { row, mut chosen }) = self.open.take() else {
            return;
        };
        // The row can have gone while the panel was over it.
        self.target = match self.shown.place(row) {
            Some(_) => Target::Row(row),
            None => Target::Category(self.category()),
        };
        if index >= chosen.len() {
            return;
        }
        match chosen.swap_remove(index) {
            Chosen::Change(change) => self.change(change),
            Chosen::Keep(setting, value) => self.keep(setting, Some(value)),
            Chosen::Look(edit) => {
                let look = edit.of(&self.facts.known.subtitles.appearance.value);
                self.change(Change::SubtitleAppearance(look));
            }
        }
    }

    // ---- On the server

    /// Nothing is sent while another change of its kind is on its way.
    fn change(&mut self, change: Change) {
        let kind = ChangeKind::of(&change);
        // Next episode's ends the read of the playback settings even then.
        if matches!(change, Change::NextEpisode(_)) {
            self.steps.push(Step::End(PLAYBACK_READ));
        }
        if std::mem::replace(&mut self.changing[kind as usize], true) {
            return;
        }
        match kind {
            ChangeKind::Audio => self.steps.push(Step::End(PLAYBACK_READ)),
            ChangeKind::Subtitles => self.steps.push(Step::End(SUBTITLES_READ)),
            ChangeKind::Episodes | ChangeKind::BufferingQuality => {}
        }
        let viewer = self.viewer;
        self.steps.push(Step::Call(Call::Change { viewer, change }));
    }

    /// Says what the server didn't take, until the next change of its kind that it does.
    pub(super) fn on_changed(&mut self, change: &Change, is_stored: bool) {
        let error = (!is_stored).then(|| {
            let name = name_in_error(change);
            format!("Bale couldn’t save {name} on the server. Try again.")
        });
        let errors = &mut self.facts.errors;
        match ChangeKind::of(change) {
            ChangeKind::Episodes | ChangeKind::BufferingQuality => errors.playback = error,
            ChangeKind::Audio => errors.audio = error,
            ChangeKind::Subtitles => errors.subtitles = error,
        }
    }

    // ---- On this Xbox

    fn keep_switch(&mut self, setting: Setting, on: bool) {
        self.keep(setting, Some(on.to_string()));
    }

    /// Shows at once; the host says whether it could be kept.
    pub(super) fn keep(&mut self, setting: Setting, value: Option<String>) {
        self.set(setting, value.as_deref());
        self.ask(Request::SaveSetting { setting, value });
    }

    pub(super) fn on_kept(&mut self, setting: Setting, is_kept: bool, value: Option<&str>) {
        self.set(setting, value);
        let Some(name) = name_on_this_xbox(setting) else {
            return;
        };
        let error =
            (!is_kept).then(|| format!("Bale couldn’t save {name} on this Xbox. Try again."));
        let errors = &mut self.facts.errors;
        match setting {
            Setting::HardwareDecoding | Setting::SdrWhiteNits => errors.playback = error,
            Setting::UsesXboxCaptions => errors.subtitles = error,
            _ => errors.appearance = error,
        }
    }

    fn set(&mut self, setting: Setting, value: Option<&str>) {
        let is_on = value == Some("true");
        let xbox = &mut self.facts.xbox;
        match setting {
            Setting::OpensLastProfile => xbox.opens_last_profile = is_on,
            Setting::Audiobooks => self.facts.shows_audiobooks = is_on,
            Setting::UsesXboxCaptions => xbox.uses_xbox_captions = is_on,
            Setting::HardwareDecoding => {
                let is_4k_only = value == Some(DecodingMode::Above1080p.name());
                xbox.hardware_decoding = if is_4k_only {
                    DecodingMode::Above1080p
                } else {
                    DecodingMode::On
                };
            }
            Setting::SdrWhiteNits => {
                if let Some(nits) = value.and_then(|value| value.parse().ok()) {
                    xbox.sdr_white_nits = nits;
                }
            }
            Setting::Accent => xbox.accent = value.map(str::to_owned),
            Setting::BufferingQualityMode | Setting::CalendarFilter => {}
        }
    }

    // ---- The connection

    /// A second one waits for nothing: it is ignored.
    fn test_speed(&mut self) {
        if self.facts.xbox.connection.is_testing {
            return;
        }
        self.facts.xbox.connection.is_testing = true;
        self.facts.speed.notice = None;
        self.ask(Request::TestSpeed);
    }

    /// Its row goes with the limit, so focus leaves it first: for the row above it, else the next one down.
    fn reset_learned_limit(&mut self) {
        if self.resetting.is_some() {
            return;
        }
        self.resetting = Some(Resetting::Asked);
        let rows = [RowId::BufferingQuality, RowId::TestSpeed];
        let mut rows = rows
            .into_iter()
            .filter(|row| self.shown.place(*row).is_some());
        self.target = Target::Row(rows.next().unwrap_or(RowId::NextEpisode));
        self.ask(Request::ResetLearnedLimit);
    }

    pub(super) fn on_limit_reset(&mut self, is_done: bool) {
        self.facts.speed.reset = if is_done { Reset::Done } else { Reset::Failed };
        self.resetting = is_done.then_some(Resetting::Reading);
        if is_done {
            self.ask(Request::ReadConnection);
        }
    }

    // ---- The question before the look is reset

    fn ask_to_reset_look(&mut self) {
        self.open = Some(Open::ResetLook);
        self.ask(Request::Question {
            title: "Reset subtitle appearance?".to_owned(),
            text: "This restores every subtitle appearance option to its default.".to_owned(),
            scrolls: false,
            confirm: "Reset",
            alternative: None,
            other: "Cancel",
            first: Button::Other,
        });
    }

    pub(super) fn on_question_answered(&mut self, is_confirmed: bool) {
        if !matches!(self.open, Some(Open::ResetLook)) {
            return;
        }
        self.open = None;
        self.target = Target::Row(RowId::ResetLook);
        if is_confirmed {
            self.change(Change::SubtitleAppearance(Appearance::default()));
        }
    }
}

fn name_in_error(change: &Change) -> &'static str {
    match change {
        Change::NextEpisode(_) => "Next episode",
        Change::NextUpPromptSeconds(_) => "Next up prompt",
        Change::IntroSkipMode(_) => "Skip intros",
        Change::AutoSkipCredits(_) => "Skip credits",
        Change::BufferingQualityMode(_) => "Lower quality when buffering",
        Change::AudioLanguage(_) => "Audio language",
        Change::SubtitleLanguage(_) => "the subtitle language",
        Change::SubtitleMode(_) => "the subtitle behavior",
        Change::ShowForcedSubtitles(_) => "Show Forced Subtitles",
        Change::SubtitleAppearance(_) => "the subtitle appearance",
        Change::AppearanceOfThisDevice(_) => "Only on This Device",
    }
}

/// None: a failure isn't shown.
fn name_on_this_xbox(setting: Setting) -> Option<&'static str> {
    Some(match setting {
        Setting::OpensLastProfile => "the profile preference",
        Setting::Audiobooks => "the top menu preference",
        Setting::UsesXboxCaptions => "Use Device Settings",
        Setting::HardwareDecoding => "the hardware decoding preference",
        Setting::SdrWhiteNits => "the SDR brightness preference",
        Setting::Accent => "the accent colour",
        Setting::BufferingQualityMode | Setting::CalendarFilter => return None,
    })
}

fn privacy_policy() -> Request {
    Request::LinkCode {
        title: "Privacy Policy",
        text: "Scan this code with your phone, or type the address below, to read the full policy.",
        address: PRIVACY_POLICY,
        code: "Scan to read the privacy policy on your phone",
    }
}

fn licences() -> Request {
    Request::LinkCode {
        title: "Licenses",
        text: "Bale is free software under the GNU AGPL, version 3 or later, and includes open-source components under their own licenses. Scan this code, or type the address below, for the source code, the licenses and the notices.",
        address: SOURCE,
        code: "Scan to open Bale's source code and licenses on your phone",
    }
}
