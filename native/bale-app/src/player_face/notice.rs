//! What the viewer is told when the server plays another file than the one they picked, for as long as a toast of the player
//! lasts (TvPlayerViewModel.kt showPlayerMessage).

use bale_core::version_notice::{describe, effective_file_id};

use super::request::Request;
use super::{Cx, PlayerFace};

const SHOWN_FOR_MS: i64 = 5000;

/// Of one attempt.
#[derive(Debug, Default)]
pub struct VersionNotice {
    /// The plan it was last asked about, by its number in the attempt.
    seen: Option<u32>,
    /// The file it said something of: another plan with the same one stays quiet.
    file: Option<String>,
    said: Option<Said>,
}

#[derive(Clone, Debug)]
struct Said {
    text: String,
    at: i64,
}

impl Said {
    fn is_due(&self, now_ms: i64) -> bool {
        (0..SHOWN_FOR_MS).contains(&(now_ms - self.at))
    }
}

/// Of the visit: each notice becomes a toast once.
#[derive(Debug, Default)]
pub struct Told {
    at: Option<i64>,
    is_up: bool,
    #[cfg(any(test, feature = "debug-probes"))]
    pub sample_at: Option<i64>,
}

impl PlayerFace {
    /// Of the tick. Only once the film runs, so that no wait takes from the time to read it.
    pub(super) fn update_version_notice(&mut self, cx: &mut Cx) {
        let facts = cx.facts;
        #[cfg(any(test, feature = "debug-probes"))]
        if facts.is_open()
            && let Some(at) = self.told.sample_at
        {
            let text = "Playback version changed".to_owned();
            let sample = Said { text, at };
            if sample.is_due(facts.now_ms) {
                return self.tell(&sample, cx);
            }
        }
        let can_say =
            facts.is_open() && !facts.is_suspended() && facts.is_running() && facts.is_shown();
        if !can_say || !facts.has_attempt() || !self.observe_version(facts.now_ms) {
            if std::mem::take(&mut self.told.is_up) {
                cx.ask(Request::HideVersionNotice);
            }
            return;
        }
        let said = self.attempt.as_ref().and_then(|a| a.notice.said.as_ref());
        if let Some(said) =
            said.filter(|said| said.is_due(facts.now_ms) && self.told.at != Some(said.at))
        {
            let said = said.clone();
            self.tell(&said, cx);
        }
    }

    fn tell(&mut self, said: &Said, cx: &mut Cx) {
        if self.told.at.replace(said.at) != Some(said.at) {
            self.told.is_up = true;
            cx.ask(Request::ShowVersionNotice(said.text.clone()));
        }
    }

    /// False: nothing plays yet.
    fn observe_version(&mut self, now_ms: i64) -> bool {
        let Some(attempt) = &mut self.attempt else {
            return false;
        };
        let Some(playing) = &attempt.playing else {
            return false;
        };
        let notice = &mut attempt.notice;
        if notice.seen.replace(playing.number) == Some(playing.number) {
            return true;
        }
        let versions = self.opened.title.versions();
        let picked = self.opened.file.as_deref();
        let Some(text) = describe(&playing.plan, picked, Some(&playing.decoders), versions) else {
            (notice.file, notice.said) = (None, None);
            return true;
        };
        let file = effective_file_id(&playing.plan).map(str::to_owned);
        if notice.file != file {
            notice.file = file;
            notice.said = Some(Said { text, at: now_ms });
        }
        true
    }
}
