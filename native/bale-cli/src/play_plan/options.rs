//! The words behind `bale-cli play-plan <id>`.

use std::path::PathBuf;

use bale_core::display::DisplayHdr;
use bale_core::evidence::{Asked, Decoders, DeviceClaims, Stage, claims_of};
use bale_core::hardware::{DecodeSize, Limits};
use bale_core::models::HdrCapabilities;
use bale_core::player_session::delivery_choice::DeliveryChoice;

use crate::failure::{Done, Failure};
use crate::session::TEST_PROFILE;

const LONGEST: f64 = 31_536_000.0;
const MOST_SEEKS: usize = 16;
const MIB: u64 = 1024 * 1024;

/// Bytes of the original file to copy.
#[derive(Debug, PartialEq)]
pub struct Copied {
    pub path: PathBuf,
    pub offset: u64,
    pub bytes: u64,
}

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub file_id: Option<String>,
    /// -1: none.
    pub subtitle: Option<i32>,
    pub delivery: DeliveryChoice,
    pub start: Option<f64>,
    pub reanchors: Vec<f64>,
    pub inspects_hls: bool,
    pub url_file: Option<PathBuf>,
    pub head: Option<Copied>,
    pub range: Option<Copied>,
    pub hold_seconds: u64,
    without_rav1g: bool,
    hdr10: bool,
    fallback_claims: bool,
}

/// The words that are left.
struct Words<'a>(std::slice::Iter<'a, &'a str>);

impl<'a> Words<'a> {
    fn next(&mut self) -> Done<&'a str> {
        self.0.next().copied().ok_or(Failure::Usage)
    }

    /// The next one, if it is no option.
    fn name(&mut self) -> Done<&'a str> {
        let name = self.next()?;
        let is_name = !name.trim().is_empty() && !name.starts_with("--");
        is_name.then_some(name).ok_or(Failure::Usage)
    }

    fn whole<T: TryFrom<u64>>(&mut self, least: u64, most: u64) -> Done<T> {
        let number = self.next()?.parse::<u64>().ok();
        let number = number.filter(|number| (least..=most).contains(number));
        number
            .and_then(|number| number.try_into().ok())
            .ok_or(Failure::Usage)
    }

    /// Seconds, with or without a point.
    fn place(&mut self) -> Done<f64> {
        let word = self.next()?;
        let is_plain = word
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.');
        let place = word.parse::<f64>().ok().filter(|_| is_plain);
        place
            .filter(|place| (0.0..=LONGEST).contains(place))
            .ok_or(Failure::Usage)
    }
}

impl Options {
    /// Each option at most once, but `--reanchor`.
    pub fn read(words: &[&str]) -> Done<Self> {
        let mut options = Self::default();
        let mut words = Words(words.iter());
        let (mut seen, mut profile) = (Vec::new(), Vec::new());
        while let Ok(word) = words.next() {
            if !word.starts_with("--") {
                profile.push(word);
                continue;
            }
            if word != "--reanchor" && seen.contains(&word) {
                return Err(Failure::Usage);
            }
            seen.push(word);
            options.take(word, &mut words)?;
        }
        // A play writes where it was: never to somebody's own profile.
        if !profile.is_empty() && profile.join(" ") != TEST_PROFILE {
            return Err(Failure::Misused(
                "play-plan only uses the Bale Test profile",
            ));
        }
        Ok(options)
    }

    fn take(&mut self, option: &str, words: &mut Words) -> Done {
        match option {
            "--file" => self.file_id = Some(words.name()?.to_owned()),
            "--subtitle" => {
                let track = words.next()?.parse().ok().filter(|track| *track >= -1);
                self.subtitle = Some(track.ok_or(Failure::Usage)?);
            }
            "--delivery" => {
                self.delivery = match words.next()? {
                    "auto" => DeliveryChoice::Auto,
                    "hls" => DeliveryChoice::Hls,
                    "remux" => DeliveryChoice::Remux,
                    _ => return Err(Failure::Usage),
                }
            }
            "--start" => self.start = Some(words.place()?),
            "--reanchor" => {
                self.reanchors.push(words.place()?);
                if self.reanchors.len() > MOST_SEEKS {
                    return Err(Failure::Usage);
                }
            }
            "--inspect-hls" => self.inspects_hls = true,
            "--av1-max-height" => {
                self.without_rav1g = match words.next()? {
                    "1080" => true,
                    "2160" => false,
                    _ => return Err(Failure::Usage),
                }
            }
            "--hdr10" => self.hdr10 = true,
            "--fallback-claims" => self.fallback_claims = true,
            "--url-file" => self.url_file = Some(words.name()?.into()),
            "--save-head" => {
                self.head = Some(Copied {
                    path: words.name()?.into(),
                    offset: 0,
                    bytes: words.whole::<u64>(1, 2048)? * MIB,
                });
            }
            "--save-range" => {
                self.range = Some(Copied {
                    path: words.name()?.into(),
                    offset: words.whole(0, i64::MAX.unsigned_abs())?,
                    bytes: words.whole(1, 64 * MIB)?,
                });
            }
            "--hold" => self.hold_seconds = words.whole(0, 3600)?,
            _ => return Err(Failure::Usage),
        }
        Ok(())
    }

