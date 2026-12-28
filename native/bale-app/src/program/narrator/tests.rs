use super::*;
use crate::host::{BarItem, BarItemKind};
use crate::player_host::Ask as PlayerAsk;
use crate::window::host::Holder;

const FIELD: &str = "Search";

struct Visit {
    reading: Reading,
    narrator: Narrator,
}

impl Visit {
    /// Page 4 is on screen, with two cards.
    fn on_a_page() -> Self {
        let mut visit = Self {
            reading: Reading::default(),
            narrator: Narrator::default(),
        };
        visit.asks(&Ask::Attach {
            page: 4,
            kind: "home",
        });
        visit.says(&Request::Page {
            title: "Home".into(),
        });
        let names = ["One", "Two"].map(String::from).to_vec();
        visit.says(&Request::Names {
            names,
            append: false,
        });
        visit
    }

    fn hear(&mut self, said: Said<'_>) -> Vec<Hears> {
        assert!(Narrator::follows(said));
        self.narrator.hear(&self.reading, said)
    }

    fn asks(&mut self, ask: &Ask) -> Vec<Hears> {
        self.reading.window_asks(ask);
        self.hear(Said::Window(ask))
    }

    fn says(&mut self, request: &Request) -> Vec<Hears> {
        self.asks(&Ask::Request {
            page: 4,
            is_on_screen: true,
            is_current: true,
            request,
        })
    }

    fn reads(&mut self, whose: Holder) -> Vec<Hears> {
        self.asks(&Ask::Reads { whose })
    }

    fn focuses(&mut self, index: usize, name: &str) -> Vec<Hears> {
        self.says(&Request::Focused {
            index: Some(index),
            name: name.into(),
        })
    }

    fn types(&mut self, name: &str, text: &str, is_password: bool) -> Vec<Hears> {
        self.says(&Request::FocusedField {
            name: name.into(),
            text: text.into(),
            is_password,
            takes_text: true,
        })
    }

    fn tells(&mut self, tell: &Tell) -> Vec<Hears> {
        self.reading.layer_tells(tell);
        self.hear(Said::Layer(tell))
    }

    fn player(&mut self, ask: &PlayerAsk) -> Vec<Hears> {
        self.reading.player_asks(ask);
        self.hear(Said::Player(ask))
    }

    fn tree(&self) -> Tree {
        self.narrator.tree(&self.reading)
    }

    /// The name of what it hears is focused, if that is all it hears.
    fn focused(&self, hears: &[Hears]) -> Option<String> {
        let [Hears::Focus(id)] = hears else {
            return None;
        };
        Some(self.tree().node(*id)?.name.clone())
    }
}

#[test]
fn each_move_is_heard_also_to_the_same_card() {
    let mut visit = Visit::on_a_page();
    for name in ["Two", "Two, watched"] {
        let heard = visit.focuses(1, name);
        assert_eq!(visit.focused(&heard).as_deref(), Some(name));
    }
    // More cards come, and nothing moves.
    let names = vec!["Three".to_owned()];
    assert!(
        visit
            .says(&Request::Names {
                names,
                append: true
            })
            .is_empty()
    );
}

#[test]
fn a_field_is_heard_once_and_then_its_text() {
    let mut visit = Visit::on_a_page();
    let heard = visit.types(FIELD, "a", false);
    assert_eq!(visit.focused(&heard).as_deref(), Some(FIELD));
    let heard = visit.types(FIELD, "ab", false);
    let [Hears::Text { before, after, .. }] = &heard[..] else {
        panic!("{heard:?}");
    };
    assert_eq!((before.as_str(), after.as_str()), ("a", "ab"));
    assert!(visit.types(FIELD, "ab", false).is_empty());
    // Another field, and the same one again after a card.
    let heard = visit.types("Name", "ab", false);
    assert_eq!(visit.focused(&heard).as_deref(), Some("Name"));
    visit.focuses(0, "One");
    let heard = visit.types("Name", "ab", false);
    assert_eq!(visit.focused(&heard).as_deref(), Some("Name"));
}

#[test]
fn a_password_is_never_heard() {
    let mut visit = Visit::on_a_page();
    visit.types("Password", "s", true);
    assert!(visit.types("Password", "se", true).is_empty());
    let tree = visit.tree();
    let field = tree.node(tree.focus).unwrap();
    assert_eq!((field.value.as_str(), field.class), ("", "PasswordBox"));
    assert!(field.password && !field.read_only);
}

