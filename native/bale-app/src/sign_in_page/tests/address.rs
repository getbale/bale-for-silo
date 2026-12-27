//! The server's address: the form, and asking whether it is a server.

use bale_core::server_probe::SetupArguments;
use ui::signin_content::{Button, Card, Content, Gap, Ink, Item, Placed, Width};

use super::*;

fn placed(item: Item, gap: Gap) -> Placed {
    Placed {
        item,
        gap,
        entry: None,
    }
}

fn button(label: &str, ready: bool) -> Button {
    Button {
        label: label.into(),
        ready,
        destructive: false,
    }
}

/// Types this address and chooses Connect.
fn connect(address: &str) -> Visit {
    let mut visit = enter();
    visit.is_slow = true;
    visit.type_in(address);
    visit.press("Connect");
    visit
}

impl Visit {
    /// The addresses that are being asked, each with whether it is the last one.
    fn asks(&self) -> Vec<(&str, bool)> {
        let calls = self.waiting.iter();
        let asked = calls.filter_map(|call| match call.task {
            Task::Setup(SetupArguments { last }) => Some((call.server.as_str(), last)),
            _ => None,
        });
        asked.collect()
    }
}

#[test]
fn it_opens_empty_with_focus_in_the_field() {
    let visit = enter();
    let expected = Content {
        items: vec![
            placed(Item::Title("Connect to your server".into()), Gap::None),
            placed(
                Item::Text {
                    text: "Type the address you use for Silo. Bale tries a secure connection first."
                        .into(),
                    ink: Ink::Secondary,
                },
                Gap::S,
            ),
            placed(
                Item::Field {
                    name: "media.example.com".into(),
                    width: Width::Column,
                    button: None,
                },
                Gap::L,
            ),
            placed(
                Item::Buttons(vec![button("Connect", false), button("Advanced", true)]),
                Gap::L,
            ),
        ],
        card: Some(Card {
            title: "Easier with a phone".into(),
            text: "Open Silo on a phone or tablet on the same Wi\u{2011}Fi and tap Set up. It finishes this for you."
                .into(),
        }),
        ..Content::default()
    };
    assert_eq!(*visit.screen.content(), expected);
    assert_eq!(visit.screen.focused(), "media.example.com");
    assert_eq!(visit.typing.as_deref(), Some("server"));
    assert!(!visit.is_keyboard_up);
    assert_eq!(
        visit.since(0),
        [
            &Request::FindServers { on: true },
            &Request::Page {
                title: "Connect to your server".into()
            },
            &Request::BackButton { shown: false },
            &FOCUS,
        ]
    );
    assert_eq!(visit.paths(), [""; 0]);
}

#[test]
fn a_press_on_the_field_opens_the_keyboard() {
    let mut visit = enter();
    visit.press("media.example.com");
    assert!(visit.is_keyboard_up);
    let (field, _) = &visit.fields[0];
    assert!(field.spec.enabled && field.spec.opens && !field.spec.password);
}

#[test]
fn connect_is_there_for_an_address() {
    let mut visit = enter();
    visit.type_in(" ");
    assert_eq!(
        visit.screen.buttons(),
        [("Connect", false), ("Advanced", true)]
    );
    visit.type_in("silo.example");
    assert_eq!(
        visit.screen.buttons(),
        [("Connect", true), ("Advanced", true)]
    );
}

#[test]
fn an_address_without_encryption_says_so() {
    let hint = "This address uses unencrypted HTTP. Fine on a trusted home network; avoid it on public Wi-Fi.";
    let mut visit = enter();
    visit.type_in("http://silo.example");
    assert_eq!(visit.lines()[3], hint);
    visit.type_in("silo.example");
    assert!(!visit.has_line(hint));
    // A scheme of its own counts, not the one that is typed.
    visit.press("Advanced");
    visit.press("HTTP");
    assert_eq!(visit.lines()[3], hint);
}

