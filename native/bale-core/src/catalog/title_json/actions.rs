//! The buttons under a title's hero (`RustDetailItems.Actions`, `PlayLabel`); a title of Requests has its own
//! (request_calls/detail_page.rs).

use serde::Serialize;

use crate::catalog::play_episode::PlayEpisode;
use crate::catalog::title::Title;

/// One button. `kind` names it to `bale_ui` and to C#.
#[derive(Serialize)]
pub struct Action {
    kind: &'static str,
    label: String,
    /// Resume's time left.
    detail: Option<String>,
    /// Resume's watched share.
    progress: Option<f64>,
    /// The title is on the watchlist; in Requests: followed.
    pub on: bool,
    /// Of a pill that only says something.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<&'static str>,
}

impl Action {
    pub fn new(kind: &'static str, label: impl Into<String>) -> Self {
        Self {
            kind,
            label: label.into(),
            detail: None,
            progress: None,
            on: false,
            icon: None,
        }
    }

    pub fn kind(&self) -> &'static str {
        self.kind
    }
}

/// Play, Start Over when there is a position, Trailer when there is one, Watchlist and "…". `same_clock` as in
/// `DrawOptions`.
pub fn actions(title: &Title, play: Option<PlayEpisode>, same_clock: bool) -> Vec<Action> {
    let watchlist = Action {
        on: title.flags.in_watchlist,
        ..Action::new("watchlist", "Watchlist")
    };
    let more = Action::new("more", "More");
    if !title.can_play() {
        // ui-pages.md B.1 "Audiobooks: coming soon": one pill in Play's place.
        let coming_soon = Action::new("coming-soon", "Audiobooks coming soon");
        return vec![coming_soon, watchlist, more];
    }

    // The progress of a whole series must never show on an episode (TvItemDetailScreen.HeroActionRow).
    let (resume, duration) = if title.plays_episodes() {
        (
            play.and_then(PlayEpisode::resume_seconds),
            play.and_then(PlayEpisode::duration_seconds),
        )
    } else {
        (title.resume_seconds, title.duration_seconds)
    };
    let resume = resume.filter(|_| same_clock);
    let left = resume.zip(duration).and_then(|(at, of)| time_left(at, of));
    let (detail, progress) = left.unzip();
    let resumes = resume.is_some_and(|seconds| seconds > 0.0);
    let verb = if resumes { "Resume" } else { "Play" };
    let episode = play.filter(|_| title.plays_episodes());
    let label = match episode {
        Some(episode) => format!("{verb} {}", episode.code(title.is_series())),
        None => verb.to_owned(),
    };

    let play = Action {
        detail,
        progress,
        ..Action::new("play", label)
    };
    let restart = resumes.then(|| Action::new("restart", "Start Over"));
    let trailer = title
        .hero_trailer()
        .map(|_| Action::new("trailer", "Trailer"));
    let first = [Some(play), restart, trailer].into_iter().flatten();
    first.chain([watchlist, more]).collect()
}

/// "12 min left" and the watched share; None when the position doesn't lie in the length
/// (`LayoutV2Editorial.Resume`).
fn time_left(position: f64, duration: f64) -> Option<(String, f64)> {
    if !(position > 0.0 && position < duration && duration.is_finite()) {
        return None;
    }
    let minutes = ((duration - position) / 60.0).ceil().max(1.0);
    // .NET writes a double this long with an exponent, "1E+15".
    let minutes = if minutes < 1e15 {
        format!("{minutes}")
    } else {
        format!("{minutes:E}").replacen('E', "E+", 1)
    };
    Some((format!("{minutes} min left"), position / duration))
}
