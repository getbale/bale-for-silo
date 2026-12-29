//! `audio-out-test`: bale_gpu's exclusive output plays a tone and says what the device did, or tries the ways to open one without
//! playing (docs/audio-passthrough.md, "Exclusive output").

pub mod abi;
mod report;
mod tone;

use self::tone::Feeder;
use super::Around;
use super::answer::Answer;
use super::request::{Query, Request, whole};
use super::sound::{Opened, Output};
use super::stage_probes::NoGpu;

const USAGE: &str = "usage: GET /audio-out-test?seconds=1..30&tone=20..20000&channels=2|6|8 (defaults: 5 s, 440 Hz, 8), or GET \
                     /audio-out-test?variants=1; either with uisounds=off\n";
const RING_MS: u32 = 500;
const SYNCS_PER_SECOND: i64 = 10;
/// Between two looks at the ring.
const PAUSE_MS: u64 = 5;
/// The state of the interface's sounds in a program that has none.
const NO_SOUNDS: &str = "Off";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Options {
    seconds: u32,
    /// The tone's.
    hz: u32,
    channels: u32,
    tries_variants: bool,
    without_ui_sounds: bool,
}

impl Options {
    fn read(query: &Query) -> Option<Self> {
        let without_ui_sounds = match query.get("uisounds") {
            None => false,
            Some("off") => true,
            Some(_) => return None,
        };
        let tries_variants = match query.get("variants") {
            None => false,
            Some("1") => true,
            Some(_) => return None,
        };
        let keys: &[&str] = if tries_variants {
            &["variants", "uisounds"]
        } else {
            &["seconds", "tone", "channels", "uisounds"]
        };
        let number = |key, default: &str, least, most| {
            let text = query.get(key).unwrap_or(default);
            let number = whole::<u32>(text).filter(|_| text.len() <= 5);
            number.filter(|number| (least..=most).contains(number))
        };
        let channels = match query.get("channels").unwrap_or("8") {
            "2" => 2,
            "6" => 6,
            "8" => 8,
            _ => return None,
        };
        query.has_only(keys).then_some(())?;
        Some(Self {
            seconds: number("seconds", "5", 1, 30)?,
            hz: number("tone", "440", 20, 20_000)?,
            channels,
            tries_variants,
            without_ui_sounds,
        })
    }
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    let Some(options) = Options::read(&request.query) else {
        return Answer::bad(USAGE);
    };
    let Some(_probing) = around.media().probes().begin() else {
        return Answer::conflict("a probe is already running\n");
    };
    match around.screen(false) {
        Err(refused) => return refused,
        // An exclusive output would take the sound away from the film.
        Ok(screen) if screen.player.is_some() => {
            return Answer::conflict("leave the player first: playback holds the audio endpoint\n");
        }
        Ok(_) => {}
    }
    let sound = around.media().sound();
    let off = options.without_ui_sounds.then_some(NO_SOUNDS);
    let sounds = match sound.ui_sounds(off) {
        Ok(sounds) => sounds,
        Err(refused) => return refused,
    };
    let is_switched_off = off.is_some() && sounds.is_some();
    let ui_sounds = report::ui_sounds(sounds.as_deref(), is_switched_off);
    let (kind, text) = if options.tries_variants {
        (" variants", variants(around))
    } else {
        ("", play_tone(&options, around))
    };
    if is_switched_off {
        // The report is worth more than what became of this.
        _ = sound.ui_sounds(sounds.as_deref());
    }
    let summary = report::summary_of(&text);
    around.log(&format!("Debug audio-out-test{kind}: {summary}"));
    Answer::ok(ui_sounds + &text)
}

fn variants(around: &impl Around) -> String {
    // Something of Windows' may end the program without an error, so the log says first what is called.
    around.log("Debug audio-out-test: before bale_audio_out_init_variants");
    let report = around.media().sound().output_variants();
    report.unwrap_or_else(|why| {
        let why = why.exception();
        format!("Audio Initialize variants: FAILS ({why})\nSummary: not run (exception)\n")
    })
}

fn play_tone(options: &Options, around: &impl Around) -> String {
    let mut text = report::header(options);
    around.log("Debug audio-out-test: before bale_audio_out_create");
    let format = tone::format(options.channels);
    let opened = around.media().sound().open_output(&format, RING_MS);
    let Opened {
        hr,
        id,
        info,
        output,
    } = match opened {
        Ok(opened) => opened,
        Err(why) => return text + &fails(why),
    };
    text += &report::open(hr, id, &info);
    let Some(output) = output else {
        let (code, step) = (report::hr(hr), report::step(info.step));
        return text + &report::not_played(&format!("{code} at {step}"));
    };
    text += &play(&*output, options, around);
    around.log("Debug audio-out-test: before bale_audio_out_destroy");
    text + &format!("Destroy: {}\n", report::hr(output.close()))
}

