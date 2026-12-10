"""Shared tables and a small WAV reader/writer (WAVE_FORMAT_EXTENSIBLE with channel mask)."""

from __future__ import annotations

import struct
from dataclasses import dataclass

import numpy as np

# Speaker bits of the WAVE_FORMAT_EXTENSIBLE channel mask, in bit order.
MASK_NAMES = ["FL", "FR", "FC", "LFE", "BL", "BR", "FLC", "FRC", "BC", "SL", "SR",
              "TC", "TFL", "TFC", "TFR", "TBL", "TBC", "TBR"]

LAYOUTS = {
    # name: (channel names in order, ffmpeg layout)
    "2.0": (["FL", "FR"], "stereo"),
    "5.1": (["FL", "FR", "FC", "LFE", "SL", "SR"], "5.1(side)"),
    "7.1": (["FL", "FR", "FC", "LFE", "BL", "BR", "SL", "SR"], "7.1"),
}

# Channel-ID tone per speaker. LFE is low so codecs keep it (AC-3 cuts LFE above 120 Hz).
ID_FREQ = {"FL": 500.0, "FR": 600.0, "FC": 700.0, "LFE": 60.0,
           "BL": 800.0, "BR": 900.0, "SL": 1000.0, "SR": 1100.0}

BEEP_FREQ = 3000.0
BEEP_LEN = 0.020
BEEP_AMP = 0.5
TONE_AMP = 0.3
SWEEP_AMP = 0.2
# Channels that ffmpeg and most decoders treat as interchangeable in 5.1 (back vs side).
EQUIVALENT = {("SL", "BL"), ("BL", "SL"), ("SR", "BR"), ("BR", "SR")}

_GUID_TAIL = b"\x00\x00\x10\x00\x80\x00\x00\xaa\x00\x38\x9b\x71"


def names_to_mask(names: list[str]) -> int:
    return sum(1 << MASK_NAMES.index(n) for n in names)


def mask_to_names(mask: int, channels: int) -> list[str]:
    names = [MASK_NAMES[i] if i < len(MASK_NAMES) else f"bit{i}"
             for i in range(32) if mask >> i & 1]
    if len(names) != channels:
        default = {1: ["FC"], 2: ["FL", "FR"], 6: LAYOUTS["5.1"][0], 8: LAYOUTS["7.1"][0]}
        names = default.get(channels, [f"ch{i}" for i in range(channels)])
    return names


@dataclass
class Wav:
    data: np.ndarray  # float64, shape (frames, channels), full scale = 1.0
    rate: int
    mask: int | None  # None when the file has no extensible header
    names: list[str]
    sample_format: str  # e.g. "float32", "pcm24"

    @property
    def channels(self) -> int:
        return self.data.shape[1]

    @property
    def duration(self) -> float:
        return self.data.shape[0] / self.rate


def read_wav(path: str) -> Wav:
    with open(path, "rb") as f:
        buf = f.read()
    if buf[:4] not in (b"RIFF", b"RF64") or buf[8:12] != b"WAVE":
        raise ValueError(f"{path}: not a WAV file")
    pos, fmt, data = 12, None, None
    while pos + 8 <= len(buf):
        cid, size = buf[pos:pos + 4], struct.unpack_from("<I", buf, pos + 4)[0]
        body = pos + 8
        if cid == b"fmt ":
            fmt = buf[body:body + size]
        elif cid == b"data":
            if size == 0xFFFFFFFF or body + size > len(buf):
                size = len(buf) - body
            data = buf[body:body + size]
        pos = body + size + (size & 1)
    if fmt is None or data is None:
        raise ValueError(f"{path}: missing fmt or data chunk")
    tag, ch, rate, _, align, bits = struct.unpack_from("<HHIIHH", fmt)
    mask = None
    if tag == 0xFFFE and len(fmt) >= 40:
        mask = struct.unpack_from("<I", fmt, 20)[0]
        tag = struct.unpack_from("<H", fmt, 24)[0]
    frames = len(data) // align
    raw = np.frombuffer(data[:frames * align], dtype=np.uint8)
    width = align // ch
    if tag == 3:
        arr = np.frombuffer(raw.tobytes(), dtype="<f4" if width == 4 else "<f8").astype(np.float64)
        sfmt = f"float{width * 8}"
    elif tag == 1:
        if width == 3:
            b = raw.reshape(-1, 3).astype(np.int32)
            v = (b[:, 0] | (b[:, 1] << 8) | (b[:, 2] << 16))
            v = np.where(v & 0x800000, v - 0x1000000, v)
            arr = v.astype(np.float64) / 2 ** 23
        elif width == 1:
            arr = (raw.astype(np.float64) - 128) / 128
        else:
            dt = {2: "<i2", 4: "<i4"}[width]
            arr = np.frombuffer(raw.tobytes(), dtype=dt).astype(np.float64) / 2 ** (8 * width - 1)
        sfmt = f"pcm{width * 8}"
    else:
        raise ValueError(f"{path}: unsupported WAV format tag {tag:#x}")
    arr = arr.reshape(-1, ch)
    names = mask_to_names(mask, ch) if mask else mask_to_names(0, ch)
    return Wav(arr, rate, mask, names, sfmt)


