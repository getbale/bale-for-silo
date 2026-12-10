"""Self-test: a short 5.1 clip through FLAC + ffmpeg decode stands in for a capture."""

import os
import re
import shutil
import subprocess

import numpy as np
import pytest

from audiotap import analyze, gen
from audiotap.common import LAYOUTS, read_wav

RATE = 48000
SCRATCH = os.environ.get("AUDIO_TAP_TEST_DIR")


@pytest.fixture(scope="module")
def clips(tmp_path_factory):
    base = SCRATCH or str(tmp_path_factory.mktemp("clips"))
    out = os.path.join(base, "clips")
    # 60 s like the console clips: a seek to 30 s lands in the all-channel tones.
    assert gen.main([out, "--duration", "60", "--layouts", "5.1", "--codecs", "flac"]) == 0
    cap = os.path.join(out, "cap.wav")
    subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-i",
                    os.path.join(out, "tap-5_1-flac.mkv"), "-map", "0:a", "-c:a", "pcm_f32le", cap],
                   check=True)
    yield out, cap
    if SCRATCH:
        shutil.rmtree(out, ignore_errors=True)


def write_f32(path, data, rate=RATE, layout="5.1"):
    # Re-encode through ffmpeg so the test WAV has the same header as a real float capture.
    raw = path + ".raw"
    data.astype("<f4").tofile(raw)
    subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-f", "f32le", "-ar", str(rate),
                    "-ch_layout", LAYOUTS[layout][1], "-i", raw, "-c:a", "pcm_f32le", path], check=True)
    os.remove(raw)


def run(capture, clips_dir, capsys, events=None):
    args = [capture, "--manifest", os.path.join(clips_dir, "MANIFEST.json"), "--clip", "tap-5_1-flac.mkv"]
    if events:
        args += ["--events", events]
    code = analyze.main(args)
    return code, capsys.readouterr().out


def test_clean_capture_is_ok(clips, capsys):
    out, cap = clips
    code, rep = run(cap, out, capsys)
    assert code == 0, rep
    assert rep.startswith("VERDICT: OK")
    assert "all channels bit-exact" in rep
    assert "mask 0x60f" in rep


def test_without_reference(clips, capsys):
    _, cap = clips
    code = analyze.main([cap])
    rep = capsys.readouterr().out
    assert code == 0, rep
    assert "FL <- FL  ok" in rep and "LFE <- LFE  ok" in rep


def test_swapped_channels(clips, capsys):
    out, cap = clips
    x = read_wav(cap).data.copy()
    x[:, [0, 1]] = x[:, [1, 0]]
    p = os.path.join(out, "swap.wav")
    write_f32(p, x)
    code, rep = run(p, out, capsys)
    assert code == 1
    assert "output FL carries FR" in rep and "output FR carries FL" in rep


def test_inserted_silence(clips, capsys):
    out, cap = clips
    x = read_wav(cap).data
    at = int(15.3 * RATE)  # inside the all-channel tone segment
    x = np.concatenate([x[:at], np.zeros((int(0.05 * RATE), x.shape[1])), x[at:]])
    p = os.path.join(out, "gap.wav")
    write_f32(p, x)
    ev = os.path.join(out, "gap.json")
    with open(ev, "w") as f:
        f.write('{"events": [{"kind": "switch", "pts_100ns": 153200000, "extra": 1}, {"kind": "block", "pts_100ns": 153100000}, {"kind": "x"}]}')
    code, rep = run(p, out, capsys, ev)
    assert code == 1
    m = re.search(r"gap \(silence\) at (\d+\.\d+) s for (\d+) ms", rep)
    assert m and abs(float(m.group(1)) - 15.3) < 0.02 and 40 <= int(m.group(2)) <= 60, rep
    assert "near events: switch@15.320s" in rep
    assert "block@" not in rep


def test_shift(clips, capsys):
    out, cap = clips
    x = read_wav(cap).data
    x = np.concatenate([np.zeros((int(0.12 * RATE), x.shape[1])), x])
    p = os.path.join(out, "shift.wav")
    write_f32(p, x)
    code, rep = run(p, out, capsys)
    assert "capture sample 0 = reference time -0.1200 s" in rep, rep
    assert code == 0, rep


def test_click(clips, capsys):
    out, cap = clips
    x = read_wav(cap).data.copy()
    at = int(14.5 * RATE)
    x[at, 2] += 0.4
    p = os.path.join(out, "click.wav")
    write_f32(p, x)
    code, rep = run(p, out, capsys)
    assert code == 1
    m = re.search(r"click \(discontinuity [\d.]+\) at (\d+\.\d+) s on FC", rep)
    assert m and abs(float(m.group(1)) - 14.5) < 0.002, rep


