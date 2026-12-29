//! Memory, sound and what the console can do.

use std::{env, fs, process};

use super::run::{Answer, FINE, assert_asks, assert_refuses, run};

#[test]
fn it_reads_and_holds_memory() {
    assert_asks(&[
        ("mem", "GET /mem 5s"),
        ("mem peaks-reset", "POST /mem 5s action=peaks-reset"),
        ("mem pressure", "GET /mem-pressure 5s"),
        // Touching every page takes a while; so does taking a GPU device away.
        ("mem pressure 1", "POST /mem-pressure 120s cpu=1"),
        ("mem pressure 4096", "POST /mem-pressure 120s cpu=4096"),
        ("mem pressure gpu 512", "POST /mem-pressure 120s gpu=512"),
        ("mem pressure gpu 4096", "POST /mem-pressure 120s gpu=4096"),
        (
            "mem pressure release",
            "POST /mem-pressure 30s action=release",
        ),
        ("storage", "GET /storage 20s"),
    ]);
    for size in ["0", "0512", "4097", "10000", "-1", "1.5", "512MiB", "''"] {
        assert_refuses(&[
            &format!("mem pressure {size}"),
            &format!("mem pressure gpu {size}"),
        ]);
    }
    assert_refuses(&[
        "mem ''",
        "mem PEAKS-RESET",
        "mem peaks-reset now",
        "mem PRESSURE",
        "mem pressure gpu",
        "mem pressure cpu 512",
        "mem pressure GPU 512",
        "mem pressure RELEASE",
        "mem pressure release now",
        "mem pressure 512 gpu",
        "mem pressure gpu release",
        "mem pressure gpu 512 now",
        "storage all",
    ]);
}

#[test]
fn it_fills_the_memory_until_nothing_is_left() {
    for mode in ["cpu", "d3d11", "d3d12", "mixed"] {
        assert_asks(&[
            (
                &format!("memprobe {mode}"),
                &format!("GET /memprobe 300s mode={mode}"),
            ),
            (
                &format!("memprobe {mode} max=3000 step=0064"),
                &format!("GET /memprobe 300s mode={mode} max=3000 step=64"),
            ),
        ]);
    }
    assert_asks(&[(
        "memprobe mixed cpu=0",
        "GET /memprobe 300s mode=mixed cpu=0",
    )]);
    for key in ["step", "max", "cpu"] {
        for size in [
            "",
            "-1",
            "+1",
            "1.0",
            "1e2",
            "0x10",
            "4097",
            "00001",
            "1&max=4096",
        ] {
            assert_refuses(&[&format!("memprobe mixed {key}={size}")]);
        }
    }
    assert_refuses(&[
        "memprobe",
        "memprobe CPU",
        "memprobe cpu 100",
        "memprobe cpu step=0",
        "memprobe cpu max=0",
        "memprobe cpu step=100 step=200",
        "memprobe cpu step=200 max=100",
        "memprobe cpu cpu=1000",
        "memprobe d3d11 max=127 step=1",
        "memprobe d3d12 cpu=0",
        "memprobe mixed unknown=1",
    ]);
}

#[test]
fn it_asks_what_the_console_can_do() {
    assert_asks(&[
        ("caps", "GET /caps 18s"),
        ("caps display", "GET /caps 18s only=display"),
        ("caps platform", "GET /caps 18s only=platform"),
        ("caps device", "GET /caps 18s only=device"),
        ("caps graph", "GET /caps 18s only=graph"),
        ("audio-probe", "GET /audio-probe 15s"),
        ("tonemap-bench", "POST /tonemap-bench?frames=60 600s"),
        ("tonemap-bench 240", "POST /tonemap-bench?frames=240 600s"),
    ]);
    assert_refuses(&[
        "caps codecs",
        "caps display now",
        "audio-probe now",
        "audio-probe only=ac3",
        "tonemap-bench all",
        "tonemap-bench 60 now",
    ]);
}

#[test]
fn it_plays_a_tone() {
    assert_asks(&[
        // Opening the device takes up to 12 s, closing it 3 s.
        ("audio-out-test", "GET /audio-out-test 35s"),
        ("audio-out-test 1", "GET /audio-out-test 31s seconds=1"),
        (
            "audio-out-test 30 20000 channels=2",
            "GET /audio-out-test 60s seconds=30 tone=20000 channels=2",
        ),
        (
            "audio-out-test channels=6",
            "GET /audio-out-test 35s channels=6",
        ),
        (
            "audio-out-test variants",
            "GET /audio-out-test 60s variants=1",
        ),
    ]);
    assert_refuses(&[
        "audio-out-test 0",
        "audio-out-test 31",
        "audio-out-test 05",
        "audio-out-test 5 19",
        "audio-out-test 5 20001",
        "audio-out-test 5 0440",
        "audio-out-test 5 440 x",
        "audio-out-test tone=440",
        "audio-out-test variant",
        "audio-out-test variants 5",
        "audio-out-test 5 variants",
        "audio-out-test variants channels=2",
        "audio-out-test channels=4",
        "audio-out-test channels=2 channels=2",
    ]);
}

/// A full capture ends by itself; whatever happens, the tap is taken off again.
#[test]
fn it_saves_what_was_heard() {
    let prefix = env::temp_dir().join(format!("bale-audio-tap-{}", process::id()));
    let prefix = prefix.to_str().unwrap();
    let (sound, events) = (format!("{prefix}.wav"), format!("{prefix}.json"));
    let answer = Answer {
        text: r#"{"armed":0}"#,
        ..FINE
    };
    let ran = run(&["audio-tap", "post", "30", prefix], &answer);
    let saved = [&sound, &events].map(|file| fs::read_to_string(file).unwrap());
    _ = [&sound, &events].map(fs::remove_file);

    let asks = [
        "10s point=post action=arm seconds=30",
        "5s point=post action=state",
        "15s point=post action=take part=log",
        "120s point=post action=take part=wav",
        "5s point=post action=state",
        "5s point=post action=disarm",
    ];
    assert_eq!(ran.asked, asks.map(|ask| format!("GET /audio-tap {ask}")));
    assert_eq!(saved, [answer.text; 2]);
    let shown = format!("{}\nwrote {sound}\nwrote {events}\n", answer.text);
    assert_eq!((ran.exit, ran.output), (0, shown));

    assert_asks(&[
        ("audio-tap", "GET /audio-tap 5s"),
        ("audio-tap status", "GET /audio-tap 5s"),
        ("audio-tap effect on", "POST /audio-tap 5s effect=on"),
        ("audio-tap effect off", "POST /audio-tap 5s effect=off"),
    ]);
    assert_refuses(&[
        "audio-tap post",
        "audio-tap post 5",
        "audio-tap post 0 out",
        "audio-tap post 31 out",
        "audio-tap post 5 ''",
        "audio-tap both 5 out",
        "audio-tap effect 1",
    ]);
}
