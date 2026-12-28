//! What the window asks the host for, as JSON. An [`Ask::Call`], [`Ask::Attach`], [`Ask::MatchXboxCaptions`] or
//! [`Ask::PlayerBack`] is answered before the host returns; the others have no answer.

use bale_core::connection_speed::Known;
use bale_core::viewer_settings::AskMode;
use serde::{Deserialize, Serialize};

use crate::coming_back::Why;
use crate::host::{Playback, Request};
use crate::navigation::Visit;
use crate::navigation::host::Call;
use crate::navigation::target::Target;

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask<'a> {
    /// Do something for the way between the pages: [`Answer`](crate::navigation::host::Answer).
    Call(Call),
    /// The open login or its profile is another one, or there is none any more. The host has it from the session, and its player
    /// goes by it from now on.
    Session,
    /// A page comes on screen: [`KeptByHost`].
    Attach(Wanted),
    /// The viewer wants subtitles as the Xbox's caption settings have them, or not: [`MatchedCaptions`].
    MatchXboxCaptions { is_on: bool },
    /// Something that a page wants of the host.
    Request {
        page: u64,
        /// The viewer hasn't left it. What only matters on screen is over then, and never gets here.
        is_on_screen: bool,
        /// It is for the viewer who is here.
        is_current: bool,
        request: &'a Request,
    },
    /// The page is not on screen any more: nothing is to be told to it, nor watched for it.
    Closed { page: u64 },
    /// The element that has the pages takes the window's focus.
    TakeFocus,
    /// A screen reader is to find this in that element.
    Reads { whose: Holder },
    /// The player that was made ready opens over the pages. The host says when it is there to be seen.
    PlayerComes,
    /// The player on screen ends now, whatever it does: something else takes its place.
    PlayerLeaves,
    /// It has faded out.
    PlayerIsGone,
    /// Back, for the player: [`Answer::is_done`](crate::navigation::host::Answer) when it took it.
    PlayerBack,
    /// Nothing of this page can be drawn, not even that it can't: the host has to say so, with a Retry, until the page is
    /// closed. None: it isn't about one page.
    CannotDraw { page: Option<u64> },
    /// The fade that was going on is over.
    Settled,
    /// Leaving Bale and coming back ([`Step`](crate::coming_back::Step)): the player closes. The host says when it has, as [`Event`](crate::coming_back::Event).
    ClosePlayer { leave: u64 },
    /// The host frees what the last film left in its own memory, and says when it has, after `wait_ms` at the latest.
    Collect { leave: u64, wait_ms: u64 },
    /// The graphics devices that nobody uses go.
    ReleaseIdle { why: Why },
    /// The system needn't wait for this leave any longer.
    Left { leave: u64 },
    /// A player that was closed goes back to its page.
    PlayerGoesBack,
    /// What is known of the connection to the server is something else: the player's starts go by it.
    Connection(&'a Known),
    /// The player's settings are read again: a start says whether the server's learned limit counts.
    ReadPlaybackSettings,
    /// The viewer leaves Bale: the app ends.
    Exit,
}

/// What a page gets of the host as it comes on screen: what the player reads or keeps too.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct KeptByHost {
    /// With [`Part::Playback`].
    pub playback: Option<Playback>,
    /// With [`Part::OnThisXbox`].
    pub on_this_xbox: Option<PlayerSettings>,
}

/// Of [`OnThisXbox`](crate::host::OnThisXbox).
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct PlayerSettings {
    pub uses_xbox_captions: bool,
    pub buffering_quality_mode: Option<AskMode>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct MatchedCaptions {
    pub is_kept: bool,
    /// What counts now, kept or not.
    pub is_on: bool,
}

/// Who has what a screen reader reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Holder {
    Page,
    Bar,
    /// What is open over the pages.
    Layer,
}

/// What a page is to get of the host as it comes on screen, beside what every page gets.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Wanted {
    pub page: u64,
    /// Which page, for the host's log.
    pub kind: String,
    pub parts: Vec<Part>,
}

/// What the host knows a page for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// The page is somebody's: whoever is signed in can't change under it.
    Viewer,
    /// It starts the player.
    Playback,
    /// It is Settings.
    OnThisXbox,
}

impl Wanted {
    pub fn of(page: u64, target: &Target) -> Self {
        let mut parts = Vec::new();
        if !target.is_nobodys() {
            parts.push(Part::Viewer);
        }
        parts.extend_from_slice(match target {
            Target::Title(_) => &[Part::Playback],
            Target::Settings => &[Part::OnThisXbox],
            _ => &[],
        });
        Self {
            page,
            kind: target.kind().into_owned(),
            parts,
        }
    }
}

impl Visit {
    /// What the way here says to a page that comes on screen.
    pub fn complete(self, attach: &mut crate::host::Attach) {
        attach.current = self.is_current;
        attach.is_under_shell = self.is_under_shell;
        attach.can_go_back = self.can_go_back;
        if let Some(playback) = &mut attach.playback {
            playback.played = self.played;
            playback.saved_tracks = self.saved_tracks;
        }
    }
}

