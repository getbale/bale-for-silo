//! The switch of HDMI, over a TV that only pretends.

use super::*;
use crate::player_host::DisplayWish;

const SDR: DisplayMode = DisplayMode {
    smpte2084: false,
    metadata2086: false,
    stereo: false,
    width: 1920,
    height: 1080,
    refresh_rate: 60.0,
};
const HDR: DisplayMode = DisplayMode {
    smpte2084: true,
    metadata2086: true,
    ..SDR
};

fn at(refresh_rate: f64, mode: DisplayMode) -> DisplayMode {
    DisplayMode {
        refresh_rate,
        ..mode
    }
}

struct Tv {
    current: DisplayMode,
    modes: Vec<DisplayMode>,
    shows_hdr: Option<bool>,
    /// What comes of a request. One that throws is one that isn't done.
    switches: bool,
    restores: bool,
    /// The mode of each request, and whether it asked for HDR.
    asked: Vec<(DisplayMode, bool)>,
    restored: usize,
    log: Vec<String>,
}

impl Display for Tv {
    fn modes(&self) -> Option<(DisplayMode, Vec<DisplayMode>)> {
        Some((self.current, self.modes.clone()))
    }

    fn is_current(&self, mode: usize) -> Option<bool> {
        Some(self.modes[mode] == self.current)
    }

    fn shows_hdr(&self) -> Option<bool> {
        self.shows_hdr
    }
}

impl Tv {
    fn with(modes: &[DisplayMode]) -> Self {
        Self {
            current: SDR,
            modes: modes.to_vec(),
            shows_hdr: Some(false),
            switches: true,
            restores: true,
            asked: Vec::new(),
            restored: 0,
            log: Vec::new(),
        }
    }

    /// Does what is asked for, to its end.
    fn carry(&mut self, hdmi: &mut Hdmi, (next, line): Step) -> bool {
        self.log.extend(line);
        match next {
            Next::Answer(answer) => answer,
            Next::Switch { mode, is_hdr } => {
                self.asked.push((self.modes[mode], is_hdr));
                let (answer, line) = hdmi.switched(self.switches);
                self.log.push(line);
                answer
            }
            Next::Restore => {
                self.restored += 1;
                self.log.push(hdmi.restored(self.restores));
                true
            }
        }
    }

    fn enable(&mut self, hdmi: &mut Hdmi) -> bool {
        let step = hdmi.enable_hdr(self);
        self.carry(hdmi, step)
    }

    fn restore(&mut self, hdmi: &mut Hdmi) {
        let step = hdmi.restore();
        assert!(self.carry(hdmi, step));
    }

    fn fits(&mut self, hdmi: &mut Hdmi, wish: DisplayWish) -> bool {
        let step = hdmi.match_film(wish, self);
        self.carry(hdmi, step)
    }
}

/// A film of 1920x1080.
fn film(frame_rate: impl Into<Option<f64>>, hdr10: bool) -> DisplayWish {
    DisplayWish {
        hdr10,
        frame_rate: frame_rate.into(),
        width: Some(1920),
        height: Some(1080),
    }
}

#[test]
fn hdr_asks_for_one_of_the_tvs_own_modes_and_is_restored_once() {
    let (mut tv, mut hdmi) = (Tv::with(&[SDR, HDR]), Hdmi::new(false));
    assert!(tv.enable(&mut hdmi));
    assert_eq!(tv.asked, [(HDR, true)]);
    tv.restore(&mut hdmi);
    tv.restore(&mut hdmi);
    assert_eq!(tv.restored, 1);
    let lines = ["display HDR: switched=True", "display HDR: restored=True"];
    assert_eq!(tv.log, lines);
}

#[test]
fn a_switch_that_fails_is_restored_all_the_same() {
    let (mut tv, mut hdmi) = (Tv::with(&[SDR, HDR]), Hdmi::new(false));
    tv.switches = false;
    assert!(!tv.enable(&mut hdmi));
    tv.restore(&mut hdmi);
    let lines = ["display HDR: switched=False", "display HDR: restored=True"];
    assert_eq!((tv.restored, tv.log), (1, lines.map(String::from).to_vec()));
}

