//! What is on screen, in words: `where`, `focus`, `targets`, and what the history and an answer say of the page and the focus.
//! Scripts look for texts in the lines `Page:` and `Focus:`, whose forms are from the time when each page was XAML's.

use std::fmt::Write;

const PAGE: &str = "RustAppPage";
const SHELL: &str = "ShellPage";
const PLAYER: &str = "PlayerPage";
/// The debug server's own sample of Home, which takes the player's place.
const SAMPLE_HOME: &str = "RustHomePage";
const PAGE_ELEMENT: &str = "RustGridHost#Host";
const BAR_ELEMENT: &str = "ShellFocusHost#RustShellFocus";
const CONTROLS_ELEMENT: &str = "RustGridHost";

const LONGEST_LINE: usize = 320;
const LONGEST_TEXT: usize = 160;

/// What is on screen at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    pub place: Place,
    /// What the page on screen says of itself; empty in the player's place.
    pub page: String,
    /// What the shell says of itself, while its bar is on screen.
    pub shell: Option<String>,
    /// The page under the bar is Home.
    pub is_home: bool,
    /// One page fades into another.
    pub is_fading: bool,
    pub server_version: Option<String>,
    pub player: Option<Player>,
    /// What is open over it all.
    pub open: Vec<Open>,
    pub focus: Focus,
    /// What a screen reader finds, a line for each (`crate::reading::lines`).
    pub names: Vec<String>,
}

/// What has the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// Nothing yet.
    #[default]
    Nothing,
    /// The shell, before it has a page.
    Shell,
    Page,
    Player,
    SampleHome,
}

/// What the player says of itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub playback: String,
    pub hdr_output: String,
    pub is_pane_up: bool,
    pub rows: Vec<(String, String)>,
    pub error: String,
    pub skip_markers: String,
    pub captions: String,
    /// The plan's word for how the film is delivered.
    pub delivery: Option<String>,
    /// What there is to know of a file that plays without a server, a line for each.
    pub diagnostics: String,
}

/// Something over the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    /// `toast`, `menu` or `dialog`.
    pub kind: &'static str,
    pub title: String,
}

/// What has the focus.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// Nothing of Bale's.
    #[default]
    Nothing,
    /// The shell's bar, as the shell says it; empty if it says nothing.
    Bar(String),
    /// Something of the page or of what is open, by its name.
    Drawn(String),
    /// The player with nothing on it to choose, by what it is called: an error's text.
    Player(String),
    /// One of the player's controls, by its name.
    Controls(String),
}

impl Place {
    fn name(self) -> Option<&'static str> {
        match self {
            Self::Nothing => None,
            Self::Shell => Some(SHELL),
            Self::Page => Some(PAGE),
            Self::Player => Some(PLAYER),
            Self::SampleHome => Some(SAMPLE_HOME),
        }
    }
}

impl Screen {
    /// `Page:` without its beginning.
    pub fn page_line(&self) -> String {
        let mut line = self.place.name().unwrap_or("none").to_owned();
        if let Some(shell) = &self.shell {
            _ = write!(line, " tab={}", shell_value(shell, "tab=", Some(" tabs=")));
        }
        if !self.page.is_empty() {
            _ = write!(line, " {}", self.page);
        }
        compact(&line, LONGEST_LINE)
    }