fn fails(why: NoGpu) -> String {
    let why = why.exception();
    format!("Audio output test: FAILS ({why})\n") + &report::not_played("exception")
}

fn play(output: &dyn Output, options: &Options, around: &impl Around) -> String {
    let mut feeder = Feeder::new(options.hz, options.channels);
    // The ring is full before the start, as a player's would be.
    let frames = feeder.feed(|bytes, pts| output.write(bytes, pts));
    let ms = frames * 1000 / u64::from(tone::SAMPLE_RATE);
    let mut text = format!("Prefill: {frames} frames ({ms} ms) queued before start\n");
    let (start, second) = output.clock();
    let started = output.start();
    text += &format!("Start: {}\n", report::hr(started));
    if started < 0 {
        return text + &report::not_played(&format!("{} at start", report::hr(started)));
    }
    let position = |count: i64| count * 10_000_000 / second;
    let (mut next_sync, mut next_second) = (0, second);
    let mut failed_syncs = (0, 0);
    let mut first = None;
    loop {
        let now = output.clock().0;
        let elapsed = now - start;
        if elapsed >= i64::from(options.seconds) * second {
            break;
        }
        feeder.feed(|bytes, pts| output.write(bytes, pts));
        if feeder.is_closed {
            let ms = elapsed * 1000 / second;
            text += &format!("Write: closed after {ms} ms (device lost or failed)\n");
            break;
        }
        if elapsed >= next_sync {
            // The video would run by the wall's clock from the start on.
            let synced = output.sync(position(elapsed), now);
            if synced < 0 {
                failed_syncs = (failed_syncs.0 + 1, synced);
            }
            next_sync += second / SYNCS_PER_SECOND;
        }
        if elapsed >= next_second {
            let stats = output.stats().unwrap_or_default();
            first = first.or((stats.device_qpc_100ns > 0).then_some(stats));
            text += &report::second(elapsed as f64 / second as f64, &stats);
            next_second += second;
        }
        around.sleep(PAUSE_MS);
    }
    let last = output.stats().unwrap_or_default();
    let wall = position(output.clock().0 - start);
    let drift = first.and_then(|first| report::drift(&first, &last));
    if let (count @ 1.., code) = failed_syncs {
        let code = report::hr(code);
        text += &format!("Sync: {count} calls failed, last {code}\n");
    }
    text += &format!("Pause: {}\n", report::hr(output.pause()));
    text += &report::result(&last, drift, wall, feeder.frames, feeder.full_answers);
    text + &report::summary(&last, drift)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(query: &str) -> Option<Options> {
        let request = Request::read(&format!("GET /audio-out-test?{query} HTTP/1.1"));
        Options::read(&request.unwrap().query)
    }

    #[test]
    fn the_options_have_ranges() {
        for (query, expected) in [
            ("", (5, 440, 8)),
            ("seconds=1", (1, 440, 8)),
            ("seconds=30&tone=20000&channels=2", (30, 20_000, 2)),
            ("tone=20&channels=6", (5, 20, 6)),
        ] {
            let options = read(query).unwrap();
            let found = (options.seconds, options.hz, options.channels);
            assert_eq!(found, expected);
            assert!(!options.without_ui_sounds && !options.tries_variants);
            let quiet = read(&format!("{query}&uisounds=off")).unwrap();
            assert!(quiet.without_ui_sounds);
        }
        for query in [
            "seconds=0",
            "seconds=31",
            "seconds=-1",
            "seconds=5.0",
            "seconds=%205",
            "tone=19",
            "tone=20001",
            "tone=000440",
            "tone=",
            "freq=440",
            "channels=4",
            "channels=1",
            "channels=08",
            "uisounds=on",
            "uisounds=",
            "variants=0",
            "variants=yes",
            "variants=",
        ] {
            assert_eq!(read(query), None, "{query}");
        }
    }

    #[test]
    fn the_variants_stand_alone() {
        assert!(read("variants=1").unwrap().tries_variants);
        let quiet = read("variants=1&uisounds=off").unwrap();
        assert!(quiet.tries_variants && quiet.without_ui_sounds);
        assert_eq!(read("variants=1&seconds=5"), None);
        assert_eq!(read("variants=1&channels=2"), None);
    }
}