def test_side_source_in_7_1_output(clips, capsys):
    # Bale outputs decoded audio as 7.1: a 5.1(side) source leaves BL/BR silent.
    out, cap = clips
    x = read_wav(cap).data  # FL FR FC LFE SL SR
    y = np.zeros((len(x), 8))
    y[:, [0, 1, 2, 3, 6, 7]] = x
    p = os.path.join(out, "pad71.wav")
    write_f32(p, y, layout="7.1")
    code, rep = run(p, out, capsys)
    assert code == 0, rep
    assert "mask 0x63f" in rep
    assert "BL: no ID tone (no source channel)" in rep
    assert re.search(r"BR: rms .*unused \(silent\)", rep), rep
    assert "SL <- SL  ok" in rep and "SR <- SR  ok" in rep
    # Sound on an output without a source channel is a problem.
    y[:, 4] = x[:, 4]
    write_f32(p, y, layout="7.1")
    code, rep = run(p, out, capsys)
    assert code == 1
    assert "output BL carries SL" in rep


def test_side_source_on_back_of_7_1_is_policy(clips, capsys):
    # FFmpeg labels 5.1 as "back" (0x3F), so Bale's 7.1 output puts a 5.1 source's surrounds on BL/BR and
    # leaves SL/SR silent: accepted as the 5.1-to-7.1 policy, with a note, not a problem.
    out, cap = clips
    x = read_wav(cap).data  # FL FR FC LFE SL SR
    y = np.zeros((len(x), 8))
    y[:, [0, 1, 2, 3, 4, 5]] = x
    p = os.path.join(out, "back71.wav")
    write_f32(p, y, layout="7.1")
    code, rep = run(p, out, capsys)
    assert code == 0, rep
    assert "BL <- SL  ok (5.1-to-7.1 policy)" in rep and "BR <- SR  ok (5.1-to-7.1 policy)" in rep
    assert "5.1-to-7.1 policy" in rep and "SL: no ID tone (no source channel)" in rep
    assert re.search(r"SR: rms .*unused \(silent\)", rep), rep
    # Swapped surrounds on the back pair are still wrong.
    y[:, [4, 5]] = x[:, [5, 4]]
    write_f32(p, y, layout="7.1")
    code, rep = run(p, out, capsys)
    assert code == 1
    assert "output BL carries SR" in rep


def loro(x, gain=0.5):
    fl, fr, fc, _lfe, sl, sr = x.T
    return gain * np.stack([fl + 0.707 * fc + 0.707 * sl, fr + 0.707 * fc + 0.707 * sr], axis=1)


def test_stereo_downmix(clips, capsys):
    out, cap = clips
    x = read_wav(cap).data
    p = os.path.join(out, "loro.wav")
    write_f32(p, loro(x), layout="2.0")
    code, rep = run(p, out, capsys)
    assert code == 0, rep
    assert "DOWNMIX (6 ch source -> stereo" in rep
    m = re.search(r"SL -> FL +(-?[\d.]+) \[ *-3.0\], FR +(-?[\d.]+)", rep)
    assert m and abs(float(m.group(1)) - (-9.0)) < 0.5 and float(m.group(2)) < -40, rep
    assert "WRONG" not in rep


def test_stereo_downmix_wrong_side_and_clipping(clips, capsys):
    out, cap = clips
    x = read_wav(cap).data.copy()
    x[:, [4, 5]] = x[:, [5, 4]]  # surrounds swapped before the downmix
    p = os.path.join(out, "loro-bad.wav")
    write_f32(p, loro(x, 2.0), layout="2.0")
    code, rep = run(p, out, capsys)
    assert code == 1
    assert "downmix: source SL is on the right" in rep
    assert "downmix: source SR is on the left" in rep
    assert re.search(r"output FL clips: peak \+[\d.]+ dBFS", rep), rep


def test_seek_splits_segments(clips, capsys):
    out, cap = clips
    x = read_wav(cap).data
    cut = int(7.6 * RATE)
    y = np.concatenate([x[:cut], x[30 * RATE:]])
    p = os.path.join(out, "seek.wav")
    write_f32(p, y)
    ev = os.path.join(out, "seek.json")
    with open(ev, "w") as f:
        # After a seek the pts is the new playback position; the offset is capture time.
        f.write('{"start_pts_100ns": 0, "events": [{"kind": "discontinuity", "offset": %d, '
                '"pts_100ns": 300000000, "stream": 1}]}' % cut)
    code, rep = run(p, out, capsys, ev)
    assert code == 0, rep
    assert "split at seek/switch 7.600 s" in rep
    assert "segment 2 (7.600-" in rep and "starts at reference 30.000 s" in rep
    assert "7.600 s  discontinuity" in rep
    assert "all channels bit-exact" in rep


def test_without_reference_silent_channels_are_notes(clips, capsys):
    out, cap = clips
    x = read_wav(cap).data.copy()
    x[:, 4] = 0
    p = os.path.join(out, "nosl.wav")
    write_f32(p, x)
    code = analyze.main([p])
    rep = capsys.readouterr().out
    assert code == 0, rep
    assert "NOTE output SL is silent (no reference" in rep
    # With a reference it stays a problem.
    code, rep = run(p, out, capsys)
    assert code == 1 and "output SL is silent" in rep and "source SL missing" in rep
