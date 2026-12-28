use super::*;

fn attach(pages: &mut Pages, page: u64, kind: &str) {
    pages.hear(&Ask::Attach { page, kind });
}

#[test]
fn the_page_on_screen_is_the_last_that_came() {
    let mut pages = Pages::default();
    assert_eq!(pages.is_title(), None);
    attach(&mut pages, 1, "shell");
    assert_eq!(pages.is_title(), None);
    attach(&mut pages, 2, "home");
    assert_eq!(pages.is_title(), Some(false));
    attach(&mut pages, 3, "title");
    // The one before is closed after the next has come.
    pages.hear(&Ask::Closed { page: 2 });
    assert_eq!(pages.is_title(), Some(true));
    pages.hear(&Ask::Closed { page: 3 });
    assert_eq!(pages.is_title(), None);
}

#[test]
fn the_keys_are_whose_the_window_says() {
    let mut pages = Pages::default();
    assert_eq!(pages.reads(), Holder::Page);
    let whose = Holder::Layer;
    pages.hear(&Ask::Reads { whose });
    assert_eq!(pages.reads(), whose);
}