#[test]
fn the_modes_are_read_anew_each_time() {
    let (mut tv, mut hdmi) = (Tv::with(&[SDR, HDR]), Hdmi::new(false));
    assert!(tv.enable(&mut hdmi));
    tv.restore(&mut hdmi);
    tv.modes[1].stereo = true;
    assert!(!tv.enable(&mut hdmi));
    tv.restore(&mut hdmi);
    assert_eq!((tv.asked.len(), tv.restored), (1, 1));
}

#[test]
fn a_tv_that_says_nothing_is_left_alone() {
    struct Silent;
    impl Display for Silent {
        fn modes(&self) -> Option<(DisplayMode, Vec<DisplayMode>)> {
            None
        }
        fn is_current(&self, _: usize) -> Option<bool> {
            None
        }
        fn shows_hdr(&self) -> Option<bool> {
            None
        }
    }
    let mut hdmi = Hdmi::new(true);
    let no = |line: &str| (Next::Answer(false), Some(line.to_owned()));
    assert_eq!(hdmi.enable_hdr(&Silent), no("display HDR: switched=False"));
    let line = "display match: content=24 1920x1080 picked=none switched=False";
    assert_eq!(hdmi.match_film(film(24.0, false), &Silent), no(line));
    assert_eq!(hdmi.restore(), (Next::Answer(true), None));
}

#[test]
fn a_restore_that_fails_is_tried_again_at_the_next_end() {
    let (mut tv, mut hdmi) = (Tv::with(&[SDR, HDR]), Hdmi::new(false));
    tv.enable(&mut hdmi);
    tv.restores = false;
    tv.restore(&mut hdmi);
    tv.restores = true;
    tv.restore(&mut hdmi);
    tv.restore(&mut hdmi);
    assert_eq!(tv.restored, 2);
    assert_eq!(
        tv.log[1..],
        ["display HDR: restored=False", "display HDR: restored=True"]
    );
}

/// Only a debug build goes by the film.
#[test]
fn others_match_only_the_films_hdr() {
    let (mut tv, mut hdmi) = (Tv::with(&[at(24.0, SDR), HDR]), Hdmi::new(false));
    assert!(tv.fits(&mut hdmi, film(24.0, false)));
    assert!(tv.asked.is_empty() && tv.log.is_empty());
    assert!(tv.fits(&mut hdmi, film(24.0, true)));
    assert_eq!(tv.asked, [(HDR, true)]);
    assert!(tv.fits(&mut hdmi, film(24.0, false)));
    assert_eq!(tv.restored, 1);
}

#[test]
fn a_film_is_matched_with_one_request() {
    let movie = at(23.976, SDR);
    let (mut tv, mut hdmi) = (Tv::with(&[SDR, movie]), Hdmi::new(true));
    assert!(tv.fits(&mut hdmi, film(23.976, false)));
    assert_eq!(tv.asked, [(movie, false)]);
    let line = "display match: content=23.976 1920x1080 picked=1920x1080@23.976 switched=True";
    assert_eq!(tv.log, [line]);
    tv.restore(&mut hdmi);
    tv.restore(&mut hdmi);
    assert_eq!((tv.asked.len(), tv.restored), (1, 1));
}

#[test]
fn hdr_and_the_rate_are_one_request() {
    let pq = at(24.0, HDR);
    let modes = [at(23.976, SDR), HDR, pq];
    let (mut tv, mut hdmi) = (Tv::with(&modes), Hdmi::new(true));
    assert!(tv.fits(&mut hdmi, film(23.976, true)));
    assert_eq!(tv.asked, [(pq, true)]);
    tv.restore(&mut hdmi);
    assert_eq!(tv.restored, 1);
}

#[test]
fn the_same_mode_is_left_alone_only_with_hdr_on() {
    for shows_hdr in [Some(true), Some(false), None] {
        let (mut tv, mut hdmi) = (Tv::with(&[SDR, HDR]), Hdmi::new(true));
        (tv.current, tv.shows_hdr) = (HDR, shows_hdr);
        assert!(tv.fits(&mut hdmi, film(60.0, true)));
        tv.restore(&mut hdmi);
        let requests = usize::from(shows_hdr != Some(true));
        assert_eq!((tv.asked.len(), tv.restored), (requests, requests));
    }
}

