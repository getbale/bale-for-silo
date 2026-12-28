//! `av1-decoder` and `av1-claim`: who decodes the next films' AV1, and how much of it the server is told that this console takes.
//! The rav1g project's scripts read the answers.

use super::Around;
use super::answer::Answer;
use super::request::Request;

const DECODER_USAGE: &str = "usage: GET /av1-decoder or POST /av1-decoder?mode={dav1d|rav1g}\n";
const CLAIM_USAGE: &str =
    "usage: GET /av1-claim or POST /av1-claim?height={1080|2160|2160-dav1d}\n";

/// Of `av1-claim`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Av1Claim {
    /// 1080p60, whoever decodes.
    Hd,
    /// As a release: rav1g's 2160p60, if it can be used here.
    #[default]
    Uhd,
    /// The same with dav1d, which isn't expected to play it smoothly: to measure memory.
    UhdWithDav1d,
}

impl Av1Claim {
    fn read(height: &str) -> Option<Self> {
        match height {
            "1080" => Some(Self::Hd),
            "2160" => Some(Self::Uhd),
            "2160-dav1d" => Some(Self::UhdWithDav1d),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Hd => "1080",
            Self::Uhd => "2160",
            Self::UhdWithDav1d => "2160-dav1d",
        }
    }

    pub fn max_height(self) -> i32 {
        if self == Self::Hd { 1080 } else { 2160 }
    }
}

/// What the program found of rav1g.dll.
#[derive(Clone, Debug, Default)]
pub struct Rav1gFound {
    pub is_packaged: bool,
    pub is_usable: bool,
    pub detail: String,
}

pub fn decoder(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    if request.method == "GET" {
        if !query.is_empty() {
            return Answer::bad(DECODER_USAGE);
        }
        return Answer::ok(describe_decoder(around));
    }
    let mode = query.get("mode").filter(|_| query.len() == 1);
    let Some(mode @ ("dav1d" | "rav1g")) = mode else {
        return Answer::bad("mode must be dav1d or rav1g\n");
    };
    let is_dav1d = mode == "dav1d";
    around
        .media()
        .film_switches()
        .set(|set| set.uses_dav1d = is_dav1d);
    around.log(&format!(
        "Debug AV1 decoder: {mode}; applies to the next playback attempt"
    ));
    if !is_dav1d {
        // Its programs are compiled from now on, and not while the first film waits for them.
        around.media().warm_rav1g();
    }
    Answer::ok(describe_decoder(around))
}

/// The switch, whether rav1g can be used here at all, and the library's own line once a film had it loaded.
fn describe_decoder(around: &impl Around) -> String {
    let found = around.media().rav1g();
    let is_dav1d = around.media().film_switches().read(|set| set.uses_dav1d);
    let mode = if is_dav1d { "dav1d" } else { "rav1g" };
    let packaged = if found.is_packaged {
        "packaged"
    } else {
        "missing (no release pinned in scripts/rav1g.json)"
    };
    let instead = if found.is_usable {
        ""
    } else {
        ": AV1 stays on dav1d at 1080p60"
    };
    let loaded = around.media().decoder_log().loaded();
    let loaded = loaded.as_deref().unwrap_or("not loaded yet");
    format!(
        "av1-decoder={mode}\nrav1g.dll={packaged}\nrav1g check={}{instead}\nrav1g={loaded}\n",
        found.detail
    )
}

pub fn claim(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    let films = around.media().film_switches();
    if request.method == "POST" {
        let height = query.get("height").filter(|_| query.len() == 1);
        let Some(claim) = height.and_then(Av1Claim::read) else {
            return Answer::bad("height must be 1080, 2160 or 2160-dav1d\n");
        };
        films.set(|set| set.av1_claim = claim);
        around.log(&format!(
            "Debug AV1 claim: {}; applies to the next playback attempt",
            claim.word()
        ));
    } else if !query.is_empty() {
        return Answer::bad(CLAIM_USAGE);
    }
    let claim = films.read(|set| set.av1_claim);
    Answer::ok(format!("av1-claim={}\n", claim.word()))
}
