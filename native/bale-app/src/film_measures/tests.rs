//! What becomes of a film's measurements from its coming on.

use super::*;

fn film(track: Option<&Format>) -> FilmNow<'_> {
    FilmNow {
        reader: "ffmpeg",
        has_opened: true,
        has_source: true,
        track,
        sample: track,
        decoding: Decoding::default(),
    }
}

fn nothing() -> ReadNow<'static> {
    ReadNow {
        stage: None,
        peak: None,
        frames: None,
        cpu: Ok(10_000_000),
        seconds: 1.0,
        processors: 8,
    }
}

#[test]
fn a_film_without_measurements_has_none() {
    let mut measures = FilmMeasures::default();
    let film = FilmNow {
        has_opened: false,
        ..film(None)
    };
    let rows = measures.read(&film, &nothing(), &mut |line| panic!("{line}"));
    let none = Rows {
        cpu: "unavailable · 8 CPUs".to_owned(),
        ..Rows::default()
    };
    assert_eq!(rows, none);
    assert_eq!(none.stage_gpu, "unavailable");
}

#[test]
fn the_next_film_begins_anew() {
    let (mut measures, mut lines) = (FilmMeasures::default(), Vec::new());
    let format = Format {
        subtype: "HEVC".to_owned(),
        ..Format::default()
    };
    let peak = tone_map_peak::Info {
        stage: 1,
        ..Default::default()
    };
    let stage = stage_timing::Stats {
        session: 1,
        ..Default::default()
    };
    let frames = DeliverySnapshot {
        late_frames: 12,
        recent_late_frames: 3,
        flags: 1,
        delivered_ahead_seconds: 0.0417,
        ..DeliverySnapshot::default()
    };
    measures.film_comes(StageTiming::new(Some(0), true), ToneMapPeak::new(Some(0)));
    let now = ReadNow {
        stage: Some(&stage),
        peak: Some(&peak),
        frames: Some(frames),
        ..nothing()
    };
    let rows = measures.read(&film(Some(&format)), &now, &mut |line| {
        lines.push(line.to_owned());
    });
    assert_eq!(rows.late_frames, "12 · 3/10s (0.3/s)");
    assert_eq!(rows.delivered_ahead, "0.042 s");
    assert_eq!(rows.stage_gpu, "collecting (window: 240 frames)");
    assert_eq!(rows.tone_map_peak, "no PQ or HLG frame yet · stage 1");
    assert!(
        rows.track
            .starts_with("route=ffmpeg source=track subtype=HEVC ")
    );
    assert!(
        rows.sample
            .starts_with("route=ffmpeg source=mss subtype=HEVC ")
    );
    // The track, the sample and its attributes.
    assert_eq!(lines.len(), 3);

    // The same stages are the last film's now, and the processor's time counts anew.
    measures.film_comes(StageTiming::new(Some(1), true), ToneMapPeak::new(Some(1)));
    let unopened = FilmNow {
        has_opened: false,
        ..film(None)
    };
    let now = ReadNow {
        frames: Some(DeliverySnapshot { flags: 0, ..frames }),
        seconds: 2.0,
        ..now
    };
    let rows = measures.read(&unopened, &now, &mut |line| panic!("{line}"));
    assert_eq!(rows.stage_gpu, "waiting for a measured stage");
    assert_eq!(rows.tone_map_peak, "no tone-map stage");
    assert_eq!((rows.track, rows.delivered_ahead), Rows::default().pair());
    assert_eq!(rows.cpu, "unavailable · 8 CPUs");
}

impl Rows {
    fn pair(self) -> (String, String) {
        (self.track, self.delivered_ahead)
    }
}
