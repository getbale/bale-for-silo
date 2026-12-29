use super::*;
use crate::film_opening::OwnDecoders;
use crate::film_order::Failure;
use crate::models::AudioTrack;

fn engine(languages: &[&str], selected: usize) -> Vec<EngineTrack> {
    let track = |(index, language): (usize, &&str)| EngineTrack {
        index: index as u32,
        is_selected: index == selected,
        language: Some((*language).to_owned()),
        ..EngineTrack::default()
    };
    languages.iter().enumerate().map(track).collect()
}

fn source(stream: i32, codec: &str, by: DecodedBy) -> SourceAudio {
    SourceAudio {
        stream,
        // The wrapper has a name for people, not a tag.
        language: Some("Deutsch".to_owned()),
        codec: Some(codec.to_owned()),
        channels: Some(6),
        name: None,
        by,
        is_unnamed: false,
    }
}

fn catalog(languages: &[&str]) -> Vec<AudioTrack> {
    let track = |language: &&str| AudioTrack {
        language: Some((*language).to_owned()),
        channels: Some(6),
        ..AudioTrack::default()
    };
    languages.iter().map(track).collect()
}

/// FFmpeg's best track is the container's second, so the wrapper lists it first.
struct Film {
    engine: Vec<EngineTrack>,
    source: Vec<SourceAudio>,
    catalog: Vec<AudioTrack>,
    fed: Option<usize>,
}

impl Film {
    fn new() -> Self {
        Self {
            engine: engine(&["en", "de", "fr"], 0),
            source: vec![
                source(3, "truehd", DecodedBy::Software),
                source(1, "dts", DecodedBy::Software),
                source(4, "ac3", DecodedBy::System),
            ],
            catalog: catalog(&["de", "en", "fr"]),
            fed: None,
        }
    }

    fn heard(&self) -> Heard<'_> {
        Heard {
            engine: &self.engine,
            source: Some(&self.source),
            fed: self.fed,
        }
    }

    fn opens(&self, planned: Option<i64>) -> Result<OpeningAudio, Failure> {
        let catalog = Some(&self.catalog[..]);
        opening_track(self.heard(), Wanted::Original { planned, catalog })
    }

    fn picks(&self, planned: i64, feeds: bool, reopens: bool) -> Result<Pick, Failure> {
        pick(self.heard(), planned, Some(&self.catalog), feeds, reopens)
    }
}

const UNKNOWN: Failure = Failure::Audio {
    decoder_unsupported: false,
};

#[test]
fn a_track_is_found_by_its_place_in_the_container() {
    let film = Film::new();
    let certain = |select| OpeningAudio {
        select,
        is_certain: true,
    };
    assert_eq!(film.opens(Some(0)), Ok(certain(Some(1))));
    assert_eq!(film.opens(Some(2)), Ok(certain(Some(2))));
    // It plays already: selected again, Media Foundation would seek forever.
    assert_eq!(film.opens(Some(1)), Ok(certain(None)));
}

#[test]
fn a_track_that_cant_be_told_is_a_failure() {
    let mut film = Film::new();
    assert_eq!(film.opens(None), Err(UNKNOWN));
    assert_eq!(film.opens(Some(3)), Err(UNKNOWN));
    film.engine.pop();
    assert_eq!(film.opens(Some(1)), Err(UNKNOWN));
    assert_eq!(film.picks(1, true, true), Err(UNKNOWN));
    // The catalog's languages and the film's don't agree.
    let mut film = Film::new();
    film.catalog = catalog(&["en", "de", "fr"]);
    assert_eq!(film.opens(Some(0)), Err(UNKNOWN));
}

#[test]
fn the_engines_language_tag_counts_before_the_wrappers_name() {
    let mut film = Film::new();
    film.source[1].language = Some("fr".to_owned());
    assert_eq!(film.opens(Some(0)).map(|audio| audio.select), Ok(Some(1)));
    // Without a tag there is only the name, and it is another language's.
    film.engine[1].language = Some("  ".to_owned());
    assert_eq!(film.opens(Some(0)), Err(UNKNOWN));
}

