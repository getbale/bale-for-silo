//! `open` and `play` on a title's page: an exact version of it when one is asked for, the focus on Play, and Play itself.

use bale_core::catalog::title::Title;

use super::asked::AskedTitle;
use super::{Act, Halt, NoTitle, Scene, Trip, conflict, failed, summary};
use crate::debug_server::Around;
use crate::debug_server::answer::{Answer, NOT_FOUND};
use crate::debug_server::notes::known;

const HAS_CHANGED: &str =
    "Detail target, playback choices or profile changed during file refresh\n";

/// What a title's page says of itself (its `description`).
#[derive(Clone, Debug, PartialEq)]
struct TitleState {
    /// loading, loaded, not-found or failed; "loaded" once everything that Play goes by is there.
    state: String,
    content: Option<String>,
    /// What Play plays; None: there is no Play.
    play: Option<String>,
    /// None: Auto.
    file: Option<String>,
    /// How often the viewer picked tracks.
    picks: Option<u32>,
    /// Play was pressed, and the player isn't there yet.
    is_opening: bool,
}

impl TitleState {
    fn read(description: &str) -> Self {
        let known = |name| known(description, name).map(str::to_owned);
        Self {
            state: known("state").unwrap_or_else(|| "loading".to_owned()),
            content: known("content"),
            play: known("play"),
            file: known("file"),
            picks: known("picks").and_then(|picks| picks.parse().ok()),
            is_opening: known("opening").as_deref() == Some("true"),
        }
    }

    fn is_loaded(&self) -> bool {
        self.state == "loaded"
    }
}

fn gone(text: &str) -> Halt {
    Halt::Says(Answer::text(NOT_FOUND, text))
}