/// Whether a request only says what a screen reader reads of the page. Of a page that the viewer has left it is over.
pub fn is_for_reading(request: &Request) -> bool {
    matches!(
        request,
        Request::Page { .. }
            | Request::Names { .. }
            | Request::Focused { .. }
            | Request::FocusedField { .. }
            | Request::BarItems { .. }
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bale_core::connection_speed::Schedule;
    use serde_json::json;

    use super::*;
    use crate::navigation::target::Title;
    use crate::sign_in_page::Opens;

    fn parts(target: Target) -> Vec<Part> {
        Wanted::of(1, &target).parts
    }

    #[test]
    fn each_page_gets_what_it_needs() {
        assert_eq!(parts(Target::Search), [Part::Viewer]);
        assert_eq!(parts(Target::Home), [Part::Viewer]);
        assert_eq!(
            parts(Target::Title(Title::default())),
            [Part::Viewer, Part::Playback]
        );
        assert_eq!(parts(Target::Settings), [Part::Viewer, Part::OnThisXbox]);
        // Whoever is signed in can change under these.
        assert_eq!(parts(Target::ChangeAccount { is_sample: false }), []);
        assert_eq!(parts(Target::sign_in(Opens::Address, false)), []);
    }

    #[test]
    fn a_page_hears_how_the_viewer_came_to_it() {
        let mut attach = crate::test_visit::attach();
        attach.playback = Some(crate::host::Playback {
            audio: serde_json::from_value(json!({ "decode_codecs": [] })).unwrap(),
            audio_language: None,
            display: None,
            played: None,
            saved_tracks: None,
        });
        let visit = Visit {
            is_current: false,
            is_under_shell: true,
            can_go_back: true,
            played: Some(crate::host::PlayedSeries {
                series_id: "series".into(),
                episode_id: "episode".into(),
                season: None,
                finished: None,
            }),
            saved_tracks: None,
        };
        let played = visit.played.clone();
        visit.complete(&mut attach);
        assert!(!attach.current && attach.is_under_shell && attach.can_go_back);
        assert_eq!(attach.playback.unwrap().played, played);
    }

    fn known() -> Known {
        let state = json!({
            "connection": "c",
            "probe": { "kbps": 48000, "lower_bound": true, "measured_at": "2026-12-23T11:00:00Z", "transport": "wifi" },
            "playback_sample": { "kbps": 52000 },
            "learned_limit": { "kbps": 44000, "observed_at": "2026-10-17T20:00:00Z", "expires_at": null },
            "auto_budget_kbps": 35000,
        });
        Known {
            schedule: Some(Schedule {
                probe: "https://silo.test/probe".into(),
                target_kbps: Some(115_000),
                is_automatic: true,
                max_age: Duration::from_secs(604_800),
            }),
            state: Some(serde_json::from_value(state).unwrap()),
            is_metered: true,
            held_until: Some(17_946_576_000_000_000),
            last_test: "48 Mbps Accepted".into(),
            ..Known::default()
        }
    }

    /// The .NET tests hold the host to the same samples (AppWindowTests).
    #[test]
    fn what_the_window_asks_is_as_the_host_reads_it() {
        let samples = include_str!("../../tests/data/window.json");
        let samples: serde_json::Value = serde_json::from_str(samples).unwrap();
        let mode = Request::SaveSetting {
            setting: crate::host::Setting::BufferingQualityMode,
            value: Some("ask".into()),
        };
        let asks = [
            Ask::Call(Call::ShellComes),
            Ask::Call(Call::LoadPlay {
                page: 4,
                content_id: "film".into(),
                library: None,
            }),
            Ask::Attach(Wanted::of(4, &Target::Title(Title::default()))),
            Ask::Attach(Wanted::of(
                5,
                &Target::who_is_watching(false, Some("sam".into())),
            )),
            Ask::Attach(Wanted::of(6, &Target::sign_in(Opens::Address, false))),
            Ask::Attach(Wanted::of(7, &Target::Settings)),
            Ask::MatchXboxCaptions { is_on: true },
            Ask::Session,
            Ask::Request {
                page: 4,
                is_on_screen: true,
                is_current: false,
                request: &mode,
            },
            Ask::Closed { page: 4 },
            Ask::TakeFocus,
            Ask::Reads { whose: Holder::Bar },
            Ask::PlayerComes,
            Ask::PlayerLeaves,
            Ask::PlayerIsGone,
            Ask::PlayerBack,
            Ask::CannotDraw { page: Some(4) },
            Ask::Settled,
            Ask::ClosePlayer { leave: 1 },
            Ask::Collect {
                leave: 1,
                wait_ms: 3000,
            },
            Ask::ReleaseIdle { why: Why::Suspend },
            Ask::Left { leave: 1 },
            Ask::PlayerGoesBack,
            Ask::Connection(&Known::default()),
            Ask::Connection(&known()),
            Ask::ReadPlaybackSettings,
            Ask::Exit,
        ];
        assert_eq!(json!(asks), samples["asks"]);
        let captions: MatchedCaptions =
            serde_json::from_value(samples["matched_captions"].clone()).unwrap();
        let refused = MatchedCaptions {
            is_kept: false,
            is_on: true,
        };
        assert_eq!(captions, refused);
    }

    #[test]
    fn what_the_host_keeps_is_understood() {
        #[derive(Deserialize)]
        struct Samples {
            attach: [KeptByHost; 3],
        }
        let samples = include_str!("../../tests/data/host.json");
        let Samples { attach } = serde_json::from_str(samples).unwrap();
        let [title, settings, quiet] = attach;
        let playback = title.playback.unwrap();
        let audio = json!({ "decode_codecs": ["aac", "eac3"] });
        assert_eq!(playback.audio, serde_json::from_value(audio).unwrap());
        assert_eq!(playback.audio_language.as_deref(), Some("de"));
        assert!(title.on_this_xbox.is_none() && settings.playback.is_none());
        let expected = PlayerSettings {
            uses_xbox_captions: true,
            buffering_quality_mode: Some(AskMode::Ask),
        };
        assert_eq!(settings.on_this_xbox, Some(expected));
        assert_eq!(quiet.on_this_xbox, Some(PlayerSettings::default()));
    }

    #[test]
    fn what_is_read_of_a_page_goes_with_it() {
        let title = "Movies".to_owned();
        assert!(is_for_reading(&Request::Page { title }));
        assert!(!is_for_reading(&Request::ReadAccount));
    }
}
