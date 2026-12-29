use super::*;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}

/// A window with page 4 on screen.
fn on_a_page() -> Reading {
    let mut reading = Reading::default();
    reading.window_asks(&Ask::Attach {
        page: 4,
        kind: "home",
    });
    says(
        &mut reading,
        4,
        &Request::Page {
            title: "Home".into(),
        },
    );
    lists(&mut reading, &["One", "Two"], false);
    reading
}

fn says(reading: &mut Reading, page: u64, request: &Request) {
    reading.window_asks(&Ask::Request {
        page,
        is_on_screen: true,
        is_current: true,
        request,
    });
}

fn lists(reading: &mut Reading, list: &[&str], append: bool) {
    let names = names(list);
    let total = None;
    says(
        reading,
        4,
        &Request::Names {
            names,
            append,
            total,
        },
    );
}

fn focuses(reading: &mut Reading, index: Option<usize>, name: &str) {
    let name = name.to_owned();
    says(reading, 4, &Request::Focused { index, name });
}

fn shown(reading: &Reading) -> Vec<String> {
    lines(&reading.tree())
}

#[test]
fn a_page_is_a_list_with_one_that_has_the_focus() {
    let mut reading = on_a_page();
    let quiet = ["* List \"Home\"", "  Item \"One\"", "  Item \"Two\""];
    assert_eq!(shown(&reading), quiet);
    assert_eq!(reading.focused_name(), "");

    // With the focus it says more of itself.
    focuses(&mut reading, Some(1), "Two, watched");
    assert_eq!(reading.focused_name(), "Two, watched");
    assert_eq!(shown(&reading)[2], "* Item \"Two, watched\" 2 of 2");
    let id = reading.tree().focus;
    lists(&mut reading, &["Three"], true);
    assert_eq!(
        reading.tree().focus,
        id,
        "the same thing keeps its number as more come"
    );
    assert_eq!(shown(&reading).len(), 4);

    focuses(&mut reading, None, "Retry");
    assert_eq!(shown(&reading)[4], "* Button \"Retry\"");
    lists(&mut reading, &["Four"], false);
    assert_eq!(shown(&reading), ["* List \"Home\"", "  Item \"Four\""]);
}

#[test]
fn a_card_has_its_row_and_its_place_in_it() {
    let mut reading = on_a_page();
    lists(&mut reading, &[], false);
    let mut focus = |row: &str, index, name: &str| {
        let card = crate::host::focus_in_list(row, index, 16, name.into());
        says(&mut reading, 4, &card);
        shown(&reading)
    };
    let expected = ["  List \"Continue Watching\"", "* Item \"One\" 1 of 16"];
    assert_eq!(focus("Continue Watching", 0, "One"), expected);
    // A list of the page's own is called what the page is.
    assert_eq!(
        focus("", 1, "Two"),
        ["  List \"Home\"", "* Item \"Two\" 2 of 16"]
    );
    focuses(&mut reading, None, "Retry");
    let expected = ["  List \"Home\"", "* Button \"Retry\""];
    assert_eq!(shown(&reading), expected);
}

#[test]
fn a_card_of_a_list_is_counted_also_while_more_can_come() {
    let mut reading = on_a_page();
    focuses(&mut reading, Some(1), "Two");
    assert_eq!(shown(&reading)[2], "* Item \"Two\" 2 of 2");
    let mut more = |total| {
        let names = names(&["Three"]);
        let append = true;
        let more = Request::Names {
            names,
            append,
            total,
        };
        says(&mut reading, 4, &more);
        shown(&reading)[2].clone()
    };
    assert_eq!(more(Some(340)), "* Item \"Two\" 2 of 340");
    // The server said less than came.
    assert_eq!(more(Some(1)), "* Item \"Two\" 2 of 4");
}

#[test]
fn an_index_past_the_list_is_something_else() {
    let mut reading = on_a_page();
    focuses(&mut reading, Some(2), "Later");
    assert_eq!(reading.focused_name(), "Later");
    assert_eq!(shown(&reading)[3], "* Button \"Later\"");
}

#[test]
fn a_password_is_never_read() {
    let mut reading = on_a_page();
    let field = |is_password| Request::FocusedField {
        name: "Password".into(),
        text: "secret".into(),
        is_password,
        takes_text: true,
    };
    says(&mut reading, 4, &field(true));
    assert_eq!(shown(&reading)[3], "* Edit \"Password\" (a password)");
    assert_eq!(reading.tree().nodes[3].value, "");
    says(&mut reading, 4, &field(false));
    assert_eq!(shown(&reading)[3], "* Edit \"Password\" = \"secret\"");
    assert_eq!(reading.focused_name(), "Password");
}

#[test]
fn a_field_keeps_the_focus_while_its_results_come() {
    let mut reading = on_a_page();
    let field = Request::FocusedField {
        name: "Search".into(),
        text: "b".into(),
        is_password: false,
        takes_text: true,
    };
    says(&mut reading, 4, &field);
    lists(&mut reading, &["Three"], false);
    assert_eq!(reading.focused_name(), "Search");
    let expected = [
        "  List \"Home\"",
        "  Item \"Three\"",
        "* Edit \"Search\" = \"b\"",
    ];
    assert_eq!(shown(&reading), expected);
    focuses(&mut reading, Some(0), "Three");
    assert_eq!(shown(&reading)[1..], ["* Item \"Three\" 1 of 1"]);
}