#[test]
fn the_mode_that_it_is_in_needs_nothing() {
    let (mut tv, mut hdmi) = (Tv::with(&[SDR, HDR]), Hdmi::new(true));
    assert!(tv.fits(&mut hdmi, film(60.0, false)));
    tv.restore(&mut hdmi);
    assert!(tv.asked.is_empty() && tv.restored == 0);
    let line = "display match: content=60 1920x1080 picked=1920x1080@60 switched=False";
    assert_eq!(tv.log, [line]);
}

#[test]
fn the_same_film_again_asks_for_nothing_until_a_restore() {
    let modes = [at(24.0, SDR), at(24.0, HDR)];
    let (mut tv, mut hdmi) = (Tv::with(&modes), Hdmi::new(true));
    assert!(tv.fits(&mut hdmi, film(24.0, false)));
    assert!(tv.fits(&mut hdmi, film(24.0004, false)));
    assert_eq!((tv.asked.len(), tv.log.len()), (1, 1));
    assert!(tv.fits(&mut hdmi, film(24.0, true)));
    assert_eq!(tv.asked[1..], [(modes[1], true)]);
    tv.restore(&mut hdmi);
    assert!(tv.fits(&mut hdmi, film(24.0, true)));
    assert_eq!(tv.asked.len(), 3);
}

#[test]
fn a_match_that_fails_is_tried_again_and_restored() {
    let (mut tv, mut hdmi) = (Tv::with(&[at(24.0, SDR)]), Hdmi::new(true));
    tv.switches = false;
    assert!(!tv.fits(&mut hdmi, film(24.0, false)));
    assert!(!tv.fits(&mut hdmi, film(24.0, false)));
    assert_eq!(tv.asked.len(), 2);
    assert!(tv.log[0].ends_with("picked=1920x1080@24 switched=False"));
    tv.restores = false;
    tv.restore(&mut hdmi);
    tv.restores = true;
    tv.restore(&mut hdmi);
    tv.restore(&mut hdmi);
    assert_eq!(tv.restored, 2);
}

#[test]
fn a_match_that_fails_ends_the_one_before() {
    let modes = [at(24.0, SDR), at(50.0, SDR)];
    let (mut tv, mut hdmi) = (Tv::with(&modes), Hdmi::new(true));
    assert!(tv.fits(&mut hdmi, film(24.0, false)));
    tv.switches = false;
    assert!(!tv.fits(&mut hdmi, film(25.0, false)));
    tv.switches = true;
    assert!(tv.fits(&mut hdmi, film(24.0, false)));
    assert_eq!(tv.asked.len(), 3);
}

#[test]
fn without_an_hdr_mode_nothing_is_asked_for() {
    let (mut tv, mut hdmi) = (Tv::with(&[at(24.0, SDR)]), Hdmi::new(true));
    assert!(!tv.fits(&mut hdmi, film(24.0, true)));
    assert!(tv.asked.is_empty());
    assert!(tv.log[0].ends_with("picked=none switched=False"));
}

#[test]
fn an_unknown_rate_keeps_the_hdr() {
    for rate in [None, Some(0.0), Some(f64::NAN), Some(f64::INFINITY)] {
        let (mut tv, mut hdmi) = (Tv::with(&[SDR, HDR]), Hdmi::new(true));
        assert!(tv.fits(&mut hdmi, film(rate, false)));
        let line = "display match: skipped (unknown frame rate)";
        assert_eq!((tv.asked.len(), &tv.log[..]), (0, &[line.to_owned()][..]));
        assert!(tv.fits(&mut hdmi, film(rate, true)));
        assert_eq!(tv.asked, [(HDR, true)]);
        assert_eq!(tv.log[1..], [line, "display HDR: switched=True"]);
    }
}

#[test]
fn an_unknown_size_picks_nothing() {
    let (mut tv, mut hdmi) = (Tv::with(&[SDR, HDR]), Hdmi::new(true));
    let wish = DisplayWish {
        width: None,
        ..film(24.0, false)
    };
    assert!(tv.fits(&mut hdmi, wish));
    assert!(tv.asked.is_empty());
    assert_eq!(tv.log, ["display match: skipped (unknown video size)"]);
}
