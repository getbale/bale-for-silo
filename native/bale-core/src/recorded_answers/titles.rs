//! A title's page: the title, its seasons and episodes, the collections it is in, and the tracks chosen for it.

use super::*;
use crate::title_calls;

fn run(name: &str, with: &Value, api: Api, memory: &Memory) -> Outcome {
    let title = |title: Arc<_>| (json!(*title), Some(Page::Title(title)));
    match name {
        "title.read" => title_calls::title(api, &read(with))
            .map(Arc::new)
            .map(title),
        "title.kept" => memory.titles.title(api, &read(with)).map(title),
        "title.page_ahead" => written(memory.titles.read_page_ahead(api, &read(with))),
        "title.seasons" => written(title_calls::seasons(api, &read(with))),
        "title.episodes" => written(title_calls::episodes(api, &read(with))),
        "title.collections" => {
            let (row, page) = title_calls::collections(api, &read(with))?.unzip();
            Ok((json!(row), page.map(Page::Landing)))
        }
        "title.track_choice" => written(title_calls::choose_track(api, &read(with))),
        name => panic!("no call {name}"),
    }
}

#[test]
fn titles_are_read_as_recorded() {
    replay(
        include_str!("../../tests/fixtures/title-answers.txt"),
        100,
        run,
    );
}
