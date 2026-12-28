//! What FFmpeg, FFmpegInteropX and its rav1g provider say in lines of their own. In a debug build all of it comes here, from the
//! decoders' threads: Bale's own diagnostics go on to the app's log, and the statistics read a few of them. Nothing else goes
//! anywhere, since FFmpeg names addresses in its lines.

use std::sync::{Mutex, MutexGuard, PoisonError};

use bale_core::av1_decoder::parse_log;
use bale_core::dotnet::format_fixed;

const DELIVERY: &str = "Bale rav1g: delivery ";
const DESTROYED: &str = "Bale rav1g: destroyed (";
const DECODE_AHEAD: &str = "Bale decode-ahead timing:";

/// Fixed words of Bale's own patches. The line about the decoder's surfaces has no "Bale " before it.
const SAFE: [&str; 2] = ["Bale ", "D3D11 decoder pool: "];

/// What the lines said of the films so far.
#[derive(Debug, Default)]
pub struct DecoderLog(Mutex<Heard>);

#[derive(Debug, Default)]
struct Heard {
    /// rav1g.dll's one line per process.
    loaded: Option<String>,
    rav1g: Rav1gSaid,
    decoder: DecoderCounts,
}

/// Of the film that rav1g decodes, or was to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rav1gSaid {
    /// Why FFmpegInteropX decodes it without rav1g. The first reason is the cause.
    pub fallback: Option<String>,
    /// What broke it. The first one here too.
    pub failed: Option<String>,
    pub output: Option<String>,
}

/// Of the film that plays. What no line said stays unknown, and is never 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DecoderCounts {
    /// Frames, and the seconds they took. Each line is about 240 frames, but the last one is about fewer: its rate alone isn't
    /// the film's.
    measured: Option<(f64, f64)>,
    /// A rate whose line doesn't say of how many frames.
    rate: Option<f64>,
    discarded: Option<u64>,
    starved: Option<u64>,
}

impl DecoderLog {
    pub const fn new() -> Self {
        Self(Mutex::new(Heard {
            loaded: None,
            rav1g: Rav1gSaid {
                fallback: None,
                failed: None,
                output: None,
            },
            decoder: DecoderCounts {
                measured: None,
                rate: None,
                discarded: None,
                starved: None,
            },
        }))
    }

    fn heard(&self) -> MutexGuard<'_, Heard> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a line in, and gives what the app's log may have of it. From any thread.
    pub fn hears(&self, line: &str) -> Option<String> {
        if !SAFE.iter().any(|start| line.starts_with(start)) {
            return None;
        }
        let mut heard = self.heard();
        heard.note_rav1g(line);
        heard.decoder.note(line);
        drop(heard);
        Some(format!("ffmpeg: {}", line.trim_end_matches(['\r', '\n'])))
    }

    /// Another film is about to open.
    pub fn film_comes(&self) {
        self.heard().decoder = DecoderCounts::default();
    }

    /// rav1g is to decode it.
    pub fn rav1g_comes(&self) {
        self.heard().rav1g = Rav1gSaid::default();
    }

    pub fn loaded(&self) -> Option<String> {
        self.heard().loaded.clone()
    }

    pub fn rav1g(&self) -> Rav1gSaid {
        self.heard().rav1g.clone()
    }

    pub fn counts(&self) -> DecoderCounts {
        self.heard().decoder
    }
}

impl Heard {
    fn note_rav1g(&mut self, line: &str) {
        let Some(event) = parse_log(line) else {
            return;
        };
        let detail = Some(event.detail);
        match event.kind.as_str() {
            "loaded" => self.loaded = detail,
            "fallback" => self.rav1g.fallback = self.rav1g.fallback.take().or(detail),
            "failed" => self.rav1g.failed = self.rav1g.failed.take().or(detail),
            "output" => self.rav1g.output = detail,
            _ => {}
        }
    }
}

impl Rav1gSaid {
    /// What kept rav1g from the film.
    pub fn trouble(self) -> Option<String> {
        self.failed.or(self.fallback)
    }
}

impl DecoderCounts {
    fn note(&mut self, line: &str) {
        if line.starts_with(DELIVERY)
            && let Some(rate) = number(line, "rate=")
        {
            match counter(line, "samples=") {
                Some(samples) if samples > 0 && rate > 0.0 => {
                    let samples = samples as f64;
                    let (all, seconds) = self.measured.unwrap_or_default();
                    let measured = (all + samples, seconds + samples / rate);
                    self.measured = Some(measured);
                    self.rate = Some(measured.0 / measured.1);
                }
                _ => self.rate = Some(rate),
            }
        }
        if line.starts_with(DESTROYED) {
            self.discarded = counter(line, "discarded=").or(self.discarded);
        }
        if line.starts_with(DECODE_AHEAD) {
            self.starved = counter(line, "starved=").or(self.starved);
        }
    }

