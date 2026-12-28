//! What the way between the pages needs of the app's session: who is signed in, and what changes that. And the little it needs
//! of the host.

use serde::{Deserialize, Serialize};

use super::target::Target;
use crate::host::{NewServer, Play, Viewer as Profile};
use crate::text_fields::Text;

/// Whoever uses Bale: a login on a server, and the profile that is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Viewer {
    /// Tells logins apart as long as Bale runs.
    pub session: u64,
    pub profile: Option<String>,
}

/// The runtime, or a test that plays it. Nothing here tells the journal anything before it returns.
pub trait Host {
    /// None: no server is open.
    fn viewer(&self) -> Option<Viewer>;

    /// Makes a page, and gives its number. `from`: the page that opens it, whose viewer it is for. None: it can't be made.
    fn make(&mut self, target: &Target, from: Option<u64>) -> Option<u64>;

    /// Does something with the session.
    fn call(&mut self, call: Call) -> Answer;

    /// Offers Back to something on screen.
    fn takes_back(&mut self, whose: Taker) -> Taken;
}

/// Who may have a use for Back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taker {
    /// What is open over every page.
    Layer,
    Page(u64),
    Player,
    /// The shell, before the page under its bar: an open menu closes.
    Menu(u64),
    /// The shell once more, when that page had no use for it.
    Bar(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    Yes,
    No,
    /// The page couldn't be drawn, so nothing of it hears a key.
    IsNotDrawn,
}

/// What is asked in the middle of a step. The first ones are the session's ([`crate::session_calls`]; `is_sample`: of the debug
/// server's made-up servers and accounts). From [`Call::ShellComes`] on they are the host's, and only those have a form as JSON.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "call", rename_all = "snake_case")]
pub enum Call {
    /// Which page the saved servers and accounts lead to: [`Answer::opens`], or none when they can't be read. For
    /// [`Lead::Account`] its login is the open one from now on.
    #[serde(skip_serializing)]
    OpenPage,
    /// Go on as the open account of this server, with its saved login. Not done: it has none that still counts, or the
    /// viewer has not agreed to use the server without encryption.
    #[serde(skip_serializing)]
    OpenSaved { address: String },
    /// The profile that opens without a question: [`Answer::profile`].
    #[serde(skip_serializing)]
    AutomaticProfile,
    /// Act as this profile, or as none.
    #[serde(skip_serializing)]
    UseProfile { id: Option<String> },
    /// The viewer chose this profile. `proof`: of its PIN.
    #[serde(skip_serializing)]
    OpenProfile {
        profile: Profile,
        proof: Option<Text>,
    },
    /// Close the profile, and keep it for [`Call::ReopenProfile`]: [`Answer::profile`] says which it was.
    #[serde(skip_serializing)]
    CloseProfile,
    /// Ask the server whether that profile may be opened again: [`Event::ClosedProfileChecked`](super::Event). It may be
    /// deleted, or its PIN another one.
    #[serde(skip_serializing)]
    CheckClosedProfile,
    /// Nothing leads back to the closed profile.
    #[serde(skip_serializing)]
    ForgetClosedProfile,
    #[serde(skip_serializing)]
    ReopenProfile,
    /// The open profile was deleted: nobody acts any more.
    #[serde(skip_serializing)]
    LeaveProfile,
    /// Who's watching comes: ask the server already for what the first Home needs and doesn't depend on a profile.
    #[serde(skip_serializing)]
    PrepareHome,
    /// A shell comes for the open profile: ask for its Home already, before the shell asks for anything.
    #[serde(skip_serializing)]
    ReadHome,
    /// Is this the account that is open?
    #[serde(skip_serializing)]
    IsOpenAccount { account: String, is_sample: bool },
    /// Open another account, or none, for a new one. None as `server`: the one that `account` is on.
    #[serde(skip_serializing)]
    SwitchAccount {
        server: Option<String>,
        account: Option<String>,
        is_sample: bool,
    },
    /// Sign out of this account: [`Event::AccountSignedOut`](super::Event).
    #[serde(skip_serializing)]
    SignOutAccount {
        account: String,
        removes_server: bool,
        is_sample: bool,
    },
    /// Forget this server, and sign out of its accounts: [`Answer::was_open`].
    #[serde(skip_serializing)]
    RemoveServer { server: String, is_sample: bool },
    /// Tell the page which accounts there are now ([`Told::Saved`](crate::host::Told)), and what came of its request
    /// ([`Told::AccountsChanged`](crate::host::Told)).
    #[serde(skip_serializing)]
    AccountsChanged {
        page: u64,
        is_done: bool,
        is_sample: bool,
    },
    /// Remember that the viewer agreed to use this server without encryption.
    #[serde(skip_serializing)]
    ApproveHttp { address: String, is_sample: bool },
    /// Save this server, and work with it from now on.
    #[serde(skip_serializing)]
    SaveServer {
        address: String,
        server: NewServer,
        is_sample: bool,
    },
    /// Tell the page that nobody is signed in to this server, which is open ([`Told::ServerReady`](crate::host::Told)).
    #[serde(skip_serializing)]
    ServerReady {
        page: u64,
        address: String,
        can_go_back: bool,
        is_sample: bool,
    },
    /// Keep the login that waits under this ticket.
    #[serde(skip_serializing)]
    KeepLogin { ticket: u64 },
    /// Sign out of the open account: [`Event::SignedOut`](super::Event).
    #[serde(skip_serializing)]
    SignOut { removes_server: bool },
    /// The shell comes on screen.
    ShellComes,
    /// Get the player ready to open with a title that the page has.
    #[serde(skip_serializing)]
    MakePlayer { page: u64, play: Play },
    /// Read what a card's Play plays: [`Event::PlayReady`](super::Event).
    #[serde(skip_serializing)]
    LoadPlay {
        page: u64,
        content_id: String,
        library: Option<String>,
    },
    /// Ask whether to leave Bale, and leave: [`Event::LeaveDeclined`](super::Event) when not. Not done: nothing can ask.
    #[serde(skip_serializing)]
    AskToLeave,
    /// Ask whether to sign out: [`Event::SignOutAnswered`](super::Event).
    #[serde(skip_serializing)]
    AskToSignOut,
    /// The page that asked is gone: its question closes without an answer.
    #[serde(skip_serializing)]
    CloseQuestion,
}

/// What came of a [`Call`]. The host only says whether it is done.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Answer {
    pub is_done: bool,
    /// It went wrong, which is something else than that there was nothing to do.
    #[serde(skip)]
    pub has_failed: bool,
    #[serde(skip)]
    pub opens: Option<Lead>,
    #[serde(skip)]
    pub profile: Option<String>,
    /// The account or the server that is gone was the open one.
    #[serde(skip)]
    pub was_open: bool,
}

/// Where the saved servers and accounts lead to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lead {
    /// The viewer chooses an account.
    ChangeAccount,
    /// There is no server: its address is asked for.
    Address,
    /// Nobody is signed in on the server.
    Login,
    Account,
}
