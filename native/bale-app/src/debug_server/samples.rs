//! What the window shows without the server: `toast` has each notice as it looks where it belongs, `show` opens pages with made-up
//! content, and `fault/change-account` has the page hear that the account couldn't be opened.

use super::answer::Answer;
use super::request::Query;
use super::screen::Place;
use super::stage::{Notice, Stage, Staged, shows};
use crate::host::ToastKind;
use crate::navigation::{Event, Preview};
use crate::overlays::host::Ask;
use crate::search_page;
use crate::sign_in_page::Sample;

/// Each notice where it shows on its own.
pub fn toast(query: &Query, around: &impl Staged) -> Answer {
    let kind = query.get("kind").unwrap_or_default().to_owned();
    around.on_stage(move |stage| {
        Answer::ok(if show_notice(&kind, stage) {
            "toast triggered\n"
        } else {
            "open the page that shows this toast\n"
        })
    })
}

/// False: it doesn't belong on this screen, or there is none of this name.
fn show_notice(kind: &str, stage: &mut dyn Stage) -> bool {
    match (kind, stage.place()) {
        (_, Place::Nothing) => return false,
        ("requests", Place::Page) if shows(stage, "requests") => {
            say(stage, "Request removed", None, ToastKind::Done);
        }
        ("version", Place::Player) => stage.shows_notice(Notice::Version),
        ("buffering", Place::Player) => stage.shows_notice(Notice::Quality),
        // A card's Play whose playback details didn't load.
        ("card", _) => say(
            stage,
            "Couldn't load playback details. Try again.",
            None,
            ToastKind::Info,
        ),
        // The line in a card's menu, not a toast.
        ("card-status", Place::Page) => {
            let text = "Couldn't update that. Try again.".to_owned();
            stage.asks_layer(Ask::CardStatus { text });
        }
        ("exit", _) => say(
            stage,
            "Playback stopped because it was paused for too long.",
            None,
            ToastKind::Info,
        ),
        ("sample", _) => say(
            stage,
            "Request sent",
            Some("You'll be told when it's ready to watch"),
            ToastKind::Done,
        ),
        _ => return false,
    }
    true
}

fn say(stage: &mut dyn Stage, title: &str, detail: Option<&str>, kind: ToastKind) {
    stage.asks_layer(Ask::Toast {
        title: title.to_owned(),
        detail: detail.map(str::to_owned),
        kind,
    });
}

/// What `show` opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shows {
    /// The signed-in app again.
    App,
    Requests,
    Search(search_page::Sample),
    Household(Preview),
    Connection(Preview),
}

fn shown(name: &str) -> Option<Shows> {
    let signs_in = |sample| Shows::Connection(Preview::SignIn { sample });
    Some(match name {
        "home" => Shows::App,
        "requests-sample" => Shows::Requests,
        "search-request/some" => Shows::Search(search_page::Sample::Some),
        "search-request/none" => Shows::Search(search_page::Sample::None),
        "search-request/people" => Shows::Search(search_page::Sample::People),
        "search-request/filter" => Shows::Search(search_page::Sample::Filter),
        "profiles/manage" => Shows::Household(Preview::Profiles { opens_pad: false }),
        "profile/pin" => Shows::Household(Preview::Profiles { opens_pad: true }),
        "profile/create" => Shows::Household(Preview::NewProfile),
        "profile/edit" => Shows::Household(Preview::EditProfile),
        "profile/picture" => Shows::Household(Preview::ProfilePicture),
        "servers" => Shows::Connection(Preview::Accounts),
        "accounts" => Shows::Connection(Preview::ChangeAccount),
        "server" => signs_in(Sample::Address),
        "server/http-warning" => signs_in(Sample::Consent),
        "server/discovery" => signs_in(Sample::Nearby),
        "login" => signs_in(Sample::Code),
        "login/expired" => signs_in(Sample::Expired),
        "login/password" => signs_in(Sample::Password),
        _ => return None,
    })
}

/// None: there is no such page.
pub fn show(name: &str, around: &impl Staged) -> Option<Answer> {
    let shows = shown(name)?;
    Some(around.on_stage(move |stage| open(shows, stage)))
}

/// Nothing on these pages reaches the server or is kept, whatever is pressed on them.
fn open(what: Shows, stage: &mut dyn Stage) -> Answer {
    if !stage.is_signed_in() {
        return Answer::conflict("previews require an existing signed-in session\n");
    }
    match what {
        Shows::App => {
            stage.happens(Event::DebugClosePreviews);
            Answer::ok("returned to the signed-in app; session unchanged\n")
        }
        Shows::Requests => {
            stage.happens(Event::DebugClosePreviews);
            if !stage.has_shell() {
                return Answer::conflict("the shell is not open\n");
            }
            if shows(stage, "requests") {
                return Answer::conflict("leave the Requests page first\n");
            }
            let preview = Preview::Requests;
            stage.happens(Event::DebugPreview { preview });
            Answer::ok(
                "Requests sample opened: built-in rows, no feed read; Select on a card and Cancel/Remove only show a toast; Back leaves\n",
            )
        }
        Shows::Search(sample) => {
            stage.happens(Event::DebugClosePreviews);
            if !stage.has_shell() {
                return Answer::conflict("the shell is not open\n");
            }
            let preview = Preview::Search(sample);
            stage.happens(Event::DebugPreview { preview });
            Answer::ok(
                "Search sample opened: made-up results, no search; Select on a card only shows a toast; the filter Movies has more rows; Back leaves\n",
            )
        }
        Shows::Household(preview) => {
            stage.happens(Event::DebugPreview { preview });
            Answer::ok(
                "profile preview opened; Save/Delete only change this disposable household; primary PIN 1234; Back or show home returns; signed-in profile unchanged\n",
            )
        }
        Shows::Connection(preview) => {
            stage.happens(Event::DebugPreview { preview });
            Answer::ok(
                "connection preview opened; no network requests or saved-state writes; Back or show home returns\n",
            )
        }
    }
}

pub fn fail_account_change(around: &impl Staged) -> Answer {
    around.on_stage(|stage| {
        if stage.page_kind().as_deref() != Some("change-account") {
            return Answer::ok("open Change account first\n");
        }
        stage.happens(Event::DebugFailAccountChange);
        Answer::ok("account error triggered\n")
    })
}