    /// Against the film's own rate.
    pub fn rate_text(&self, frames_per_second: Option<f64>) -> String {
        let rate = self.rate.map(|rate| format_fixed(rate, 1));
        let of_film = frames_per_second.filter(|rate| *rate > 0.0 && rate.is_finite());
        let of_film = of_film.map(|rate| {
            let text = format_fixed(rate, 3);
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        });
        let rate = rate.unwrap_or_else(|| "unavailable".to_owned());
        format!("{rate} / {} fps", of_film.as_deref().unwrap_or("?"))
    }

    pub fn discarded_text(&self) -> String {
        // Only a decoder that closes says it.
        (self.discarded).map_or_else(
            || "unavailable (on decoder close)".to_owned(),
            |frames| frames.to_string(),
        )
    }

    pub fn starved_text(&self) -> String {
        (self.starved).map_or_else(|| "unavailable".to_owned(), |times| times.to_string())
    }

    /// The log's line about how smoothly a film played, with the decoder's part between its two others.
    pub fn smoothness_line(
        &self,
        begins: &str,
        ends: &str,
        frames_per_second: Option<f64>,
    ) -> String {
        format!(
            "{begins}; Decode rate: {}; Decoder discarded: {}; Starved: {}; {ends}",
            self.rate_text(frames_per_second),
            self.discarded_text(),
            self.starved_text()
        )
    }
}

/// The digits and points behind `key`, which begins a word. None: something else is among them.
fn figure<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let at = line.find(key)?;
    if at > 0 && !matches!(line.as_bytes()[at - 1], b' ' | b'(') {
        return None;
    }
    let rest = &line[at + key.len()..];
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.');
    let (figure, after) = rest.split_at(end.unwrap_or(rest.len()));
    let ends = after.is_empty() || after.starts_with([' ', ')', '/', '\r', '\n']);
    ends.then_some(figure)
}

fn number(line: &str, key: &str) -> Option<f64> {
    let number: f64 = figure(line, key)?.parse().ok()?;
    number.is_finite().then_some(number)
}