    /// For the condition `page`, which goes by the name alone.
    pub fn page_name(&self) -> &'static str {
        self.place.name().unwrap_or_default()
    }

    /// What has the whole screen, for the history.
    pub fn name(&self) -> &'static str {
        if self.shell.is_some() {
            SHELL
        } else {
            self.page_name()
        }
    }

    /// The shell has asked for Home, which is on screen and has something to show.
    pub fn is_home_ready(&self) -> bool {
        let is_at_home = |shell: &String| shell_value(shell, "root=", None) == "home";
        self.shell.as_ref().is_some_and(is_at_home)
            && self.is_home
            && !self.page.is_empty()
            && !self.page.contains("state=loading")
    }

    /// The answer to `where`.
    pub fn describe(&self) -> String {
        let version = self.server_version.as_deref().unwrap_or("unknown");
        let mut text = format!("Page: {}\nServer: {version}\n", self.page_line());
        if let Some(player) = &self.player {
            player.describe(&mut text);
        }
        text += &self.open_lines();
        _ = writeln!(text, "Focus: {}", self.focus.with_name());
        // Pages say themselves whether they load, are empty or failed.
        text += "Status: none\n";
        text
    }

    fn open_lines(&self) -> String {
        if self.open.is_empty() {
            return "Overlays: none\n".to_owned();
        }
        let mut lines = "Overlays:\n".to_owned();
        for open in &self.open {
            let title = quoted(&compact(&open.title, LONGEST_TEXT));
            _ = writeln!(lines, "  {} title={title}", open.kind);
        }
        lines
    }

    /// The answer to `targets`.
    pub fn targets(&self) -> String {
        self.names.iter().map(|name| format!("{name}\n")).collect()
    }

    /// Whether this can be read somewhere, in any case.
    pub fn has_text(&self, text: &str) -> bool {
        let error = self.player.iter().map(|player| &player.error);
        let open = self.open.iter().map(|open| &open.title);
        [&self.page]
            .into_iter()
            .chain(&self.names)
            .chain(error)
            .chain(open)
            .any(|known| contains(known, text))
    }
}

impl Player {
    fn describe(&self, text: &mut String) {
        _ = write!(
            text,
            "Player: {}\nHDR output: {}\nStats: visible={}",
            self.playback, self.hdr_output, self.is_pane_up
        );
        for (label, value) in &self.rows {
            _ = write!(text, " | {label}={}", escaped(value));
        }
        let error = quoted(&compact(&self.error, LONGEST_TEXT));
        _ = write!(
            text,
            "\nPlayer error: {error}\nSkip markers: {}\nCaptions: {}\n",
            self.skip_markers, self.captions
        );
    }
}

impl Focus {
    /// The answer to `focus`, without the end of its line.
    pub fn describe(&self) -> String {
        let element = |name: &str| format!("{name} (focused) text=\"\"");
        match self {
            Self::Nothing => "nothing focused".to_owned(),
            Self::Bar(line) if line.is_empty() => element(BAR_ELEMENT),
            Self::Bar(line) => line.clone(),
            Self::Drawn(_) => element(PAGE_ELEMENT),
            Self::Player(name) if name.is_empty() => element(PLAYER),
            Self::Player(name) => format!("{} name={}", element(PLAYER), quoted(name)),
            Self::Controls(_) => element(CONTROLS_ELEMENT),
        }
    }

    /// The same with what a screen reader calls it.
    fn with_name(&self) -> String {
        let mut line = compact(&self.describe(), LONGEST_LINE);
        if let Self::Drawn(name) | Self::Controls(name) = self
            && !name.is_empty()
        {
            _ = write!(line, " rust={}", quoted(&compact(name, LONGEST_TEXT)));
        }
        line
    }

    /// Without a text from the screen, for the history.
    pub fn element(&self) -> &'static str {
        match self {
            Self::Nothing => "none",
            Self::Bar(_) => BAR_ELEMENT,
            Self::Drawn(_) => PAGE_ELEMENT,
            // They have no name of their own.
            Self::Player(_) => "PlayerPage#redacted",
            Self::Controls(_) => "RustGridHost#redacted",
        }
    }
}

/// One of the values in the second line of what the shell says of itself.
fn shell_value<'a>(shell: &'a str, name: &str, before: Option<&str>) -> &'a str {
    let line = shell.lines().nth(1).unwrap_or_default();
    let found = line.split_once(name).map(|(_, rest)| rest);
    // A tab's title may have anything in it.
    let value = found.and_then(|rest| match before {
        Some(before) => Some(rest.rsplit_once(before)?.0),
        None => Some(rest),
    });
    value.filter(|value| !value.is_empty()).unwrap_or("none")
}

