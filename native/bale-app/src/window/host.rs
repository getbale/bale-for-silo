//! What the window asks the program for. An [`Ask::Call`] is answered before the program returns; the others have no answer.

use crate::coming_back::Why;
use crate::host::Request;
use crate::navigation::Visit;
use crate::navigation::host::Call;

#[derive(Debug, PartialEq)]
pub enum Ask<'a> {
    /// Do something for the way between the pages: [`Answer`](crate::navigation::host::Answer).
    Call(Call),
    /// A page comes on screen. `kind`: which, as [`Target::kind`](crate::navigation::target::Target::kind) says it.
    Attach { page: u64, kind: &'a str },
    /// Something that a page wants of the program.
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
    /// The player that was made ready opens over the pages. The program says when it is there to be seen.
    PlayerComes,
    /// The player on screen ends now, whatever it does: something else takes its place.
    PlayerLeaves,
    /// It has faded out.
    PlayerIsGone,
    /// Nothing of this page can be drawn, not even that it can't: the program has to say so, with a Retry, until the page is
    /// closed. None: it isn't about one page.
    CannotDraw { page: Option<u64> },
    /// The program frees what the last film left in its own memory, and says when it has, after `wait_ms` at the latest.
    Collect { leave: u64, wait_ms: u64 },
    /// The graphics devices that nobody uses go.
    ReleaseIdle { why: Why },
    /// The system needn't wait for this leave any longer.
    Left { leave: u64 },
    /// The viewer leaves Bale: the app ends.
    Exit,
}

/// Who has what a screen reader reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            | Request::FocusedCard { .. }
            | Request::FocusedField { .. }
            | Request::BarItems { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn what_is_read_of_a_page_goes_with_it() {
        let title = "Movies".to_owned();
        assert!(is_for_reading(&Request::Page { title }));
        assert!(!is_for_reading(&Request::ReadAccount));
    }
}