#[test]
fn a_field_that_takes_no_text_says_so() {
    let mut visit = Visit::on_a_page();
    visit.says(&Request::FocusedField {
        name: FIELD.into(),
        text: String::new(),
        is_password: false,
        takes_text: false,
    });
    let tree = visit.tree();
    assert!(tree.node(tree.focus).unwrap().read_only);
}

#[test]
fn the_bar_is_a_group_of_tabs() {
    let mut visit = Visit::on_a_page();
    let tab = |name: &str, selected| BarItem {
        kind: BarItemKind::Tab,
        name: name.into(),
        selected,
    };
    let items = vec![tab("Home", true), tab("Movies", false)];
    let bar = |focused| Request::BarItems {
        items: items.clone(),
        focused,
    };
    // Refreshed while the page is read.
    assert!(visit.says(&bar(None)).is_empty());
    assert_eq!(visit.reads(Holder::Bar), [Hears::Focus(ROOT)]);
    let heard = visit.says(&bar(Some(1)));
    assert_eq!(visit.focused(&heard).as_deref(), Some("Movies"));
    assert!(visit.says(&bar(None)).is_empty());
    let tree = visit.tree();
    let (bar, home) = (&tree.nodes[0], &tree.nodes[1]);
    assert_eq!((bar.role, bar.name.as_str()), (Role::Group, "Top bar"));
    assert_eq!((bar.class, home.class), ("ShellFocusHost", "RustShellTab"));
    assert!(home.selected && !tree.nodes[2].selected);
    assert_eq!(visit.reads(Holder::Page), [Hears::Focus(ROOT)]);
}

#[test]
fn a_menu_is_heard_by_its_name_and_then_its_rows() {
    let mut visit = Visit::on_a_page();
    let name = "Sort".to_owned();
    let heard = visit.tells(&Tell::TakeFocus { name });
    assert_eq!(visit.focused(&heard).as_deref(), Some("Sort"));
    let heard = visit.tells(&Tell::Focused {
        index: 0,
        name: "By name".into(),
    });
    assert_eq!(visit.focused(&heard).as_deref(), Some("By name"));
    // What the page says meanwhile isn't read.
    assert!(visit.focuses(0, "One").is_empty());
    let heard = visit.tells(&Tell::Closed);
    assert_eq!(visit.focused(&heard).as_deref(), Some("Home"));
}

#[test]
fn a_message_is_heard_by_itself() {
    let mut visit = Visit::on_a_page();
    let mut announce = |text: &str, is_urgent| {
        let text = text.to_owned();
        let heard = visit.tells(&Tell::Announce { text, is_urgent });
        (heard, visit.tree().node(LIVE).unwrap().clone())
    };
    let (heard, line) = announce("Added", false);
    assert_eq!(heard, [Hears::Live(LIVE)]);
    assert_eq!((line.name.as_str(), line.live), ("Added", Some(false)));
    let (heard, line) = announce("No connection", true);
    assert_eq!((heard.len(), line.live), (1, Some(true)));
    let (heard, line) = announce("", false);
    assert!(heard.is_empty() && line.name.is_empty());
}

#[test]
fn the_player_is_heard_by_its_controls_and_its_error() {
    let mut visit = Visit::on_a_page();
    assert_eq!(visit.asks(&Ask::PlayerComes), [Hears::Focus(ROOT)]);
    let heard = visit.player(&PlayerAsk::FocusHost);
    assert_eq!(visit.focused(&heard).as_deref(), Some("Player controls"));
    let heard = visit.player(&PlayerAsk::Announce { name: "Pause" });
    assert_eq!(visit.focused(&heard).as_deref(), Some("Pause"));
    visit.player(&PlayerAsk::ShowHost { is_shown: false });
    // An error, while the player itself had the focus already.
    let name = "This can't be played. Retry";
    assert!(visit.player(&PlayerAsk::NamePage { name }).is_empty());
    let heard = visit.player(&PlayerAsk::FocusPage);
    assert_eq!(visit.focused(&heard).as_deref(), Some(name));
}

#[test]
fn nothing_else_is_looked_into() {
    let asks = [Ask::PlayerBack, Ask::PlayerIsGone, Ask::Exit];
    for ask in &asks {
        assert!(!Narrator::follows(Said::Window(ask)));
    }
    assert!(!Narrator::follows(Said::Layer(&Tell::Look)));
    assert!(!Narrator::follows(Said::Player(&PlayerAsk::OpenLayer)));
    assert!(can_focus(ROOT) && !can_focus(LIVE));
}