    /// What the app claims on a Series X, by the rules it goes by itself (docs/player-plan.md, "GPU decode").
    pub fn claims(&self) -> DeviceClaims {
        let hardware = series_x();
        let decoders = Decoders {
            hardware: (!self.fallback_claims).then_some(&hardware),
            software_video: true,
            rav1g: true,
        };
        let stage = Stage {
            is_available: true,
            takes_software_frames: true,
            scales_sdr: true,
        };
        let display = DisplayHdr {
            hdr: HdrCapabilities {
                hdr10: self.hdr10,
                ..HdrCapabilities::default()
            },
            evidence: "exact",
        };
        let asked = Asked {
            rav1g: !self.without_rav1g,
            hardware_only_above_1080p: false,
        };
        claims_of(decoders, stage, display, asked).capabilities
    }
}

/// What its decoders answered on the owner's console.
fn series_x() -> Limits {
    let size = |width, height| Some(DecodeSize { width, height });
    Limits {
        h264: size(1920, 1080),
        hevc_main: size(7680, 4320),
        hevc_main10: size(7680, 4320),
        vp9_profile0: size(3840, 2160),
        vp9_profile2: size(3840, 2160),
        vc1: size(1920, 1080),
        mpeg2: size(1920, 1080),
        partial: false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn read(words: &str) -> Done<Options> {
        Options::read(&words.split_whitespace().collect::<Vec<_>>())
    }

    #[test]
    fn every_option_is_read() {
        let options = read(
            "Bale Test --file 7 --subtitle -1 --delivery remux --start 12.5 --reanchor 900 --reanchor 0 --inspect-hls \
             --av1-max-height 1080 --hdr10 --fallback-claims --url-file u --save-head h 2 --save-range r 5 100 --hold 3600",
        );
        let copied = |path: &str, offset, bytes| {
            Some(Copied {
                path: path.into(),
                offset,
                bytes,
            })
        };
        let expected = Options {
            file_id: Some("7".to_owned()),
            subtitle: Some(-1),
            delivery: DeliveryChoice::Remux,
            start: Some(12.5),
            reanchors: vec![900.0, 0.0],
            inspects_hls: true,
            url_file: Some("u".into()),
            head: copied("h", 0, 2 * MIB),
            range: copied("r", 5, 100),
            hold_seconds: 3600,
            without_rav1g: true,
            hdr10: true,
            fallback_claims: true,
        };
        assert_eq!(options.unwrap(), expected);
        assert_eq!(read("").unwrap(), Options::default());
    }

    #[test]
    fn wrong_words_are_refused() {
        for words in [
            "--file",
            "--file --hold",
            "--file 1 --file 2",
            "--subtitle -2",
            "--subtitle x",
            "--delivery progressive",
            "--start -1",
            "--start 1e3",
            "--start NaN",
            "--start 31536001",
            "--reanchor",
            "--av1-max-height 720",
            "--hdr10 --hdr10",
            "--url-file",
            "--url-file --hold 5",
            "--save-head h",
            "--save-head --hold 5",
            "--save-head h 0",
            "--save-head h 2049",
            "--save-range r 0 0",
            "--save-range r 0 67108865",
            "--hold 3601",
            "--hold -1",
            "--unknown",
        ] {
            assert!(matches!(read(words), Err(Failure::Usage)), "{words}");
        }
        assert!(read(&"--reanchor 1 ".repeat(16)).is_ok());
        assert!(read(&"--reanchor 1 ".repeat(17)).is_err());
    }

    #[test]
    fn another_profile_never_plays() {
        for words in ["Somebody", "Bale", "Bale Test 2", "--hdr10 Somebody"] {
            assert!(matches!(read(words), Err(Failure::Misused(_))), "{words}");
        }
    }

    #[test]
    fn the_console_claims_what_the_app_does() {
        let claims = |words: &str| serde_json::to_value(read(words).unwrap().claims()).unwrap();
        let av1 = |claims: &Value| {
            let entries = claims["video_decode"].as_array().unwrap().iter();
            let heights = entries.filter(|entry| entry["codec"] == "av1");
            heights
                .map(|entry| entry["max_height"].clone())
                .max_by_key(Value::as_i64)
        };
        let usual = claims("");
        assert_eq!(av1(&usual), Some(json!(2160)));
        assert_eq!(usual["hdr"]["hdr10"], json!(false));
        assert_eq!(av1(&claims("--av1-max-height 1080")), Some(json!(1080)));
        assert_eq!(claims("--hdr10")["hdr"]["hdr10"], json!(true));
        // Without the decoders' answers FFmpeg still decodes it.
        let has_hardware_vc1 = |claims: &Value| {
            let mut entries = claims["video_decode"].as_array().unwrap().iter();
            entries.any(|entry| entry["codec"] == "vc1" && entry["hardware"] == true)
        };
        assert!(has_hardware_vc1(&usual));
        assert!(!has_hardware_vc1(&claims("--fallback-claims")));
    }
}