#[test]
fn advanced_shows_the_scheme_and_the_port() {
    let mut visit = enter();
    visit.press("Advanced");
    assert_eq!(visit.screen.focused(), "Advanced");
    assert_eq!(
        visit.lines()[3..],
        [
            "Connect (dimmed) | Advanced",
            "Auto* | HTTPS | HTTP",
            "[Port: auto]"
        ]
    );
    let content = visit.screen.content();
    let [.., schemes, port] = &content.items[..] else {
        panic!("{content:?}");
    };
    assert_eq!((schemes.gap, schemes.entry), (Gap::M, Some(0)));
    assert_eq!(port.gap, Gap::S);
    assert!(matches!(
        port.item,
        Item::Field {
            width: Width::Port,
            ..
        }
    ));

    visit.press("HTTPS");
    assert!(visit.has_line("Auto | HTTPS* | HTTP"));
    assert_eq!(visit.screen.content().items[4].entry, Some(1));
    visit.fill("Port: auto", "8443");
    // It is kept while the row is away.
    visit.press("Advanced");
    assert!(!visit.has_line("[Port: auto]"));
    visit.press("Advanced");
    assert_eq!(visit.field_text("port"), "8443");
}

#[test]
fn what_advanced_says_is_asked() {
    let mut visit = enter();
    visit.is_slow = true;
    visit.type_in("silo.example/media/");
    visit.press("Advanced");
    visit.fill("Port: auto", "8443");
    visit.press("HTTPS");
    visit.press("Connect");
    assert_eq!(visit.asks(), [("https://silo.example:8443/media", true)]);
}

#[test]
fn an_address_that_is_none_says_why_and_asks_nobody() {
    let mut visit = connect("ftp://silo.example");
    assert!(visit.waiting.is_empty());
    let error = visit.lines()[3].clone();
    assert!(!error.is_empty());
    let item = &visit.screen.content().items[3].item;
    assert!(matches!(
        item,
        Item::Text {
            ink: Ink::Destructive,
            ..
        }
    ));
    assert_eq!(visit.screen.focused(), "media.example.com");
    // Until something else is typed.
    visit.type_in("silo.example");
    assert!(!visit.has_line(&error));
}

#[test]
fn an_error_about_the_ports_field_shows_the_field() {
    let mut visit = enter();
    visit.type_in("silo.example");
    visit.press("Advanced");
    visit.fill("Port: auto", "70000");
    visit.press("Advanced");
    visit.press("Connect");
    assert_eq!(visit.screen.focused(), "Port: auto");
    assert_eq!(visit.typing.as_deref(), Some("port"));

    // Not for a port in the address itself.
    let visit = connect("silo.example:70000");
    assert_eq!(visit.screen.focused(), "media.example.com");
    assert!(!visit.has_line("[Port: auto]"));
}

#[test]
fn a_secure_connection_is_tried_first_and_the_other_one_asks() {
    let mut visit = connect("silo.example");
    assert_eq!(visit.asks(), [("https://silo.example", false)]);
    visit.says(Contract::Connection, Outcome::TryNext);
    assert_eq!(visit.asks(), [("http://silo.example", false)]);
    visit.says(Contract::Connection, Outcome::TryNext);
    // The port that Silo has by itself.
    assert_eq!(visit.asks(), [("http://silo.example:8090", true)]);
    visit.says(Contract::V2, ready(Some("server-7")));
    assert_eq!(visit.on_their_way(), ["server name"]);
    assert_eq!(visit.waiting[0].server, "http://silo.example:8090");
    visit.reply(Answer::Name(Some("Cinema".into())));
    assert!(matches!(visit.asked.last(), Some(Request::Consent { .. })));
    assert!(visit.waiting.is_empty());
}

#[test]
fn a_secure_server_is_used_without_a_question() {
    let mut visit = connect("silo.example");
    visit.says(Contract::V2, ready(Some("server-7")));
    visit.reply(Answer::Name(Some("Cinema".into())));
    let server = Request::UseServer {
        address: "https://silo.example".into(),
        new: Some(NewServer {
            name: Some("Cinema".into()),
            id: Some("server-7".into()),
        }),
        allows_http: false,
    };
    assert_eq!(visit.asked.last(), Some(&server));
    // Nothing goes to the server before it is saved.
    assert!(visit.waiting.is_empty());

    visit.is_ready("https://silo.example", Some("Cinema"));
    assert_eq!(visit.title(), "Sign in to Cinema");
    assert_eq!(visit.on_their_way(), ["server branding", "sign-in options"]);
    assert!(visit.asked.contains(&Request::FindServers { on: false }));
}

