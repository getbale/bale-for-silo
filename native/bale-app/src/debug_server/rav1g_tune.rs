//! `rav1g-tune`: FFmpegInteropX's settings for rav1g, for the next films that it decodes. The rav1g project's scripts send these
//! words and read the answers, so both are fixed.
//!
//! - `inflight`: how many units its feeder keeps under way.
//! - `perf`: its times in the log, for a while of frames or for each one.
//! - `parse`: how many frames it takes apart at once.
//! - `outtex`: how many textures the player's side may have. 0: as many as it likes.
//! - `images`: how many pictures rav1g itself may.
//! - `display`: off has bale_gpu's stage make the picture that the display gets, and not rav1g's last pass.
//! - `flush`: off empties the decoder only after a seek.

use super::Around;
use super::answer::Answer;
use super::ffmpeg_tune::{number, on_off, switch};
use super::request::Request;

const GET_USAGE: &str = "usage: GET /rav1g-tune or POST /rav1g-tune?inflight={1-8|default}&perf={on|off|default}&parse={1|2|default}&outtex={0-64|default}&images={0-16|default}&display={on|off|default}&flush={on|off|default}\n";
const VALUES: &str = "inflight=1-8, perf=on|frames|off, parse=1|2, outtex=0-64, images=0-16, display=on|off, flush=on|off (each also default)\n";
const KEYS: &[&str] = &[
    "inflight", "perf", "parse", "outtex", "images", "display", "flush",
];

/// None: as FFmpegInteropX has it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rav1gTune {
    inflight: Option<u32>,
    /// 2: for each frame.
    perf: Option<u32>,
    parse: Option<u32>,
    output_textures: Option<u32>,
    output_images: Option<u32>,
    display: Option<bool>,
    flush: Option<bool>,
}

impl Rav1gTune {
    /// None: there is no such key, or it doesn't take this.
    fn set(&mut self, key: &str, value: &str) -> Option<()> {
        match key {
            "inflight" => self.inflight = number(value, 1..=8)?,
            "perf" if value == "frames" => self.perf = Some(2),
            "perf" => self.perf = switch(value)?.map(u32::from),
            // Without zeros before it.
            "parse" if value.len() == 1 || value == "default" => self.parse = number(value, 1..=2)?,
            "outtex" => self.output_textures = number(value, 0..=64)?,
            "images" => self.output_images = number(value, 0..=16)?,
            "display" => self.display = switch(value)?,
            "flush" => self.flush = switch(value)?,
            _ => return None,
        }
        Some(())
    }

    /// rav1g makes the picture for the display itself.
    pub fn has_display_output(&self) -> bool {
        self.display != Some(false)
    }

    /// As FFmpegInteropX's options, but for those that nobody set.
    pub fn options(&self) -> Vec<(String, String)> {
        let options = [
            ("bale_gpu_decode_inflight", self.inflight),
            ("bale_rav1g_perf", self.perf),
            ("bale_rav1g_parse", self.parse),
            ("bale_gpu_output_textures", self.output_textures),
            ("bale_gpu_output_images", self.output_images),
            ("bale_rav1g_display", self.display.map(u32::from)),
            ("bale_rav1g_flush", self.flush.map(u32::from)),
        ];
        let set = options.into_iter().filter_map(|(option, value)| {
            let value = value?;
            Some((option.to_owned(), value.to_string()))
        });
        set.collect()
    }

    fn describe(&self) -> String {
        let default = || "default".to_owned();
        let number = |value: Option<u32>| value.map_or_else(default, |value| value.to_string());
        let switch = |value: Option<bool>| value.map_or("default", on_off);
        let perf = match self.perf {
            None => "default",
            Some(2) => "frames",
            Some(perf) => on_off(perf == 1),
        };
        format!(
            "rav1g-tune inflight={} perf={perf} parse={} outtex={} images={} display={} flush={}",
            number(self.inflight),
            number(self.parse),
            number(self.output_textures),
            number(self.output_images),
            switch(self.display),
            switch(self.flush)
        )
    }
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    let films = around.media().film_switches();
    let described = || films.read(|set| set.rav1g.describe());
    if request.method == "GET" {
        if !query.is_empty() {
            return Answer::bad(GET_USAGE);
        }
        return Answer::ok(described() + "\n");
    }
    if query.is_empty() || !query.has_only(KEYS) {
        return Answer::bad(format!("keys: {VALUES}"));
    }
    // One after the other: what stands before a slip is set.
    for (key, value) in query.pairs() {
        let set = films.change(|set| set.rav1g.set(key, value).ok_or(()));
        if set.is_err() {
            return Answer::bad(format!("bad value for {key}; {VALUES}"));
        }
    }
    let described = described();
    around.log(&format!(
        "Debug {described}; applies to the next rav1g playback attempt"
    ));
    Answer::ok(described + "\n")
}
