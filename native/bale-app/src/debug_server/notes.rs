//! What the window's history (`navlog`) says of pages, keys and the focus.

use std::collections::HashSet;

use ui::access::Tree;

use crate::program::narrator::Hears;
use crate::window::host::Holder;

use super::ids::identity;
use super::keys::name;

const SPACE: i32 = 32;
const ENTER: i32 = 13;

/// What was noted before, as far as the next note goes by it.
#[derive(Debug, Default)]
pub struct Notes {
    seen: HashSet<u64>,
    is_in_bar: bool,
    comes: Option<Comes>,
}

/// What comes on screen, and since when.
#[derive(Debug)]
struct Comes {
    name: String,
    since_ms: u64,
    is_shell: bool,
}

/// A page that comes on screen.
#[derive(Debug, PartialEq, Eq)]
pub struct PageNote {
    /// For the history.
    pub entry: String,
    /// What the pictures are counted for that load from now on.
    pub load: String,
}

/// A key that came to what Rust draws.
#[derive(Clone, Copy, Debug)]
pub struct KeyNote<'a> {
    /// Who had it.
    pub whose: Option<Holder>,
    pub key: i32,
    /// The one that the device sent.
    pub original: i32,
    pub is_down: bool,
    pub was_dropped: bool,
    /// The reply's number; 0: nobody had a use for it.
    pub reply: i32,
    /// Where the focus is in the bar now, as the shell says it.
    pub bar: &'a str,
}

impl Notes {
    /// `description`: what the page says of itself, for a title's.
    pub fn page(&mut self, page: u64, kind: &str, description: &str, now_ms: u64) -> PageNote {
        let mode = if self.seen.insert(page) {
            "New"
        } else {
            "Back"
        };
        let is_shell = kind == "shell";
        // The shell comes with the page under its bar, which is the one to name.
        let since_ms = match &self.comes {
            Some(shell) if shell.is_shell && !is_shell => shell.since_ms,
            _ => now_ms,
        };
        self.comes = Some(Comes {
            name: format!("{kind} {mode}"),
            since_ms,
            is_shell,
        });
        let name = if is_shell { "ShellPage" } else { "RustAppPage" };
        let what = match kind {
            "shell" => String::new(),
            "title" => format!(" {}", title(description)),
            kind => format!(" {kind}"),
        };
        let load = match kind {
            "home" => "Home",
            "foryou" => "ForYou",
            "recommended" => "LibraryLanding",
            _ => name,
        };
        PageNote {
            entry: format!("{name} mode={mode}{what}"),
            load: format!("{load}/{mode}"),
        }
    }

    /// The fade is over: what came, and how long the viewer waited for it with the fade.
    pub fn settled(&mut self, now_ms: u64) -> Option<String> {
        let comes = self.comes.take()?;
        let waited = now_ms.saturating_sub(comes.since_ms);
        Some(format!(
            "the window: {} settled after {waited} ms",
            comes.name
        ))
    }

    /// The bar has the focus from now on, or `element` has it.
    pub fn focus(&mut self, is_in_bar: bool, element: &str) -> Option<String> {
        let was_in_bar = std::mem::replace(&mut self.is_in_bar, is_in_bar);
        (was_in_bar && !is_in_bar).then(|| format!("shell left to {element}"))
    }
}

/// The player, with what it opens.
pub fn player(content: &str, file: Option<&str>) -> PageNote {
    let (content, file) = (Some(content), Some(file.unwrap_or("auto")));
    let film = format!("content={} file={}", identity(content), identity(file));
    PageNote {
        entry: format!("PlayerPage mode=New {film}"),
        load: "PlayerPage/New".to_owned(),
    }
}

