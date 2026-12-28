//! What the window asks the host for, as JSON. An [`Ask::Call`], [`Ask::Device`], [`Ask::Facts`], [`Ask::Attach`],
//! [`Ask::PlayerBack`], [`Ask::Network`] or [`Ask::LocalDay`] is answered before the host returns; the others have no answer.

use bale_core::connection_speed::Known;
use serde::{Deserialize, Serialize};

use crate::coming_back::Why;
use crate::host::Request;
use crate::navigation::Visit;
use crate::navigation::host::Call;
use crate::navigation::target::{Needs, Target};

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask<'a> {
    /// Do something for the way between the pages: [`Answer`](crate::navigation::host::Answer).
    Call(Call),
    /// What a server gets to know of this Xbox: [`SignInDevice`](crate::host::SignInDevice). Asked once, before anything goes to
    /// a server.
    Device,
    /// The open login or its profile is another one, or there is none any more. The host has it from the session, and its player
    /// goes by it from now on.
    Session,
    /// What a new page starts with: [`Facts`](crate::navigation::target::Facts).
    Facts(Needs),
    /// A page comes on screen: [`Attach`](crate::host::Attach). Before it answers, the host says which colours count now.
    Attach(Wanted),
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
    Closed {
        page: u64,
    },
    /// The element that has the pages takes the window's focus.
    TakeFocus,
    /// A screen reader is to find this in that element.
    Reads {
        whose: Holder,
    },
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
    CannotDraw {
        page: Option<u64>,
    },
    /// The fade that was going on is over.
    Settled,
    /// Leaving Bale and coming back ([`Step`](crate::coming_back::Step)): the player closes. The host says when it has, as [`Event`](crate::coming_back::Event).
    ClosePlayer {
        leave: u64,
    },
    /// The host frees what the last film left in its own memory, and says when it has, after `wait_ms` at the latest.
    Collect {
        leave: u64,
        wait_ms: u64,
    },
    /// The graphics devices that nobody uses go.
    ReleaseIdle {
        why: Why,
    },
    /// The system needn't wait for this leave any longer.
    Left {
        leave: u64,
    },
    ReadAudioOutput,
    /// A player that was closed goes back to its page.
    PlayerGoesBack,
    /// What the system says of the network now: [`Network`](bale_core::connection_speed::Network).
    Network,
    /// What is known of the connection to the server is something else: the player's starts go by it.
    Connection(&'a Known),
    /// The player's settings are read again: a start says whether the server's learned limit counts.
    ReadPlaybackSettings,
    /// The day of this moment, in Unix seconds, on the viewer's calendar: [`LocalDay`].
    LocalDay {
        time: i64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct LocalDay {
    pub month: u32,
    pub day: u32,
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
    /// The library that the page shows, for [`Request::SaveFilter`] and [`Request::Preserve`], which don't name it.
    pub library: Option<Needs>,
}

/// A part of [`Attach`](crate::host::Attach), by its name there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// The accent for texts. A page that is nobody's has none.
    AccentText,
    LocalTime,
    Artwork,
    Playback,
    Tomorrow,
    OnThisXbox,
}

impl Wanted {
    pub fn of(page: u64, target: &Target) -> Self {
        let mut parts = Vec::new();
        if !target.is_nobodys() {
            parts.push(Part::AccentText);
        }
        if target.reads_art() {
            parts.push(Part::Artwork);
        }
        parts.extend_from_slice(match target {
            Target::Calendar => &[Part::LocalTime],
            Target::Title(_) => &[Part::Playback, Part::Tomorrow],
            Target::Settings => &[Part::OnThisXbox],
            _ => &[],
        });
        Self {
            page,
            kind: target.kind().into_owned(),
            parts,
            library: target
                .needs()
                .filter(|needs| matches!(needs, Needs::Library { .. })),
        }
    }
}

impl Visit {
    /// Completes what the host said for a page that comes on screen.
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

    use bale_core::connection_speed::{Network, Schedule, Transport};
    use serde_json::json;

    use super::*;
    use crate::host::SignInDevice;
    use crate::navigation::target::Title;
    use crate::sign_in_page::Opens;

    fn parts(target: Target) -> Vec<Part> {
        Wanted::of(1, &target).parts
    }

    #[test]
    fn each_page_gets_what_it_needs() {
        assert_eq!(parts(Target::Search), [Part::AccentText]);
        assert_eq!(parts(Target::Home), [Part::AccentText, Part::Artwork]);
        assert_eq!(
            parts(Target::Title(Title::default())),
            [
                Part::AccentText,
                Part::Artwork,
                Part::Playback,
                Part::Tomorrow
            ]
        );
        assert_eq!(
            parts(Target::Calendar),
            [Part::AccentText, Part::Artwork, Part::LocalTime]
        );
        assert_eq!(
            parts(Target::Settings),
            [Part::AccentText, Part::OnThisXbox]
        );
        // Whoever is signed in can change under these.
        assert_eq!(parts(Target::ChangeAccount { is_sample: false }), []);
        assert_eq!(parts(Target::sign_in(Opens::Address, false)), []);
    }

    #[test]
    fn a_librarys_page_says_whose_choices_it_keeps() {
        let source = crate::grid_page::source::Source::Library {
            library_id: "films".into(),
            title: "Films".into(),
            media_type: Some("movie".into()),
        };
        let library = |keeps_choices| {
            let source = source.clone();
            Wanted::of(
                1,
                &Target::Grid {
                    source,
                    keeps_choices,
                },
            )
            .library
        };
        let kept = Needs::Library {
            library_id: "films".into(),
            media_type: Some("movie".into()),
        };
        assert_eq!((library(true), library(false)), (Some(kept), None));
        assert_eq!(Wanted::of(1, &Target::Calendar).library, None);
    }

    #[test]
    fn a_visit_completes_what_the_host_says() {
        let samples = include_str!("../../tests/data/host.json");
        let mut samples: serde_json::Value = serde_json::from_str(samples).unwrap();
        let mut attach: crate::host::Attach =
            serde_json::from_value(samples["attach"].take()).unwrap();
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
        let day = Request::Day {
            time: "2026-11-02T03:00:00Z".into(),
        };
        let asks = [
            Ask::Call(Call::ShellComes),
            Ask::Call(Call::LoadPlay {
                page: 4,
                content_id: "film".into(),
                library: None,
            }),
            Ask::Facts(Needs::Library {
                library_id: "7".into(),
                media_type: None,
            }),
            Ask::Facts(Needs::Calendar),
            Ask::Attach(Wanted::of(4, &Target::Title(Title::default()))),
            Ask::Attach(Wanted::of(
                5,
                &Target::who_is_watching(false, Some("sam".into())),
            )),
            Ask::Attach(Wanted::of(6, &Target::sign_in(Opens::Address, false))),
            Ask::Device,
            Ask::Session,
            Ask::Request {
                page: 4,
                is_on_screen: true,
                is_current: false,
                request: &day,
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
            Ask::ReadAudioOutput,
            Ask::PlayerGoesBack,
            Ask::Network,
            Ask::Connection(&Known::default()),
            Ask::Connection(&known()),
            Ask::ReadPlaybackSettings,
            Ask::LocalDay {
                time: 1_792_267_200,
            },
        ];
        assert_eq!(json!(asks), samples["asks"]);
        let network: Network = serde_json::from_value(samples["network"].clone()).unwrap();
        let expected = Network {
            is_metered: true,
            transport: Transport::Cellular,
        };
        assert_eq!(network, expected);
        let day: LocalDay = serde_json::from_value(samples["local_day"].clone()).unwrap();
        assert_eq!((day.month, day.day), (10, 18));
        let device: SignInDevice = serde_json::from_value(samples["device"].clone()).unwrap();
        let texts = (device.name.as_str(), device.platform.as_str());
        assert_eq!(texts, ("Living Room", "xbox"));
        assert_eq!(device.headers.len(), 10);
        let header = ("X-Silo-Client".to_owned(), "Bale".to_owned());
        assert_eq!(device.headers[5], header);
    }

    #[test]
    fn what_is_read_of_a_page_goes_with_it() {
        let title = "Movies".to_owned();
        assert!(is_for_reading(&Request::Page { title }));
        assert!(!is_for_reading(&Request::ReadAccount));
    }
}
