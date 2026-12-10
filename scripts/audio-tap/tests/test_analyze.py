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
    assert gen.main([out, "--duration", "24", "--layouts", "5.1", "--codecs", "flac"]) == 0
    cap = os.path.join(out, "cap.wav")
    subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-i",
                    os.path.join(out, "tap-5_1-flac.mkv"), "-map", "0:a", "-c:a", "pcm_f32le", cap],
                   check=True)
    yield out, cap
    if SCRATCH:
        shutil.rmtree(out, ignore_errors=True)


def write_f32(path, data, rate=RATE):
    # Re-encode through ffmpeg so the test WAV has the same header as a real float capture.
    raw = path + ".raw"
    data.astype("<f4").tofile(raw)
    subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-f", "f32le", "-ar", str(rate),
                    "-ch_layout", LAYOUTS["5.1"][1], "-i", raw, "-c:a", "pcm_f32le", path], check=True)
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
