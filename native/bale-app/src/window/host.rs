//! What the window asks the host for, as JSON. An [`Ask::Call`] or [`Ask::PlayerBack`] is answered before the host returns; the
//! others have no answer.

use serde::Serialize;

use crate::coming_back::Why;
use crate::host::Request;
use crate::navigation::Visit;
use crate::navigation::host::Call;

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask<'a> {
    /// Do something for the way between the pages: [`Answer`](crate::navigation::host::Answer).
    Call(Call),
    /// The open login or its profile is another one, or there is none any more. The host has it from the session, for the debug
    /// server.
    Session,
    /// A page comes on screen. `kind`: which, as [`Target::kind`](crate::navigation::target::Target::kind) says it.
    Attach { page: u64, kind: &'a str },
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
    /// The host frees what the last film left in its own memory, and says when it has, after `wait_ms` at the latest.
    Collect { leave: u64, wait_ms: u64 },
    /// The graphics devices that nobody uses go.
    ReleaseIdle { why: Why },
    /// The system needn't wait for this leave any longer.
    Left { leave: u64 },
    /// The viewer leaves Bale: the app ends.
    Exit,
}

/// Who has what a screen reader reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Holder {
    #[default]
    Page,
    Bar,
    /// What is open over the pages.
    Layer,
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
    use serde_json::json;

    use super::*;
    use crate::navigation::target::{Target, Title};

    #[test]
    fn a_page_hears_how_the_viewer_came_to_it() {
        let mut attach = crate::test_visit::attach();
        attach.playback = Some(crate::host::Playback::of(None));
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

    /// The .NET tests hold the host to the same samples (AppWindowTests).
    #[test]
    fn what_the_window_asks_is_as_the_host_reads_it() {
        let samples = include_str!("../../tests/data/window.json");
        let samples: serde_json::Value = serde_json::from_str(samples).unwrap();
        let page = Request::Page {
            title: "Movies".into(),
        };
        let asks = [
            Ask::Call(Call::ShellComes),
            Ask::Attach {
                page: 4,
                kind: &Target::Title(Title::default()).kind(),
            },
            Ask::Session,
            Ask::Request {
                page: 4,
                is_on_screen: true,
                is_current: false,
                request: &page,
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
            Ask::Collect {
                leave: 1,
                wait_ms: 3000,
            },
            Ask::ReleaseIdle { why: Why::Suspend },
            Ask::Left { leave: 1 },
            Ask::Exit,
        ];
        assert_eq!(json!(asks), samples["asks"]);
    }

    #[test]
    fn what_is_read_of_a_page_goes_with_it() {
        let title = "Movies".to_owned();
        assert!(is_for_reading(&Request::Page { title }));
        assert!(!is_for_reading(&Request::ReadAccount));
    }
}