/// None: it isn't worth an entry.
pub fn key(note: KeyNote<'_>) -> Option<String> {
    let original = name(note.original);
    let way = if note.is_down { "down" } else { "up" };
    let reply = note.reply;
    Some(match note.whose? {
        Holder::Page if note.was_dropped => {
            format!("rust page {original} up dropped (press went elsewhere)")
        }
        Holder::Page => format!("rust page {original} {way} reply={reply}"),
        Holder::Bar if note.is_down && reply != 0 => {
            // A controller's A comes as Space.
            let key = if note.key == SPACE { ENTER } else { note.key };
            let focus = note.bar.replace("rust shell ", "");
            let focus = if focus.is_empty() { "nothing" } else { &focus };
            format!("shell {} -> {focus} reply={reply}", name(key))
        }
        Holder::Bar => return None,
        Holder::Layer => {
            let reply = if reply == 0 { "NotHandled" } else { "Handled" };
            format!("over the page {original} {way} reply={reply}")
        }
    })
}

/// A key that came to the player's controls.
pub fn controls_key(original: i32, is_down: bool, is_taken: bool) -> String {
    let way = if is_down { "down" } else { "up" };
    let taken = if is_taken { "True" } else { "False" };
    format!("player controls {} {way} taken={taken}", name(original))
}

fn title(description: &str) -> String {
    let known = |name: &str| known(description, name);
    let id = |name: &str| identity(Some(known(name).unwrap_or("none")));
    let library = known("library").map(|library| format!(" library={}", identity(Some(library))));
    format!(
        "content={} episode={}{}",
        id("content"),
        id("episode"),
        library.unwrap_or_default()
    )
}

/// What a screen reader is told, by role and number: what it is called stays out of the history.
pub fn narrator(tree: &Tree, heard: &[Hears]) -> Vec<String> {
    let line = |heard: &Hears| {
        let (what, id) = match heard {
            Hears::Focus(id) => ("focus", id),
            Hears::Text { id, .. } => ("text", id),
            Hears::Live(id) => ("live", id),
        };
        let role = tree.node(*id).map(|node| node.role);
        format!(
            "{what} {}#{id:x}",
            role.map_or("Nothing".to_owned(), |role| format!("{role:?}"))
        )
    };
    heard.iter().map(line).collect()
}

/// One of the values in what a title's page says of itself. None: it doesn't know it.
pub fn known<'a>(description: &'a str, name: &str) -> Option<&'a str> {
    let mut values = description
        .split(' ')
        .filter_map(|part| part.split_once('='));
    let (_, value) = values.rfind(|(known, _)| *known == name)?;
    Some(value).filter(|value| !matches!(*value, "none" | "auto"))
}

#[cfg(test)]
mod tests {
    use ui::access::{Frame, ROOT, Role};

    use super::*;

    const TITLE: &str = "Detail: state=loaded content=series-1 episode=episode-1 library=none play=episode-1 file=auto";

    #[test]
    fn a_page_is_new_once() {
        let mut notes = Notes::default();
        let mut entry = |page, kind: &str| {
            let note = notes.page(page, kind, "", 0);
            (note.entry, note.load)
        };
        let of = |entry: &str, load: &str| (entry.to_owned(), load.to_owned());
        assert_eq!(entry(1, "shell"), of("ShellPage mode=New", "ShellPage/New"));
        assert_eq!(
            entry(2, "home"),
            of("RustAppPage mode=New home", "Home/New")
        );
        assert_eq!(
            entry(2, "home"),
            of("RustAppPage mode=Back home", "Home/Back")
        );
        assert_eq!(entry(3, "foryou").1, "ForYou/New");
        assert_eq!(entry(4, "recommended").1, "LibraryLanding/New");
        assert_eq!(entry(5, "search").1, "RustAppPage/New");
    }

    #[test]
    fn what_a_screen_reader_is_told_has_no_names() {
        let mut tree = Tree::default();
        tree.add(0, ROOT, Role::List, "Home", Frame::default());
        tree.add(ROOT, 0x0100_0003, Role::Button, "A film", Frame::default());
        let heard = [ROOT, 0x0100_0003, 9].map(Hears::Focus);
        let lines = ["focus List#1", "focus Button#1000003", "focus Nothing#9"];
        assert_eq!(narrator(&tree, &heard), lines);
    }

