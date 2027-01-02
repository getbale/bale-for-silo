//! Which renderer the next script gets, and what ass-rs has done so far: for the debug server, in the whole process. No text, no
//! font's name and no address is ever kept here.

use std::fmt::Write as _;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ass_renderer::cache::CacheUsage;

use super::fonts::Found;

/// What can draw a script.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    #[default]
    Libass,
    AssRs,
}

impl Renderer {
    const fn name(self) -> &'static str {
        match self {
            Renderer::Libass => "libass",
            Renderer::AssRs => "ass-rs",
        }
    }
}

/// Why libass took a script over from ass-rs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    ParsePanic,
    StartError,
    StartPanic,
    RenderError,
    RenderPanic,
}

impl Why {
    const ALL: [Why; 5] = [
        Why::ParsePanic,
        Why::StartError,
        Why::StartPanic,
        Why::RenderError,
        Why::RenderPanic,
    ];

    const fn name(self) -> &'static str {
        match self {
            Why::ParsePanic => "parse-panic",
            Why::StartError => "start-error",
            Why::StartPanic => "start-panic",
            Why::RenderError => "render-error",
            Why::RenderPanic => "render-panic",
        }
    }
}

/// What is counted.
#[derive(Debug, Default)]
pub struct Counts {
    next: Renderer,
    /// What the last script was loaded with, or taken over by. `None`: there was none yet.
    in_use: Option<Renderer>,
    took_over: [u32; Why::ALL.len()],
    last_why: Option<Why>,
    fonts: Option<Found>,
    /// The film's and the server's fonts: files, and their bytes together.
    given: (usize, usize),
    /// What ass-rs's caches hold now.
    kept: CacheUsage,
    /// Since the last script that ass-rs loaded.
    renders: Renders,
}

#[derive(Debug, Default)]
struct Renders {
    count: u32,
    total: Duration,
    longest: Duration,
    /// The most bytes that all caches had together.
    most_kept: usize,
    changed: u32,
    rgba_left_out: u32,
}

impl Counts {
    const fn new() -> Self {
        Counts {
            next: Renderer::Libass,
            in_use: None,
            took_over: [0; Why::ALL.len()],
            last_why: None,
            fonts: None,
            given: (0, 0),
            kept: CacheUsage { masks: 0, fonts: 0 },
            renders: Renders {
                count: 0,
                total: Duration::ZERO,
                longest: Duration::ZERO,
                most_kept: 0,
                changed: 0,
                rgba_left_out: 0,
            },
        }
    }

    /// From the next script on.
    pub fn choose(&mut self, renderer: Renderer) {
        self.next = renderer;
    }

    pub fn next(&self) -> Renderer {
        self.next
    }

    /// A script was loaded.
    pub fn loaded(&mut self, renderer: Renderer) {
        self.in_use = Some(renderer);
        if renderer == Renderer::AssRs {
            self.renders = Renders::default();
        }
    }

    /// libass has the script now.
    pub fn taken_over(&mut self, why: Why) {
        self.in_use = Some(Renderer::Libass);
        self.took_over[why as usize] += 1;
        self.last_why = Some(why);
    }

    pub fn fonts_found(&mut self, found: Found) {
        self.fonts = Some(found);
    }

    pub fn fonts_given(&mut self, bytes: usize) {
        self.given.0 += 1;
        self.given.1 += bytes;
    }

    /// The film's fonts are gone with its overlay.
    pub fn no_fonts_given(&mut self) {
        self.given = (0, 0);
    }

    /// ass-rs has drawn a picture, which was another than the last one or not.
    pub fn rendered(&mut self, took: Duration, is_changed: bool) {
        let renders = &mut self.renders;
        renders.count += 1;
        renders.total += took;
        renders.longest = renders.longest.max(took);
        renders.changed += u32::from(is_changed);
    }

    /// What ass-rs's caches hold after a picture, or nothing once its renderer is gone.
    pub fn kept(&mut self, usage: CacheUsage) {
        self.kept = usage;
        self.renders.most_kept = self.renders.most_kept.max(usage.total());
    }

    /// Masks with colours of their own in a new picture, which the overlay doesn't draw.
    pub fn left_out(&mut self, rgba_masks: usize) {
        self.renders.rgba_left_out += u32::try_from(rgba_masks).unwrap_or(u32::MAX);
    }