def write_wav_pcm24(path: str, data: np.ndarray, rate: int, names: list[str]) -> None:
    """24-bit PCM, WAVE_FORMAT_EXTENSIBLE, so lossless codecs can round-trip it bit-exactly."""
    ch = data.shape[1]
    q = np.clip(np.round(data * 2 ** 23), -2 ** 23, 2 ** 23 - 1).astype("<i4")
    payload = q.reshape(-1).view(np.uint8).reshape(-1, 4)[:, :3].tobytes()
    align = 3 * ch
    fmt = struct.pack("<HHIIHHHHI", 0xFFFE, ch, rate, rate * align, align, 24, 22, 24,
                      names_to_mask(names)) + struct.pack("<I", 1) + _GUID_TAIL
    with open(path, "wb") as f:
        f.write(b"RIFF" + struct.pack("<I", 4 + 8 + len(fmt) + 8 + len(payload) + (len(payload) & 1)))
        f.write(b"WAVE" + b"fmt " + struct.pack("<I", len(fmt)) + fmt)
        f.write(b"data" + struct.pack("<I", len(payload)) + payload)
        if len(payload) & 1:
            f.write(b"\0")


def segments(duration: float, nch: int) -> list[dict]:
    """Clip timeline: lead, per-channel ID slots, all-channel tones, sweep, tail."""
    segs = [{"name": "lead", "start": 0.0, "end": 1.0}]
    t = 1.0
    for i in range(nch):
        segs.append({"name": f"chanid:{i}", "start": t, "end": t + 1.5})
        t += 2.0
    rest = max(duration - t - 1.0, 2.0)
    segs.append({"name": "mix", "start": t, "end": t + rest / 2})
    segs.append({"name": "sweep", "start": t + rest / 2, "end": t + rest})
    segs.append({"name": "tail", "start": t + rest, "end": t + rest + 1.0})
    return segs


def synthesize(layout: str, duration: float, rate: int) -> tuple[np.ndarray, list[dict]]:
    names = LAYOUTS[layout][0]
    segs = segments(duration, len(names))
    total = segs[-1]["end"]
    n = int(round(total * rate))
    t = np.arange(n) / rate
    out = np.zeros((n, len(names)))

    def span(s):
        return slice(int(round(s["start"] * rate)), int(round(s["end"] * rate)))

    def fade(k):
        w = np.ones(k)
        r = min(int(0.005 * rate), k // 2)
        if r:
            ramp = 0.5 - 0.5 * np.cos(np.linspace(0, np.pi, r))
            w[:r], w[-r:] = ramp, ramp[::-1]
        return w

    for s in segs:
        sl = span(s)
        k = sl.stop - sl.start
        if s["name"].startswith("chanid:"):
            i = int(s["name"].split(":")[1])
            out[sl, i] += TONE_AMP * np.sin(2 * np.pi * ID_FREQ[names[i]] * t[sl]) * fade(k)
        elif s["name"] == "mix":
            for i, nm in enumerate(names):
                out[sl, i] += TONE_AMP * np.sin(2 * np.pi * ID_FREQ[nm] * t[sl]) * fade(k)
        elif s["name"] == "sweep":
            f0, f1, dur = 50.0, 16000.0, k / rate
            tt = np.arange(k) / rate
            ph = 2 * np.pi * f0 * dur / np.log(f1 / f0) * (np.exp(tt / dur * np.log(f1 / f0)) - 1)
            for i in range(len(names)):
                if names[i] == "LFE":
                    continue  # codecs low-pass LFE at ~120 Hz; keep it to its ID tone only
                # Per-channel phase offset keeps channels distinct for the SNR check.
                out[sl, i] += SWEEP_AMP * np.sin(ph + i * 0.7) * fade(k)
    bl = int(round(BEEP_LEN * rate))
    beep = BEEP_AMP * np.sin(2 * np.pi * BEEP_FREQ * np.arange(bl) / rate) * np.hanning(bl)
    keep = [i for i, nm in enumerate(names) if nm != "LFE"]
    for sec in range(int(total)):
        a = sec * rate
        if a + bl <= n:
            out[a:a + bl, keep] += beep[:, None]
    return out, segs