#[test]
fn a_name_made_up_for_a_film_of_packets_says_nothing() {
    let mut film = Film::new();
    // The catalog's languages and what the film's tracks are called don't agree.
    film.catalog = catalog(&["en", "de", "fr"]);
    assert_eq!(film.opens(Some(0)), Err(UNKNOWN));
    for source in &mut film.source {
        source.is_unnamed = true;
        source.name = Some("Audio Stream".to_owned());
    }
    assert_eq!(film.opens(Some(0)).map(|audio| audio.select), Ok(Some(1)));
}

#[test]
fn a_film_without_sound_opens() {
    let heard = Heard {
        engine: &[],
        source: Some(&[]),
        fed: None,
    };
    let wanted = Wanted::Original {
        planned: None,
        catalog: None,
    };
    let silent = opening_track(heard, wanted).map(|audio| audio.select);
    assert_eq!(silent, Ok(None));
}

#[test]
fn windows_reader_tells_tracks_by_what_they_are() {
    let film = Film::new();
    let heard = Heard {
        source: None,
        ..film.heard()
    };
    let wanted = |planned| Wanted::Original {
        planned,
        catalog: Some(&film.catalog),
    };
    let select = |planned| opening_track(heard, wanted(planned)).map(|audio| audio.select);
    assert_eq!(select(Some(0)), Ok(Some(1)));
    assert_eq!(select(Some(1)), Ok(None));
}

#[test]
fn a_package_carries_the_one_track_that_was_asked_for() {
    let engine = engine(&["en"], 0);
    let source = [source(1, "aac", DecodedBy::Software)];
    let heard = Heard {
        engine: &engine,
        source: Some(&source),
        fed: None,
    };
    let package = |ordinal| Wanted::Package {
        ordinal,
        has_audio: true,
    };
    let opens = opening_track(heard, package(Some(0)));
    let first = OpeningAudio {
        select: Some(0),
        is_certain: false,
    };
    assert_eq!(opens, Ok(first));
    assert!(matches!(
        opening_track(heard, package(Some(1))),
        Err(Failure::Unplayable(_))
    ));
    let lost = Heard {
        source: Some(&[]),
        ..heard
    };
    let failure = "The planned audio tracks could not be mapped.";
    let went = opening_track(lost, package(Some(0)));
    assert_eq!(went, Err(Failure::Unplayable(failure)));
    // Windows' reader plays what there is.
    let windows = Heard {
        source: None,
        ..heard
    };
    let went = opening_track(windows, package(Some(0))).map(|audio| audio.select);
    assert_eq!(went, Ok(None));
}

#[test]
fn a_pick_is_fed_by_its_place_among_the_containers_audio() {
    let mut film = Film::new();
    let feed = |index, ordinal| Ok(Pick::Feed { index, ordinal });
    assert_eq!(film.picks(0, true, true), feed(1, 0));
    assert_eq!(film.picks(2, true, true), feed(2, 2));
    assert_eq!(film.picks(1, true, true), Ok(Pick::Plays));
    // The engine still names its first track, but the third is what it is fed.
    film.fed = Some(2);
    assert_eq!(film.picks(2, true, true), Ok(Pick::Plays));
    assert_eq!(film.picks(1, true, true), feed(0, 1));
}

#[test]
fn a_pick_that_isnt_fed_is_selected_or_opens_the_film_again() {
    let mut film = Film::new();
    assert_eq!(film.picks(0, false, true), Ok(Pick::Select { index: 1 }));
    assert_eq!(unfed(film.heard(), 1, true), Ok(Pick::Select { index: 1 }));
    // Into Dolby on Windows' decoder.
    let reopens = Ok(Pick::Reopen { from: 0 });
    assert_eq!(film.picks(2, false, true), reopens);
    assert_eq!(unfed(film.heard(), 2, true), reopens);
    film.fed = Some(1);
    assert_eq!(unfed(film.heard(), 2, true), Ok(Pick::Reopen { from: 1 }));
    // The debug server can ask for Media Foundation's switch.
    assert_eq!(unfed(film.heard(), 2, false), Ok(Pick::Select { index: 2 }));
    // Dolby that FFmpeg decodes is like any other track.
    film.source[2].by = DecodedBy::Software;
    assert_eq!(unfed(film.heard(), 2, true), Ok(Pick::Select { index: 2 }));
    film.source[2].by = DecodedBy::System;
    // Nothing played before: there is nothing to come from.
    film.fed = None;
    film.engine[0].is_selected = false;
    assert_eq!(unfed(film.heard(), 2, true), Ok(Pick::Select { index: 2 }));
    assert_eq!(unfed(film.heard(), 3, true), Err(UNKNOWN));
}