fn counter(line: &str, key: &str) -> Option<u64> {
    figure(line, key)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(lines: &[&str]) -> DecoderLog {
        let log = DecoderLog::new();
        for line in lines {
            log.hears(line);
        }
        log
    }

    #[test]
    fn only_bales_own_lines_reach_the_log() {
        let log = DecoderLog::new();
        for line in [
            "",
            "Bale",
            "BaleD3D11 upload",
            "bale D3D11 upload",
            "BALE D3D11 upload",
            " Bale D3D11 upload",
            "\nBale D3D11 upload",
            "[ffmpeg] Bale D3D11 upload",
            "Opening private media input",
            "HTTP request headers",
            "D3D11 decoder pool",
            " D3D11 decoder pool: 8 surfaces",
        ] {
            assert_eq!(log.hears(line), None, "{line}");
        }
        for (line, logged) in [
            ("Bale D3D11 upload active.", "Bale D3D11 upload active."),
            (
                "Bale D3D11 upload Map failed (hr=0x80070057).\n",
                "Bale D3D11 upload Map failed (hr=0x80070057).",
            ),
            (
                "Bale D3D11 upload Processed index=1.\r\n\r\n",
                "Bale D3D11 upload Processed index=1.",
            ),
            (
                "Bale compressed colour info: transfer=16 primaries=9 matrix=9 range=1 hdr=1\n",
                "Bale compressed colour info: transfer=16 primaries=9 matrix=9 range=1 hdr=1",
            ),
            ("Bale diagnostic \n", "Bale diagnostic "),
            (
                "D3D11 decoder pool: 8 surfaces 3840x2176 (stream buffer 5, FFmpeg default 20)\n",
                "D3D11 decoder pool: 8 surfaces 3840x2176 (stream buffer 5, FFmpeg default 20)",
            ),
        ] {
            let expected = format!("ffmpeg: {logged}");
            assert_eq!(log.hears(line), Some(expected), "{line}");
        }
    }

    #[test]
    fn each_film_has_its_own_counts() {
        let log = DecoderLog::new();
        let rate = |of_film| log.counts().rate_text(Some(of_film));
        assert_eq!(rate(60.0), "unavailable / 60 fps");
        log.hears("Bale rav1g: delivery samples=90 rate=45.10/s latency avg=3.0 max=6.0 ms");
        log.hears("Bale decode-ahead timing: read=1.2 decode=3.4 starved=6\n");
        assert_eq!(rate(60.0), "45.1 / 60 fps");
        let discarded = log.counts().discarded_text();
        assert_eq!(discarded, "unavailable (on decoder close)");
        assert_eq!(log.counts().starved_text(), "6");
        log.hears("Bale rav1g: destroyed (frames=90 discarded=7 images created=8 peak in use=8)");
        assert_eq!(log.counts().discarded_text(), "7");
        log.hears("Bale rav1g: delivery samples=12 rate=24.00/s");
        // By their frames: 102 over 90/45.1 + 12/24 seconds.
        assert_eq!(rate(23.976), "40.9 / 23.976 fps");
        assert_eq!(log.counts().discarded_text(), "7");
        log.film_comes();
        assert_eq!(log.counts(), DecoderCounts::default());
        assert_eq!(log.counts().starved_text(), "unavailable");
    }

    #[test]
    fn the_last_few_frames_dont_stand_for_the_film() {
        let log = heard(&[
            "Bale rav1g: delivery samples=240 rate=60.00/s",
            "Bale rav1g: delivery samples=240 rate=60.00/s",
            "Bale rav1g: delivery samples=117 rate=34.61/s",
        ]);
        // 597 frames over 8 s and 3.38 s, not the last line's 34.6.
        assert_eq!(log.counts().rate_text(Some(60.0)), "52.5 / 60 fps");
        for unknown in [None, Some(0.0), Some(f64::NAN)] {
            assert_eq!(log.counts().rate_text(unknown), "52.5 / ? fps");
        }
        let bare = heard(&["Bale rav1g: delivery rate=30/s"]);
        assert_eq!(bare.counts().rate_text(Some(24.0)), "30.0 / 24 fps");
    }

    #[test]
    fn what_cant_be_read_stays_unknown() {
        for line in [
            "untrusted rate=123 discarded=7 starved=2",
            "Bale rav1g: delivery rate=NaN/s",
            "Bale rav1g: delivery rate=-3/s",
            "Bale rav1g: delivery rate=3evil/s",
            "Bale rav1g: delivery bitrate=300/s",
            "Bale rav1g: destroyed (discarded=-5)",
            "Bale decode-ahead timing: starved=18446744073709551616",
        ] {
            assert_eq!(heard(&[line]).counts(), DecoderCounts::default(), "{line}");
        }
    }

    #[test]
    fn the_first_reason_stays_and_the_library_loads_once() {
        let log = heard(&[
            "Bale rav1g: loaded rav1g 0.4.0-alpha.1 (interface 1)\n",
            "Bale rav1g: active 1920x1080 bits=10 slots=3 parse=1 threads=2 device=120.0 MiB",
            "Bale rav1g: output 1920x1080 P010 direct hdr=0",
            "Bale rav1g: stream failed (decode, hr=0x80042B23)",
            "Bale rav1g: stream failed (drain, hr=0x80042B24)",
            "Bale tone map: request ignored",
        ]);
        let loaded = Some("loaded rav1g 0.4.0-alpha.1 (interface 1)".to_owned());
        assert_eq!(log.loaded(), loaded);
        let said = log.rav1g();
        assert_eq!(
            said.output.as_deref(),
            Some("output 1920x1080 P010 direct hdr=0")
        );
        let first = "stream failed (decode, hr=0x80042B23)";
        assert_eq!(said.failed.as_deref(), Some(first));
        assert_eq!(said.fallback, None);
        assert_eq!(said.trouble().as_deref(), Some(first));

        log.rav1g_comes();
        assert_eq!(log.rav1g().trouble(), None);
        assert_eq!(log.loaded(), loaded);
        log.hears("Bale rav1g: fallback to dav1d (device)");
        log.hears("Bale rav1g: fallback to dav1d (again)");
        let trouble = log.rav1g().trouble();
        assert_eq!(trouble.as_deref(), Some("fallback to dav1d (device)"));
    }

    #[test]
    fn a_films_end_has_one_line() {
        let log = heard(&["Bale decode-ahead timing: starved=2"]);
        assert_eq!(
            log.counts()
                .smoothness_line("player: smoothness", "Playback time: 1.0 s", Some(24.0)),
            "player: smoothness; Decode rate: unavailable / 24 fps; Decoder discarded: unavailable (on decoder close); Starved: 2; Playback time: 1.0 s"
        );
    }
}