/// One line without needless spaces, and no longer than this.
pub fn compact(text: &str, longest: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= longest {
        return line;
    }
    let begins: String = line.chars().take(longest.saturating_sub(3)).collect();
    format!("{begins}...")
}

fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", escaped(text))
}

/// In any case.
pub fn contains(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR_AT_HOME: &str = "rust shell tab1 menu=none\ntab=Home tabs=5 root=home";
    const HOME: &str = "landing=home state=content rows=16 cards=270 focus=0/0";

    fn home(focus: Focus) -> Screen {
        Screen {
            place: Place::Page,
            page: HOME.into(),
            shell: Some(BAR_AT_HOME.into()),
            is_home: true,
            server_version: Some("abc".into()),
            focus,
            ..Screen::default()
        }
    }

    fn film(focus: Focus) -> Screen {
        Screen {
            place: Place::Player,
            player: Some(Player {
                playback: "state=playing".into(),
                hdr_output: "SDR".into(),
                rows: vec![("Audio".into(), "\"a\"\nb".into())],
                skip_markers: "none".into(),
                captions: "off".into(),
                ..Player::default()
            }),
            focus,
            ..Screen::default()
        }
    }

    // The forms that version 0.2.9032.449 answered with on the Xbox.

    #[test]
    fn a_page_under_the_bar_says_its_tab_and_what_has_the_focus() {
        assert_eq!(
            home(Focus::Drawn("One".into())).describe(),
            "Page: RustAppPage tab=Home landing=home state=content rows=16 cards=270 focus=0/0\n\
             Server: abc\nOverlays: none\n\
             Focus: RustGridHost#Host (focused) text=\"\" rust=\"One\"\nStatus: none\n"
        );
        assert!(
            home(Focus::Bar("rust shell tab1 menu=none".into()))
                .describe()
                .contains("\nFocus: rust shell tab1 menu=none\n")
        );
    }

    #[test]
    fn a_page_in_the_bars_place_has_no_tab() {
        let page = "Detail: state=loaded content=movie-1 episode=none";
        let title = Screen {
            page: page.into(),
            shell: None,
            is_home: false,
            ..home(Focus::Drawn("Play".into()))
        };
        assert_eq!(title.page_line(), format!("RustAppPage {page}"));
        assert_eq!((title.name(), title.page_name()), (PAGE, PAGE));
        assert_eq!(home(Focus::Nothing).name(), SHELL);
        assert_eq!(home(Focus::Nothing).page_name(), PAGE);
    }

    #[test]
    fn the_player_says_what_it_plays() {
        assert_eq!(
            film(Focus::Player(String::new())).describe(),
            "Page: PlayerPage\nServer: unknown\nPlayer: state=playing\nHDR output: SDR\n\
             Stats: visible=false | Audio=\\\"a\\\"\\nb\nPlayer error: \"\"\nSkip markers: none\nCaptions: off\n\
             Overlays: none\nFocus: PlayerPage (focused) text=\"\"\nStatus: none\n"
        );
    }

    #[test]
    fn each_place_of_the_focus_has_its_form() {
        let of = |focus: Focus| (focus.describe(), focus.with_name(), focus.element());
        let same = |text: &str, element| (text.to_owned(), text.to_owned(), element);
        assert_eq!(of(Focus::Nothing), same("nothing focused", "none"));
        assert_eq!(
            of(Focus::Bar(String::new())),
            same(
                "ShellFocusHost#RustShellFocus (focused) text=\"\"",
                BAR_ELEMENT
            )
        );
        assert_eq!(
            of(Focus::Player("Can't \"play\"".into())),
            same(
                "PlayerPage (focused) text=\"\" name=\"Can't \\\"play\\\"\"",
                "PlayerPage#redacted"
            )
        );
        assert_eq!(
            of(Focus::Controls("Pause".into())),
            (
                "RustGridHost (focused) text=\"\"".into(),
                "RustGridHost (focused) text=\"\" rust=\"Pause\"".into(),
                "RustGridHost#redacted"
            )
        );
        // A page that hasn't said yet what has it.
        assert_eq!(
            of(Focus::Drawn(String::new())),
            same("RustGridHost#Host (focused) text=\"\"", PAGE_ELEMENT)
        );
    }

    #[test]
    fn what_is_open_goes_by_its_title() {
        let mut screen = home(Focus::Drawn("Stay".into()));
        screen.open = vec![
            Open {
                kind: "toast",
                title: "Added".into(),
            },
            Open {
                kind: "dialog",
                title: "Leave\n\"Bale\"?".into(),
            },
        ];
        assert!(screen.describe().contains(
            "\nOverlays:\n  toast title=\"Added\"\n  dialog title=\"Leave \\\"Bale\\\"?\"\nFocus: "
        ));
    }

    #[test]
    fn a_window_with_nothing_in_it_says_so() {
        assert_eq!(
            Screen::default().describe(),
            "Page: none\nServer: unknown\nOverlays: none\nFocus: nothing focused\nStatus: none\n"
        );
        let empty = Screen {
            place: Place::Shell,
            shell: Some("\ntab=none tabs=0 root=none".into()),
            ..Screen::default()
        };
        assert_eq!(empty.page_line(), "ShellPage tab=none");
        let sample = Screen {
            place: Place::SampleHome,
            ..Screen::default()
        };
        assert_eq!(sample.page_line(), SAMPLE_HOME);
    }

    #[test]
    fn a_tab_may_be_called_anything() {
        let shell = "\ntab=A tabs= b tabs=5 root=grid";
        assert_eq!(shell_value(shell, "tab=", Some(" tabs=")), "A tabs= b");
        assert_eq!(shell_value(shell, "root=", None), "grid");
        assert_eq!(shell_value("one line", "tab=", Some(" tabs=")), "none");
    }

    #[test]
    fn home_is_ready_once_it_is_there_and_read() {
        let ready = home(Focus::Nothing);
        assert!(ready.is_home_ready());
        let loading = Screen {
            page: "landing=home state=loading".into(),
            ..ready.clone()
        };
        let elsewhere = Screen {
            is_home: false,
            ..ready.clone()
        };
        let other_tab = Screen {
            shell: Some("\ntab=Movies tabs=5 root=recommended".into()),
            ..ready.clone()
        };
        let nothing_yet = Screen {
            page: String::new(),
            ..ready.clone()
        };
        let without_bar = Screen {
            shell: None,
            ..ready
        };
        for screen in [loading, elsewhere, other_tab, nothing_yet, without_bar] {
            assert!(!screen.is_home_ready(), "{screen:?}");
        }
    }

    #[test]
    fn a_text_is_found_wherever_it_can_be_read() {
        let mut screen = film(Focus::Nothing);
        screen.page = "state=Content".into();
        screen.names = vec!["* Item \"Two, watched\"".into()];
        screen.player = Some(Player {
            error: "Playback failed".into(),
            ..Player::default()
        });
        screen.open = vec![Open {
            kind: "toast",
            title: "Quality lowered".into(),
        }];
        for text in ["state=content", "two, WATCHED", "playback f", "lowered"] {
            assert!(screen.has_text(text), "{text}");
        }
        assert!(!screen.has_text("nothing of the kind"));
        assert_eq!(screen.targets(), "* Item \"Two, watched\"\n");
    }

    #[test]
    fn a_text_becomes_one_line_with_a_limit() {
        for (text, longest, compacted) in [
            ("  Clear\r\n filters\t now  ", 100, "Clear filters now"),
            ("abcdefghijk", 8, "abcde..."),
            ("abcde", 5, "abcde"),
        ] {
            assert_eq!(compact(text, longest), compacted);
        }
        let screen = Screen {
            place: Place::Page,
            page: "x".repeat(500),
            ..Screen::default()
        };
        assert_eq!(screen.page_line().len(), LONGEST_LINE);
    }
}