#[test]
fn an_address_is_told_nothing_about_who_asks() {
    let mut visit = enter();
    let address = visit.server.base.clone();
    visit.type_in(&address);
    visit.press("Connect");
    assert_eq!(
        visit.paths(),
        [
            "/api/v2/system/info",
            "/api/v2/system/setup",
            "/api/v2/auth/signup",
            "/api/v2/system/identity",
            "/api/v2/theme/branding",
        ]
    );
    for request in visit.server.requests() {
        let header = |name: &str| {
            let mut headers = request.headers.iter();
            headers.find(|(own, _)| own.eq_ignore_ascii_case(name))
        };
        assert!(header("X-Silo-Client").is_none() && header("Authorization").is_none());
        assert_eq!(header("Cache-Control").unwrap().1, "no-store, no-cache");
    }
    assert!(matches!(visit.asked.last(), Some(Request::Consent { .. })));
}

#[test]
fn an_address_that_is_no_server_says_what_it_is() {
    let detail = Some("Down for repairs.".to_owned());
    for (outcome, expected) in [
        (
            Outcome::Unreachable { detail: None },
            "Could not reach a Silo server at that address.",
        ),
        (
            Outcome::Unreachable { detail },
            "Could not reach server: Down for repairs.",
        ),
        (
            Outcome::Jellyfin,
            "This address is for Jellyfin-compatible apps. Use your main Silo server address instead.",
        ),
        (
            Outcome::UpdateRequired,
            "This server runs an older Silo release that this app no longer supports. Update the server, then try again.",
        ),
    ] {
        let mut visit = connect("https://silo.example");
        visit.says(Contract::MalformedResponse, outcome);
        assert_eq!(visit.lines()[3], expected);
        assert_eq!(visit.screen.focused(), "Connect");
        assert!(visit.waiting.is_empty());
    }
}

#[test]
fn a_server_without_accounts_is_set_up_elsewhere() {
    let mut visit = enter();
    visit.library().needs_setup = true;
    let address = visit.server.base.clone();
    visit.type_in(&address);
    visit.press("Connect");
    let expected =
        "This server has no accounts yet. Set it up on your phone or in a browser, then try again.";
    assert!(visit.has_line(expected));
    assert_eq!(visit.screen.focused(), "Connect");
    assert!(
        !visit
            .asked
            .iter()
            .any(|request| matches!(request, Request::UseServer { .. } | Request::Consent { .. }))
    );
}

#[test]
fn a_call_that_breaks_says_that_nothing_was_saved() {
    let mut visit = connect("https://silo.example");
    visit.fail(ApiError::Unreadable);
    assert!(visit.has_line("Unable to save the server. Please try again."));
}

#[test]
fn while_it_connects_the_rest_of_the_form_waits() {
    let mut visit = connect("silo.example");
    assert_eq!(visit.lines()[3], "Connecting… (dimmed) | Advanced");
    // The button that was pressed keeps the focus.
    assert_eq!(visit.screen.focused(), "Connecting…");
    visit.press("Connecting…");
    assert_eq!(visit.asks().len(), 1);
    visit.press("Advanced");
    assert!(!visit.has_line("Auto* | HTTPS | HTTP"));
    let (field, _) = &visit.fields[0];
    assert!(field.spec.enabled && !field.spec.opens);
}

#[test]
fn enter_in_a_field_connects() {
    let mut visit = enter();
    visit.is_slow = true;
    visit.press("media.example.com");
    visit.type_in("silo.example");
    visit.submit();
    assert!(!visit.is_keyboard_up);
    assert_eq!(visit.asks(), [("https://silo.example", false)]);
}

#[test]
fn a_list_that_cant_be_read_takes_no_address() {
    let mut visit = before(Opens::UnreadableList, Silo::default());
    visit.enter_as(attach());
    let error = "Unable to load the saved server list. Your saved session has not been removed.";
    assert_eq!(visit.lines()[3], error);
    assert!(!visit.asked.contains(&Request::FindServers { on: true }));
    visit.type_in("silo.example");
    assert_eq!(visit.screen.buttons()[0], ("Connect", false));
    visit.press("Connect");
    visit.go_to("media.example.com");
    visit.submit();
    assert!(visit.paths().is_empty() && visit.waiting.is_empty());
}

#[test]
fn a_server_that_cant_be_saved_leaves_the_viewer_on_the_form() {
    let mut visit = connect("https://silo.example");
    visit.says(Contract::V2, ready(None));
    visit.reply(Answer::Name(None));
    // The host is saving it.
    visit.press("Connect");
    assert!(visit.waiting.is_empty());
    visit.told(Told::ServerRefused);
    assert!(visit.has_line("Unable to save the server. Please try again."));
    assert_eq!(visit.screen.focused(), "Connect");
    visit.press("Connect");
    assert_eq!(visit.asks().len(), 1);
}