    /// All of it in lines, for `suboverlay stats`.
    pub fn report(&self) -> String {
        let mut text = String::new();
        let in_use = self.in_use.map_or("none yet", Renderer::name);
        let next = self.next.name();
        let _ = writeln!(text, "renderer: {in_use}, the next load: {next}");
        let _ = write!(
            text,
            "ass-rs fell back to libass: {}",
            self.took_over.iter().sum::<u32>()
        );
        for why in Why::ALL {
            let times = self.took_over[why as usize];
            if times > 0 {
                let _ = write!(text, " {}={times}", why.name());
            }
        }
        if let Some(why) = self.last_why {
            let _ = write!(text, " last={}", why.name());
        }
        text.push('\n');
        let _ = match self.fonts {
            None => writeln!(text, "ass-rs fonts: not looked for yet"),
            Some(found) => writeln!(
                text,
                "ass-rs fonts: {} {}, files by path={} by stream={}, in {}",
                found.faces,
                found.way.name(),
                found.paths,
                found.streams,
                milliseconds(found.took)
            ),
        };
        let (files, bytes) = self.given;
        let _ = writeln!(text, "given fonts: {files}, {} KiB", bytes / 1024);
        let renders = &self.renders;
        let average = renders.total.checked_div(renders.count).unwrap_or_default();
        let _ = writeln!(
            text,
            "ass-rs renders: {} changed={} average={} longest={}, RGBA masks left out={}",
            renders.count,
            renders.changed,
            milliseconds(average),
            milliseconds(renders.longest),
            renders.rgba_left_out
        );
        let _ = writeln!(
            text,
            "ass-rs caches: masks={} fonts={} together={}, at most {}",
            mebibytes(self.kept.masks),
            mebibytes(self.kept.fonts),
            mebibytes(self.kept.total()),
            mebibytes(renders.most_kept)
        );
        text
    }
}

/// A line for the report: whether ass-rs draws with AVX2 here. It can't be asked, so this looks for what its crate pulp looks
/// for (`pulp::x86::V3`), and names what the processor, or the console's system in front of it, doesn't have.
pub fn avx2_line() -> String {
    macro_rules! missing {
        ($($name:tt)*) => { [$((!std::is_x86_feature_detected!($name)).then_some($name)),*] };
    }
    let missing = missing!("sse" "sse2" "fxsr" "sse3" "ssse3" "sse4.1" "sse4.2" "popcnt" "avx" "avx2" "bmi1" "bmi2" "fma" "lzcnt");
    let missing: Vec<&str> = missing.into_iter().flatten().collect();
    if missing.is_empty() {
        "ass-rs avx2: yes\n".into()
    } else {
        format!("ass-rs avx2: no, missing {}\n", missing.join(" "))
    }
}

fn milliseconds(time: Duration) -> String {
    format!("{:.2} ms", time.as_secs_f64() * 1000.0)
}

fn mebibytes(bytes: usize) -> String {
    format!("{:.1} MiB", bytes as f64 / f64::from(1 << 20))
}

static COUNTS: Mutex<Counts> = Mutex::new(Counts::new());

/// The process's counts.
pub fn counts() -> MutexGuard<'static, Counts> {
    COUNTS.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subs::ass_rs::fonts::Way;

    fn ms(time: u64) -> Duration {
        Duration::from_millis(time)
    }

    #[test]
    fn nothing_was_drawn_yet() {
        assert_eq!(
            Counts::new().report(),
            "renderer: none yet, the next load: libass
ass-rs fell back to libass: 0
ass-rs fonts: not looked for yet
given fonts: 0, 0 KiB
ass-rs renders: 0 changed=0 average=0.00 ms longest=0.00 ms, RGBA masks left out=0
ass-rs caches: masks=0.0 MiB fonts=0.0 MiB together=0.0 MiB, at most 0.0 MiB
"
        );
    }

    #[test]
    fn everything_is_in_the_report() {
        let mut counts = Counts::new();
        counts.choose(Renderer::AssRs);
        counts.loaded(Renderer::AssRs);
        counts.fonts_given(2048);
        counts.fonts_found(Found {
            way: Way::DirectWrite,
            faces: 5,
            paths: 1,
            streams: 2,
            took: ms(40),
        });
        counts.rendered(ms(30), true);
        counts.rendered(ms(10), false);
        counts.left_out(3);
        for (masks, fonts) in [(6 << 20, 4 << 20), (1 << 19, 3 << 20)] {
            counts.kept(CacheUsage { masks, fonts });
        }
        assert_eq!(
            counts.report(),
            "renderer: ass-rs, the next load: ass-rs
ass-rs fell back to libass: 0
ass-rs fonts: 5 through DirectWrite, files by path=1 by stream=2, in 40.00 ms
given fonts: 1, 2 KiB
ass-rs renders: 2 changed=1 average=20.00 ms longest=30.00 ms, RGBA masks left out=3
ass-rs caches: masks=0.5 MiB fonts=3.0 MiB together=3.5 MiB, at most 10.0 MiB
"
        );
    }

    #[test]
    fn why_libass_took_over_is_kept_and_the_renders_are_the_last_scripts() {
        let mut counts = Counts::new();
        counts.loaded(Renderer::AssRs);
        counts.rendered(ms(1), true);
        counts.taken_over(Why::RenderPanic);
        counts.taken_over(Why::ParsePanic);
        counts.taken_over(Why::ParsePanic);
        let report = counts.report();
        let line = "fell back to libass: 3 parse-panic=2 render-panic=1 last=parse-panic\n";
        assert!(report.contains(line), "{report}");
        assert!(report.starts_with("renderer: libass,"), "{report}");
        // What ass-rs did stays there to be read while libass draws.
        counts.loaded(Renderer::Libass);
        assert!(counts.report().contains("renders: 1 "));
        counts.loaded(Renderer::AssRs);
        assert!(counts.report().contains("renders: 0 "));
    }

    #[test]
    fn every_reason_has_its_own_count() {
        for (at, why) in Why::ALL.into_iter().enumerate() {
            assert_eq!(why as usize, at);
        }
    }
}