#[test]
fn the_engines_codecs_have_the_catalogs_names() {
    let wave = |tag: u32| {
        let mut guid = [
            0, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
        ];
        guid[..4].copy_from_slice(&tag.to_le_bytes());
        EngineTrack::codec_of(guid)
    };
    for (tag, name) in [
        (0x1610, "aac"),
        (0x1600, "aac"),
        (0xFF, "aac"),
        (0x55, "mp3"),
        (0x50, "mp3"),
        (0x92, "ac3"),
        (0x2000, "ac3"),
        (0x8, "dts"),
        (0x2001, "dts"),
        (0x1, "pcm"),
        (0x3, "pcm"),
        (0xF1AC, "flac"),
        (0x704F, "opus"),
        (0x6C61, "alac"),
        (0x9999, "0x9999"),
        (0x1F, "0x001F"),
    ] {
        assert_eq!(wave(tag).as_deref(), Some(name));
    }
    let eac3 = [
        0xAF, 0x87, 0xFB, 0xA7, 0x02, 0x2D, 0xFB, 0x42, 0xA4, 0xD4, 0x05, 0xCD, 0x93, 0x84, 0x3B,
        0xDD,
    ];
    assert_eq!(EngineTrack::codec_of(eac3).as_deref(), Some("eac3"));
    let mut other = eac3;
    other[15] = 0;
    let written = "{a7fb87af-2d02-42fb-a4d4-05cd93843b00}";
    assert_eq!(EngineTrack::codec_of(other).as_deref(), Some(written));
    assert_eq!(EngineTrack::codec_of([0; 16]), None);
}

#[test]
fn the_statistics_name_who_decodes_the_picture() {
    assert_eq!(DecodedBy::System.name(false), "System Decoder");
    assert_eq!(DecodedBy::Software.name(true), "FFmpeg software");
    assert_eq!(DecodedBy::D3d11.name(false), "FFmpeg D3D11");
    // The wrapper reports rav1g as its D3D11 engine.
    assert_eq!(DecodedBy::D3d11.name(true), "rav1g");
}

/// A name, the codecs that have it, and the decoder that has to be on.
type NamedDecoder = (&'static str, &'static [&'static str], fn(&mut OwnDecoders));

#[test]
fn the_statistics_name_bales_own_sound_decoders() {
    let named = |codec: &str, choose: fn(&mut OwnDecoders)| {
        let mut own = OwnDecoders::default();
        choose(&mut own);
        DecodedBy::Software.audio_name(Some(codec), own)
    };
    let cases: [NamedDecoder; 7] = [
        ("MLP (Rust)", &["truehd", "TrueHD"], |own| own.truehd = true),
        ("FLAC (Rust)", &["flac"], |own| own.flac = true),
        ("Opus (Rust)", &["opus"], |own| own.opus = true),
        ("Vorbis (Rust)", &["vorbis"], |own| own.vorbis = true),
        ("ALAC (Rust)", &["alac"], |own| own.alac = true),
        ("MPEG audio (Rust)", &["mp2", "mp2float", "mp1"], |own| {
            own.mp2 = true
        }),
        (
            "PCM (Rust)",
            &["pcm_s16le", "pcm_bluray", "pcm_dvd"],
            |own| own.pcm = true,
        ),
    ];
    let every: Vec<&str> = cases
        .iter()
        .flat_map(|(_, codecs, _)| codecs.iter().copied())
        .collect();
    for (name, codecs, choose) in cases {
        for codec in &every {
            let expected = if codecs.contains(codec) {
                name
            } else {
                "FFmpeg software"
            };
            assert_eq!(named(codec, choose), expected, "{codec}");
        }
    }
    assert!(
        every
            .iter()
            .all(|codec| named(codec, |_| ()) == "FFmpeg software")
    );
    let own = OwnDecoders {
        truehd: true,
        flac: true,
        ..OwnDecoders::default()
    };
    assert_eq!(DecodedBy::Software.audio_name(None, own), "FFmpeg software");
    assert_eq!(
        DecodedBy::System.audio_name(Some("ac3"), own),
        "System Decoder"
    );
    assert_eq!(
        DecodedBy::System.audio_name(Some("flac"), own),
        "System Decoder"
    );
}