impl<A: Around> Trip<'_, A> {
    pub(super) fn title(&self, asked: &AskedTitle, plays: bool) -> Result<Answer, Halt> {
        self.act(Act::OpenTitle(asked.id.clone()))?;
        let page = self.scene()?.title;
        let page = page.ok_or_else(|| failed("Detail navigation failed\n"))?;
        self.wait_for(page)?;
        let picked = match self.pick(page, asked) {
            Err(Halt::Says(refused)) => Err(refused),
            picked => Ok(picked?),
        };
        let scene = self.scene()?;
        if !self.is_on(&scene, page) {
            return Err(conflict(
                "navigation or profile changed during file selection\n",
            ));
        }
        picked.map_err(Halt::Says)?;
        if plays {
            return self.press_play(&scene, page, asked.start);
        }
        let now = self.state(&scene, page);
        Ok(Answer::ok(format!(
            "{}Status: loaded\nSelection: content={} file={}\n",
            summary(self.around),
            now.play.as_deref().unwrap_or("none"),
            now.file.as_deref().unwrap_or("auto"),
        )))
    }

    fn is_on(&self, scene: &Scene, page: u64) -> bool {
        self.is_same_viewer(scene) && scene.title == Some(page)
    }

    /// Nothing is known of a page that was left, or whose viewer has gone.
    fn state(&self, scene: &Scene, page: u64) -> TitleState {
        let is_on = self.is_on(scene, page);
        TitleState::read(if is_on { &scene.screen.page } else { "" })
    }

    /// Until the page has everything that it shows of the title.
    fn wait_for(&self, page: u64) -> Result<(), Halt> {
        self.watch(|scene| {
            if !self.is_on(scene, page) {
                return Some(Err(conflict("Detail navigation was superseded\n")));
            }
            match self.state(scene, page).state.as_str() {
                "not-found" => Some(Err(gone("unknown content id\n"))),
                "failed" => Some(Err(failed("Detail load failed\n"))),
                "loaded" if !scene.screen.is_fading => Some(Ok(())),
                _ => None,
            }
        })?
    }

    /// Has the page play what was asked for, and puts the focus on Play.
    fn pick(&self, page: u64, asked: &AskedTitle) -> Result<(), Halt> {
        let before = self.state(&self.scene()?, page);
        if !before.is_loaded() {
            return Err(conflict("Detail is not ready\n"));
        }
        if !asked.is_of(before.content.as_deref(), before.play.as_deref()) {
            return Err(conflict(
                "requested content is not the Detail Play target\n",
            ));
        }
        if let Some(file) = &asked.file {
            self.pick_file(page, file, &before)?;
        }
        if self.state(&self.scene()?, page).play.is_none() {
            return Err(conflict("Detail has no Play\n"));
        }
        self.act(Act::FocusPlay { page })
    }

    /// The page may have read its title minutes ago: before a version is said to be unknown the server is asked for those of now.
    fn pick_file(&self, page: u64, file: &str, before: &TitleState) -> Result<(), Halt> {
        let Some(target) = before.play.as_deref() else {
            return Err(conflict("Detail Play target is not ready\n"));
        };
        let read = self.around.read_title(page, target, self.time_left()?);
        let title = match read {
            Err(NoTitle::Failed) => return Err(Halt::Failed),
            Err(NoTitle::TimedOut) => return Err(Halt::TimedOut),
            Err(NoTitle::Gone) => None,
            Ok(title) => Some(title),
        };
        let is_as_before = |now: &TitleState| {
            now.is_loaded() && now.play == before.play && now.picks == before.picks
        };
        if !is_as_before(&self.state(&self.scene()?, page)) {
            return Err(conflict(HAS_CHANGED));
        }
        let title =
            title.ok_or_else(|| gone("Detail Play target no longer exists on the server\n"))?;
        check_file(&title, target, file)?;
        self.act(Act::PickFile {
            page,
            file: file.to_owned(),
        })?;
        self.watch(|scene| {
            let now = self.state(scene, page);
            if now.file.as_deref() == Some(file) {
                return Some(Ok(()));
            }
            (!is_as_before(&now)).then(|| Err(conflict(HAS_CHANGED)))
        })?
    }

    fn press_play(&self, scene: &Scene, page: u64, start: Option<f64>) -> Result<Answer, Halt> {
        self.check_nothing_is_open(scene)?;
        self.act(Act::Play { page, start })?;
        // Until the page has opened the player or given up.
        self.watch(|scene| (!self.state(scene, page).is_opening).then_some(()))?;
        let scene = self.scene()?;
        if !self.is_same_viewer(&scene) {
            return Err(conflict("profile changed during playback handoff\n"));
        }
        match scene.player {
            Some(player) => self.play(player.number),
            None => Err(conflict("Detail Play handoff failed; no player opened\n")),
        }
    }
}

fn check_file(title: &Title, target: &str, file: &str) -> Result<(), Halt> {
    if title.content_id != target || title.plays_episodes() {
        return Err(conflict(
            "server detail does not describe the Detail Play target\n",
        ));
    }
    let mut versions = title.versions().iter();
    if !versions.any(|version| version.file_id.as_deref() == Some(file)) {
        return Err(gone(
            "unknown file id for the Detail Play target (checked fresh server detail)\n",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first line is the one that title_page/tests/told.rs expects of a page.
    #[test]
    fn a_pages_description_is_read() {
        let state = TitleState::read(
            "Detail: state=loaded content=show episode=1-1 library=none play=1-1 file=auto cast=false picks=0 opening=false",
        );
        let some = |text: &str| Some(text.to_owned());
        assert!(state.is_loaded() && !state.is_opening);
        assert_eq!((state.content, state.play), (some("show"), some("1-1")));
        assert_eq!((state.file, state.picks), (None, Some(0)));
        let state = TitleState::read(
            "Detail: state=loaded content=film episode=none library=7 play=none file=uhd cast=true picks=3 opening=true",
        );
        assert_eq!((state.play, state.file), (None, some("uhd")));
        assert_eq!((state.picks, state.is_opening), (Some(3), true));
        assert_eq!(TitleState::read("").state, "loading");
    }
}