    #[test]
    fn a_title_goes_by_its_ids() {
        let mut notes = Notes::default();
        let entry = notes.page(1, "title", TITLE, 0).entry;
        assert_eq!(
            entry,
            "RustAppPage mode=New content=series-1 episode=episode-1"
        );
        let with_library = TITLE.replace("library=none", "library=7");
        let entry = notes.page(2, "title", &with_library, 0).entry;
        assert!(entry.ends_with(" episode=episode-1 library=7"));
        let entry = notes
            .page(3, "title", "Detail: content=http://x/y", 0)
            .entry;
        assert!(entry.ends_with(" content=redacted episode=none"));
        assert_eq!(known(TITLE, "file"), None);
        assert_eq!(known(TITLE, "state"), Some("loaded"));
    }

    #[test]
    fn the_wait_for_a_page_begins_with_the_shell_that_comes_with_it() {
        let mut notes = Notes::default();
        notes.page(1, "shell", "", 100);
        notes.page(2, "home", "", 250);
        let settled = notes.settled(700);
        assert_eq!(
            settled.as_deref(),
            Some("the window: home New settled after 600 ms")
        );
        assert_eq!(notes.settled(800), None);
        notes.page(3, "title", TITLE, 1000);
        notes.page(4, "home", "", 1100);
        let settled = notes.settled(1400);
        assert_eq!(
            settled.as_deref(),
            Some("the window: home New settled after 300 ms")
        );
    }

    #[test]
    fn the_focus_is_noted_as_it_leaves_the_bar() {
        let mut notes = Notes::default();
        assert_eq!(notes.focus(false, "RustGridHost"), None);
        assert_eq!(notes.focus(true, "RustGridHost"), None);
        let left = notes.focus(false, "RustGridHost");
        assert_eq!(left.as_deref(), Some("shell left to RustGridHost"));
        assert_eq!(notes.focus(false, "nothing"), None);
    }

    #[test]
    fn the_player_goes_by_its_film() {
        let note = player("movie-1", None);
        assert_eq!(note.entry, "PlayerPage mode=New content=movie-1 file=auto");
        assert_eq!(note.load, "PlayerPage/New");
        let entry = player("a/b", Some("file-1")).entry;
        assert_eq!(entry, "PlayerPage mode=New content=redacted file=file-1");
    }

    #[test]
    fn a_key_says_who_had_it_and_what_came_of_it() {
        let down = KeyNote {
            whose: Some(Holder::Page),
            key: 37,
            original: 205,
            is_down: true,
            was_dropped: false,
            reply: 1,
            bar: "rust shell tab2 menu=none",
        };
        let said = |note: KeyNote<'_>| key(note).unwrap_or_default();
        assert_eq!(said(down), "rust page GamepadDPadLeft down reply=1");
        let up = KeyNote {
            is_down: false,
            reply: 0,
            ..down
        };
        assert_eq!(said(up), "rust page GamepadDPadLeft up reply=0");
        let dropped = KeyNote {
            was_dropped: true,
            ..up
        };
        assert_eq!(
            said(dropped),
            "rust page GamepadDPadLeft up dropped (press went elsewhere)"
        );

        let bar = KeyNote {
            whose: Some(Holder::Bar),
            ..down
        };
        assert_eq!(said(bar), "shell Left -> tab2 menu=none reply=1");
        let pressed = KeyNote {
            key: 32,
            bar: "",
            ..bar
        };
        assert_eq!(said(pressed), "shell Enter -> nothing reply=1");
        assert_eq!(said(KeyNote { reply: 0, ..bar }), "");
        assert_eq!(
            said(KeyNote {
                is_down: false,
                ..bar
            }),
            ""
        );

        let layer = KeyNote {
            whose: Some(Holder::Layer),
            ..down
        };
        assert_eq!(
            said(layer),
            "over the page GamepadDPadLeft down reply=Handled"
        );
        let unused = KeyNote { reply: 0, ..layer };
        assert_eq!(
            said(unused),
            "over the page GamepadDPadLeft down reply=NotHandled"
        );
        assert_eq!(
            said(KeyNote {
                whose: None,
                ..down
            }),
            ""
        );
        assert_eq!(
            controls_key(27, false, true),
            "player controls Escape up taken=True"
        );
    }
}