#[test]
fn only_the_page_on_screen_is_read() {
    let mut reading = on_a_page();
    let title = |title: &str| Request::Page {
        title: title.into(),
    };
    says(&mut reading, 3, &title("Before"));
    assert_eq!(reading.tree().nodes[0].name, "Home");
    reading.window_asks(&Ask::Closed { page: 3 });
    assert_eq!(reading.tree().nodes.len(), 3);
    reading.window_asks(&Ask::Attach {
        page: 5,
        kind: "search",
    });
    assert_eq!(shown(&reading), ["* List \"\""]);
    says(&mut reading, 5, &title("Search"));
    reading.window_asks(&Ask::Closed { page: 5 });
    assert_eq!(shown(&reading), ["* List \"\""]);
}

#[test]
fn the_shell_comes_without_a_change_to_the_page() {
    let mut reading = on_a_page();
    reading.window_asks(&Ask::Attach {
        page: 1,
        kind: "shell",
    });
    assert_eq!(reading.tree().nodes.len(), 3);
}

fn bar_items(focused: Option<usize>) -> Request {
    let item = |kind, name: &str, selected| BarItem {
        kind,
        name: name.into(),
        selected,
    };
    Request::BarItems {
        items: vec![
            item(BarItemKind::Tab, "Home", true),
            item(BarItemKind::Tab, "Movies", false),
            item(BarItemKind::Avatar, "Profile", false),
            item(BarItemKind::Row, "Settings", true),
        ],
        focused,
    }
}

#[test]
fn the_bar_is_read_while_it_has_the_focus() {
    let mut reading = on_a_page();
    says(&mut reading, 1, &bar_items(Some(1)));
    assert_eq!(reading.part(), Part::Page);
    let whose = |whose| Ask::Reads { whose };
    reading.window_asks(&whose(Holder::Bar));
    assert_eq!(reading.part(), Part::Bar);
    assert_eq!(reading.focused_name(), "Movies");
    let expected = [
        "  Bar \"Top bar\"",
        "  Tab \"Home\" (selected)",
        "* Tab \"Movies\"",
        "  Button \"Profile\"",
        "  MenuRow \"Settings\"",
    ];
    assert_eq!(shown(&reading), expected);

    reading.window_asks(&whose(Holder::Page));
    assert_eq!(reading.tree().nodes[0].name, "Home");
    // It has to say again what has the focus.
    reading.window_asks(&whose(Holder::Bar));
    assert_eq!(reading.focused_name(), "");
}

#[test]
fn the_bar_of_somebody_else_is_not_read() {
    let mut reading = on_a_page();
    reading.window_asks(&Ask::Request {
        page: 1,
        is_on_screen: true,
        is_current: false,
        request: &bar_items(Some(0)),
    });
    reading.window_asks(&Ask::Reads { whose: Holder::Bar });
    assert_eq!(shown(&reading), ["* Bar \"Top bar\""]);
}

#[test]
fn what_is_open_over_a_page_is_read_until_it_closes() {
    let mut reading = on_a_page();
    focuses(&mut reading, Some(0), "One");
    let name = || "Leave Bale?".to_owned();
    reading.layer_tells(&Tell::TakeFocus { name: name() });
    let stay = Tell::Focused {
        index: 0,
        name: "Stay".into(),
    };
    reading.layer_tells(&stay);
    let expected = ["  List \"Leave Bale?\"", "* Button \"Stay\""];
    assert_eq!(shown(&reading), expected);
    assert_eq!(
        (reading.part(), reading.focused_name()),
        (Part::Layer, "Stay")
    );

    reading.layer_tells(&Tell::GiveFocusBack);
    assert_eq!(
        (reading.part(), reading.focused_name()),
        (Part::Page, "One")
    );
    reading.layer_tells(&Tell::Closed);
    reading.layer_tells(&Tell::TakeFocus { name: name() });
    assert_eq!(
        reading.focused_name(),
        "",
        "nothing is left of the one before"
    );
}

#[test]
fn a_film_has_no_name_and_its_controls_have() {
    use crate::player_host::Ask as FromPlayer;
    let mut reading = on_a_page();
    reading.window_asks(&Ask::PlayerComes);
    assert_eq!((reading.part(), reading.focused_name()), (Part::Player, ""));
    reading.player_asks(&FromPlayer::Announce { name: "Pause" });
    reading.player_asks(&FromPlayer::FocusHost);
    assert_eq!(
        (reading.part(), reading.focused_name()),
        (Part::Controls, "Pause")
    );
    let expected = ["  List \"Player controls\"", "* Button \"Pause\""];
    assert_eq!(shown(&reading), expected);

    // A dialog over the controls, and back.
    let name = "Still watching?".to_owned();
    reading.layer_tells(&Tell::TakeFocus { name });
    assert_eq!(reading.part(), Part::Layer);
    reading.layer_tells(&Tell::Closed);
    assert_eq!(reading.focused_name(), "Pause");

    reading.player_asks(&FromPlayer::ShowHost { is_shown: false });
    assert_eq!(reading.part(), Part::Player);
    let name = "Playback failed. Retry";
    reading.player_asks(&FromPlayer::NamePage { name });
    reading.player_asks(&FromPlayer::FocusPage);
    assert_eq!(shown(&reading), ["* Page \"Playback failed. Retry\""]);
    reading.window_asks(&Ask::PlayerLeaves);
    assert_eq!(reading.part(), Part::Page);
    reading.window_asks(&Ask::PlayerComes);
    assert_eq!(reading.focused_name(), "", "another film");
}
