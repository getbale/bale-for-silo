//! `suboverlay`: a subtitle file by hand, with fonts, over whatever plays, and what the subtitles' layer counts. The player loads its
//! plan's subtitles itself; a file given here lasts until the next film. `renderer` has libass or ass-rs draw what is loaded from
//! then on, the player's own subtitles too. No address is ever answered or logged.

use bale_core::hand_download::path;

use super::Around;
use super::answer::{Answer, FAILED};
use super::playing::{NO_PAGE, Reads, read};
use super::request::{Request, unescaped};
use super::stage_probes::NoGpu;
use crate::player_flow::debug::NO_PIPELINE;

const USAGE: &str = "usage: GET /suboverlay | GET /suboverlay?events=1..500 (bitmap sink events since the last bind) | POST /suboverlay?action=load&url=<http(s) url>[&font=<http(s) url>...] | POST /suboverlay?action=clear | POST /suboverlay?action=renderer&name=libass|ass-rs (from the next load on)\n";
const DEFAULT_EVENTS: u32 = 50;
const MOST_EVENTS: u32 = 500;
const LARGEST_SCRIPT: usize = 8 * 1024 * 1024;
/// A font for Chinese or Japanese is far larger than any script.
const LARGEST_FONT: usize = 32 * 1024 * 1024;
const MOST_FONTS: usize = 16;
const BAD_GATEWAY: &str = "502 Bad Gateway";
const NOT_IMPLEMENTED: &str = "501 Not Implemented";
/// `ERROR_INVALID_STATE`: no film plays that a subtitle could be drawn over.
const NO_FILM: i32 = 0x8007_139F_u32 as i32;
/// The number for a library that isn't there, which scripts know.
const NO_LIBRARY: i32 = 0x8013_1524_u32 as i32;

/// What is drawn over the film.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subtitles {
    /// bale_gpu's: 0 ASS, 1 SubRip, 2 WebVTT.
    pub format: u32,
    pub script: String,
    /// A name and a font file each.
    pub fonts: Vec<(String, Vec<u8>)>,
}

/// Which of bale_gpu's renderers draws a script. libass, until the debug server says otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renderer {
    Libass,
    AssRs,
}

impl Renderer {
    fn named(name: &str) -> Option<Self> {
        match name {
            "libass" => Some(Self::Libass),
            "ass-rs" => Some(Self::AssRs),
            _ => None,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Libass => "libass",
            Self::AssRs => "ass-rs",
        }
    }
}

/// What came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub hresult: i32,
    /// What the layer counts now.
    pub report: String,
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    if request.method == "POST" {
        return change(&request.raw, around).unwrap_or_else(|refused| refused);
    }
    let query = &request.query;
    match query.get("events") {
        Some(count) if query.len() == 1 => events(count, around),
        None if query.is_empty() => match read(around, Reads::Subtitles) {
            // A library without ass-rs has nothing more to say.
            Ok(Some(report)) => {
                let renderers = around.media().subtitle_renderer(None);
                Answer::ok(report + &renderers.unwrap_or_default())
            }
            Ok(None) => Answer::conflict(NO_PAGE),
            Err(refused) => refused,
        },
        _ => Answer::bad(USAGE),
    }
}

/// The last pictures of subtitles that came to the layer.
fn events(count: &str, around: &impl Around) -> Answer {
    let is_plain = count.len() <= 3 && count.bytes().all(|byte| byte.is_ascii_digit());
    let count = match count {
        "" => Some(DEFAULT_EVENTS),
        count => count.parse().ok().filter(|_| is_plain),
    };
    let Some(count) = count.filter(|count| (1..=MOST_EVENTS).contains(count)) else {
        return Answer::bad(USAGE);
    };
    match around.media().subtitle_events(count) {
        Ok(events) => Answer::ok(events),
        Err(why) => not_answered(why, "bitmap event log", "bitmap events"),
    }
}

/// From the next load on: what is drawn now stays with the renderer it has.
fn choose(renderer: Renderer, around: &impl Around) -> Answer {
    let name = renderer.name();
    around.log(&format!("Debug suboverlay: renderer {name}"));
    match around.media().subtitle_renderer(Some(renderer)) {
        Ok(report) => Answer::ok(format!(
            "{name} draws the subtitles from the next load on: pick another subtitle track and this one again, or open a film\n{report}"
        )),
        Err(why) => not_answered(why, "choice of a renderer", "subtitle renderer"),
    }
}

/// bale_gpu couldn't be asked.
fn not_answered(why: NoGpu, function: &str, what: &str) -> Answer {
    let code = match why {
        NoGpu::Function => {
            let why = format!("bale_gpu.dll has no {function} (needs a debug-probes build)\n");
            return Answer::text(NOT_IMPLEMENTED, why);
        }
        NoGpu::Library => NO_LIBRARY,
        NoGpu::Refused(code) => code,
    };
    Answer::text(FAILED, format!("{what} failed hr=0x{code:08X}\n"))
}

fn change(raw: &str, around: &impl Around) -> Result<Answer, Answer> {
    let usage = || Answer::bad(USAGE);
    match Change::read(raw).ok_or_else(usage)? {
        Change::Clear => {
            around.log("Debug suboverlay: clear");
            let cleared = around.draw_subtitles(None)?;
            let drawn = cleared.ok_or_else(|| Answer::conflict(NO_PAGE))?;
            Ok(Answer::ok(format!("Cleared\n{}", drawn.report)))
        }
        Change::Load { url, fonts } => load(&url, &fonts, around),
        Change::Renderer(renderer) => Ok(choose(renderer, around)),
    }
}

enum Change {
    Clear,
    Load { url: String, fonts: Vec<String> },
    Renderer(Renderer),
}

impl Change {
    /// `font` may come more than once.
    fn read(raw: &str) -> Option<Self> {
        let (mut actions, mut names) = (Vec::new(), Vec::new());
        let (mut urls, mut fonts) = (Vec::new(), Vec::new());
        for pair in raw.split('&').filter(|pair| !pair.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let values = match unescaped(key).as_str() {
                "action" => &mut actions,
                "name" => &mut names,
                "url" => &mut urls,
                "font" => &mut fonts,
                _ => return None,
            };
            // A fragment is never sent.
            let value = unescaped(&value.replace('+', " "));
            values.push(value.split('#').next().unwrap_or_default().to_owned());
        }
        let [action] = actions.as_slice() else {
            return None;
        };
        let is_alone = urls.is_empty() && fonts.is_empty();
        if let [name] = names.as_slice() {
            let renderer = Renderer::named(name).filter(|_| action == "renderer" && is_alone);
            return renderer.map(Self::Renderer);
        }
        if !names.is_empty() {
            return None;
        }
        if action == "clear" {
            return is_alone.then_some(Self::Clear);
        }
        let is_address = |url: &String| path(url).is_some();
        let is_load = action == "load" && urls.len() == 1 && fonts.len() <= MOST_FONTS;
        let is_load = is_load && urls.iter().chain(&fonts).all(is_address);
        let url = urls.pop().filter(|_| is_load)?;
        Some(Self::Load { url, fonts })
    }
}

fn load(url: &str, fonts: &[String], around: &impl Around) -> Result<Answer, Answer> {
    let no_page = || Answer::conflict(NO_PAGE);
    // Nothing is downloaded when there is nothing to draw over.
    read(around, Reads::Subtitles)?.ok_or_else(no_page)?;
    around.log(&format!("Debug suboverlay: load fonts={}", fonts.len()));
    let failed =
        |what: String, why| Answer::text(BAD_GATEWAY, format!("{what} download failed: {why}\n"));
    let script = around.media().download(url, LARGEST_SCRIPT);
    let script = script.map_err(|why| failed("subtitle".to_owned(), why))?;
    let mut given = Vec::new();
    for (index, font) in fonts.iter().enumerate() {
        let data = around.media().download(font, LARGEST_FONT);
        let data = data.map_err(|why| failed(format!("font {}", index + 1), why))?;
        given.push((file_name(font), data));
    }
    let format = format_of(url);
    let drawn = around.draw_subtitles(Some(Subtitles {
        format,
        script: decoded(&script),
        fonts: given,
    }))?;
    let answer = match drawn {
        None => no_page(),
        Some(drawn) if drawn.hresult == NO_FILM => Answer::conflict(NO_PIPELINE),
        Some(Drawn { hresult, .. }) if hresult < 0 => {
            let why = format!("subtitle overlay load failed hr=0x{hresult:08X}\n");
            Answer::text(FAILED, why)
        }
        Some(drawn) => Answer::ok(format!("Loaded: fonts={}\n{}", fonts.len(), drawn.report)),
    };
    around.log(&format!(
        "Debug suboverlay: load format={format} bytes={} result={}",
        script.len(),
        answer.code()
    ));
    Ok(answer)
}

/// By the end of the address's path.
fn format_of(url: &str) -> u32 {
    let path = path(url).unwrap_or_default().to_ascii_lowercase();
    if path.ends_with(".srt") {
        1
    } else if path.ends_with(".vtt") {
        2
    } else {
        0
    }
}

/// Only a label for whoever draws with the font.
fn file_name(url: &str) -> String {
    let name = path(url).unwrap_or_default().rsplit('/').next();
    unescaped(name.unwrap_or_default())
}

/// UTF-8, or what the mark at its beginning says. Without the mark.
fn decoded(text: &[u8]) -> String {
    let units = |text: &[u8], read: fn([u8; 2]) -> u16| {
        let (pairs, odd) = text.as_chunks();
        let units: Vec<u16> = pairs.iter().map(|pair| read(*pair)).collect();
        let end = if odd.is_empty() { "" } else { "\u{FFFD}" };
        String::from_utf16_lossy(&units) + end
    };
    match text {
        [0xEF, 0xBB, 0xBF, text @ ..] => String::from_utf8_lossy(text).into_owned(),
        [0xFF, 0xFE, text @ ..] => units(text, u16::from_le_bytes),
        [0xFE, 0xFF, text @ ..] => units(text, u16::from_be_bytes),
        text => String::from_utf8_lossy(text).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_says_the_format_and_a_fonts_name() {
        for (url, format) in [
            ("http://a.test/x.SRT?name=y.vtt", 1),
            ("http://a.test/x.vtt", 2),
            ("http://a.test/x.ass", 0),
            ("http://a.test", 0),
        ] {
            assert_eq!(format_of(url), format, "{url}");
        }
        assert_eq!(
            file_name("http://a.test/f/One%20Two.ttf?x=/z"),
            "One Two.ttf"
        );
        assert_eq!(file_name("http://a.test"), "");
    }

    #[test]
    fn a_text_is_read_by_its_mark() {
        assert_eq!(decoded("\u{FEFF}é".as_bytes()), "é");
        assert_eq!(decoded("é".as_bytes()), "é");
        assert_eq!(decoded(&[0xFF, 0xFE, 0xE9, 0]), "é");
        assert_eq!(decoded(&[0xFE, 0xFF, 0, 0xE9]), "é");
        assert_eq!(decoded(b"a\xFFb"), "a\u{FFFD}b");
        assert_eq!(decoded(&[0xFF, 0xFE, 0x61, 0, 0x62]), "a\u{FFFD}");
        assert_eq!(decoded(b""), "");
    }
}
