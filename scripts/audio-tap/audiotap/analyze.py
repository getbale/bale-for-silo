"""analyze: judge a Bale audio-tap capture (WAV + optional JSON event log) and print a text report.

Exit code: 0 = OK, 1 = problems found, 2 = could not analyze (bad input).
"""

from __future__ import annotations

import argparse
import json
import os
import sys

import numpy as np

from .common import BEEP_FREQ, BEEP_LEN, EQUIVALENT, ID_FREQ, read_wav, segments

SILENT_DB = -60.0
LOUD_DB = -40.0
WIN = 0.010
MAX_GAP = 0.300
EVENT_WINDOW = 0.100
SNR_MIN_DB = 10.0
DRIFT_MAX_MS = 2.0
JITTER_MAX_MS = 2.0


def db(x):
    return 20 * np.log10(np.maximum(x, 1e-12))


def fft_filter(x: np.ndarray, rate: int, lo: float, hi: float) -> np.ndarray:
    spec = np.fft.rfft(x, axis=0)
    f = np.fft.rfftfreq(x.shape[0], 1 / rate)
    spec[(f < lo) | (f > hi)] = 0
    return np.fft.irfft(spec, n=x.shape[0], axis=0)


def xcorr_lag(a: np.ndarray, b: np.ndarray) -> int:
    """Lag L maximizing sum a[n] * b[n + L] (position of a inside b)."""
    n = len(a) + len(b) - 1
    size = 1 << (n - 1).bit_length()
    c = np.fft.irfft(np.conj(np.fft.rfft(a, size)) * np.fft.rfft(b, size), size)
    c = np.concatenate([c[-(len(a) - 1):], c[:len(b)]]) if len(a) > 1 else c[:len(b)]
    return int(np.argmax(c)) - (len(a) - 1)


def find_beeps(mono: np.ndarray, rate: int) -> np.ndarray:
    bl = int(round(BEEP_LEN * rate))
    tmpl = np.sin(2 * np.pi * BEEP_FREQ * np.arange(bl) / rate) * np.hanning(bl)
    band = fft_filter(mono, rate, BEEP_FREQ - 400, BEEP_FREQ + 400)
    size = 1 << (len(band) + bl - 1).bit_length()
    corr = np.fft.irfft(np.fft.rfft(band, size) * np.conj(np.fft.rfft(tmpl, size)), size)[:len(band)]
    env = np.abs(corr)
    # Envelope over one carrier period so the peak does not depend on phase.
    k = max(1, int(rate / BEEP_FREQ))
    env = np.convolve(env, np.ones(k) / k, mode="same")
    expected = 0.5 * np.sum(tmpl ** 2) * 0.25  # a beep at a quarter of its nominal level
    if env.max() < expected:
        return np.array([])
    thr = 0.5 * np.percentile(env[env > expected], 90) if np.any(env > expected) else expected
    peaks, last = [], -rate
    for i in np.flatnonzero((env[1:-1] > thr) & (env[1:-1] >= env[:-2]) & (env[1:-1] >= env[2:])) + 1:
        if i - last < rate // 2:
            if env[i] > env[last]:
                peaks[-1], last = i, i
            continue
        peaks.append(i)
        last = i
    return np.array(peaks) / rate


def tone_power(x: np.ndarray, rate: int) -> dict[str, float]:
    spec = np.abs(np.fft.rfft(x * np.hanning(len(x)))) ** 2
    f = np.fft.rfftfreq(len(x), 1 / rate)
    out = {}
    for name, fr in ID_FREQ.items():
        out[name] = float(spec[(f > fr - 3) & (f < fr + 3)].sum())
    return out


def window_rms(x: np.ndarray, rate: int) -> np.ndarray:
    w = int(WIN * rate)
    n = len(x) // w
    return np.sqrt(np.mean(x[:n * w].reshape(n, w) ** 2, axis=1))


def find_gaps(x: np.ndarray, rate: int) -> list[tuple[float, float]]:
    """Silent runs up to MAX_GAP long with loud signal on both sides (the clips' own pauses are longer)."""
    r = db(window_rms(x, rate))
    silent = r < SILENT_DB
    loud = r > LOUD_DB
    out, i = [], 0
    while i < len(silent):
        if silent[i]:
            j = i
            while j < len(silent) and silent[j]:
                j += 1
            if i > 0 and j < len(silent) and loud[i - 1] and loud[j] and (j - i) * WIN <= MAX_GAP:
                out.append((i * WIN, (j - i) * WIN))
            i = j
        else:
            i += 1
    return out


def find_clicks(x: np.ndarray, rate: int) -> list[tuple[float, float]]:
    """Second-difference spikes far above the local signal curvature."""
    e = np.abs(np.diff(x, 2))
    blk = max(1, int(0.005 * rate))
    n = len(e) // blk
    if n < 3:
        return []
    med = np.median(e[:n * blk].reshape(n, blk), axis=1)
    scale = np.maximum(np.maximum(med, np.roll(med, 1)), np.roll(med, -1))
    scale = np.repeat(scale, blk)
    e = e[:n * blk]
    hits = np.flatnonzero((e > 12 * scale) & (e > 0.02))
    out, last = [], -rate
    for h in hits:
        if h - last > 0.02 * rate:
            out.append(((h + 1) / rate, float(e[h])))
        last = h
    return out


def load_events(path: str | None, rate: int = 0) -> tuple[list[dict], str]:
    if not path:
        return [], ""
    with open(path) as f:
        doc = json.load(f)
    evs = doc.get("events", []) if isinstance(doc, dict) else doc
    start = None
    if isinstance(doc, dict):
        for k in ("start_pts_100ns", "capture_start_pts_100ns"):
            if isinstance(doc.get(k), (int, float)):
                start = doc[k]
    out, by_offset = [], 0
    for e in evs if isinstance(evs, list) else []:
        # The tap logs every copied write as a "block" event: bookkeeping, not something that happened.
        if isinstance(e, dict) and e.get("kind") == "block":
            continue
        if not (isinstance(e, dict) and "kind" in e):
            continue
        # The frame offset is capture time; after a seek the pts is the new playback position instead.
        if rate and isinstance(e.get("offset"), (int, float)) and not isinstance(e.get("offset"), bool):
            out.append({**e, "t": e["offset"] / rate})
            by_offset += 1
        elif isinstance(e.get("pts_100ns"), (int, float)):
            out.append({**e, "t": (e["pts_100ns"] - (start or 0)) / 1e7})
    if by_offset == len(out):
        note = "event times from their frame offset"
    elif start is not None:
        note = "event times from offset, else relative to start_pts_100ns"
    else:
        note = "event times from offset, else pts taken as seconds from capture start"
    return out, note


BOUNDARY_KINDS = ("discontinuity", "switch")
BOUNDARY_WINDOW = 0.010
SEGMENT_MIN = 0.5


def boundaries(events, duration):
    """Capture times where playback jumped (seek, flush, track switch)."""
    out = []
    for e in events:
        if e["kind"] in BOUNDARY_KINDS and 0 < e["t"] < duration and \
                not any(abs(e["t"] - b) < 1e-3 for b in out):
            out.append(e["t"])
    return sorted(out)


def at_boundary(bounds, t, dur=0.0):
    return any(t - BOUNDARY_WINDOW <= b <= t + dur + BOUNDARY_WINDOW for b in bounds)


def near(events, t, dur=0.0):
    # "full" marks the capture's end, not something that disturbed the audio: EVENTS lists it, near events don't.
    return [e for e in events if e["kind"] != "full" and t - EVENT_WINDOW <= e["t"] <= t + dur + EVENT_WINDOW]


def map_outputs(out_names: list[str], src_names: list[str]) -> dict[str, str]:
    """Output channel -> the source channel it should carry: exact names first, then back/side equivalents
    for source channels no output carries by name (Opus 5.1 is labelled with back speakers). Outputs
    missing from the result have no source channel (e.g. BL/BR of a 7.1 output for a 5.1(side) source)."""
    m = {n: n for n in out_names if n in src_names}
    for src in src_names:
        if src in m.values():
            continue
        for a, b in sorted(EQUIVALENT):
            if a == src and b in out_names and b not in m:
                m[b] = src
                break
    return m


def five1_on_back(x, names, src_names, rate) -> bool:
    """True when a 5.1(side) source (SL/SR, no BL/BR) reached a 7.1 output with its surrounds on BL/BR and
    SL/SR silent: the 5.1-to-7.1 placement FFmpeg's 'back' labelling gives (policy question, not a fault)."""
    if not ({"SL", "SR"} <= set(src_names) and not {"BL", "BR"} & set(src_names)
            and {"BL", "BR", "SL", "SR"} <= set(names)):
        return False
    for out, src, side in (("BL", "SL", "SL"), ("BR", "SR", "SR")):
        tp = tone_power(x[:, names.index(out)], rate)
        if max(tp, key=tp.get) != src:
            return False
        if np.sqrt(np.mean(x[:, names.index(side)] ** 2)) >= 10 ** (-70 / 20):
            return False
    return True


# Standard Lo/Ro downmix: output -> {source: gain}. LFE is usually dropped.
LORO = {
    "FL": {"FL": 1.0, "FC": 0.707, "SL": 0.707, "BL": 0.707},
    "FR": {"FR": 1.0, "FC": 0.707, "SR": 0.707, "BR": 0.707},
}
LEFT_SRC = {"FL", "SL", "BL"}
RIGHT_SRC = {"FR", "SR", "BR"}
MISSING_DB = -40.0
SIDE_DB = 6.0


def downmix_gains(x, names, ref, pieces, segs, rate):
    """Measured gain (linear) of each source channel in each output channel, from the ID-tone segments:
    band-limited rms of the output over the source's solo segment / that of the source in the reference."""
    gains = {}
    for i, src in enumerate(ref.names):
        seg = next((sg for sg in segs if sg["name"] == f"chanid:{i}"), None)
        if seg is None:
            continue
        a, b = int((seg["start"] + 0.1) * rate), int((seg["end"] - 0.1) * rate)
        piece = next(((pa, pb, lag) for pa, pb, lag in pieces
                      if lag is not None and pa <= a - lag and b - lag <= pb), None)
        if piece is None:
            continue
        ca, cb = a - piece[2], b - piece[2]
        f = ID_FREQ[src]
        rr = np.sqrt(np.mean(fft_filter(ref.data[a:b, i], rate, f - 20, f + 20) ** 2))
        if rr <= 0:
            continue
        gains[src] = {n: float(np.sqrt(np.mean(fft_filter(x[ca:cb, j], rate, f - 20, f + 20) ** 2)) / rr)
                      for j, n in enumerate(names)}
    return gains


def fmt_events(evs):
    return "; near events: " + ", ".join(f"{e['kind']}@{e['t']:.3f}s" for e in evs) if evs else ""


def analyze(capture: str, events_path: str | None, ref_path: str | None,
            manifest_path: str | None, clip: str | None) -> tuple[list[str], list[str]]:
    cap = read_wav(capture)
    x, rate, names = cap.data, cap.rate, cap.names
    lines, problems, notes = [], [], []
    events, ev_note = load_events(events_path, rate)
    bounds = boundaries(events, x.shape[0] / rate)
    cuts = [0] + [int(round(b * rate)) for b in bounds] + [x.shape[0]]
    pieces = [(a, b) for a, b in zip(cuts[:-1], cuts[1:]) if b > a]

    lines.append("FORMAT")
    mask = f"{cap.mask:#x}" if cap.mask is not None else "none (plain WAV header)"
    lines.append(f"  {cap.channels} ch [{' '.join(names)}], {rate} Hz, {cap.sample_format}, "
                 f"mask {mask}, {cap.duration:.3f} s ({x.shape[0]} frames)")

    expected_names = None
    entry = None
    if manifest_path:
        with open(manifest_path) as f:
            man = json.load(f)
        entry = None
        want = clip or (os.path.basename(ref_path) if ref_path else None)
        for c in man.get("clips", []):
            if want in (c.get("file"), c.get("master")):
                entry = c
                break
        if entry is None:
            raise ValueError(f"clip {want!r} not in manifest")
        expected_names = entry["channels"]
        if not ref_path:
            ref_path = os.path.join(os.path.dirname(manifest_path), entry["master"])
        lines.append(f"  clip: {entry['file']} ({entry['codec']}, {entry['layout']}, "
                     f"lossless={entry['lossless']})")

    ref = None
    if ref_path:
        ref = read_wav(ref_path)
        expected_names = expected_names or ref.names
        if ref.rate != rate:
            problems.append(f"sample rate {rate} Hz differs from reference {ref.rate} Hz "
                            "(reference comparison skipped)")
            ref = None

    nonlfe = [i for i, n in enumerate(names) if n != "LFE"] or list(range(cap.channels))
    mono = x[:, nonlfe].sum(axis=1)

    # Timing (per segment: a seek or switch restarts the timeline)
    lines.append("TIMING" + (f" ({len(pieces)} segments, split at seek/switch "
                             f"{', '.join(f'{b:.3f} s' for b in bounds)})" if len(pieces) > 1 else ""))
    rmono = None
    if ref is not None:
        rmono = ref.data[:, [i for i, n in enumerate(ref.names) if n != "LFE"]].sum(axis=1)
    lags = []  # per piece: reference sample at capture sample a (as lag: ref index = capture index + lag)
    start_clip = None
    all_beeps = find_beeps(mono, rate)
    for k, (a, b) in enumerate(pieces):
        tag = f"  segment {k + 1} ({a / rate:.3f}-{b / rate:.3f} s): " if len(pieces) > 1 else "  "
        lag = None
        if rmono is not None:
            if (b - a) / rate >= SEGMENT_MIN:
                lag = xcorr_lag(mono[a:b], rmono) - a
                ref_at = (a + lag) / rate
                lines.append(tag + (f"starts at reference {ref_at:.3f} s" if len(pieces) > 1 else
                                    f"capture sample 0 = reference time {lag / rate:+.4f} s") +
                             " (cross-correlation with the reference)")
            else:
                notes.append(f"segment {k + 1} is shorter than {SEGMENT_MIN} s: not aligned or compared")
        lags.append(lag)
        if k == 0 and lag is not None:
            start_clip = lag / rate
        beeps = np.array([t for t in all_beeps if a / rate + 0.025 <= t <= b / rate - 0.025])
        if len(beeps) < 2:
            lines.append(tag + f"beeps: {len(beeps)} found (need 2+ for timing)")
            if len(pieces) == 1 or (b - a) / rate >= 3:
                notes.append("too few beeps for timing checks" + (f" in segment {k + 1}" if len(pieces) > 1 else ""))
            continue
        if lag is None:
            frac = beeps[0] - np.floor(beeps[0])
            if rmono is None:
                lines.append(tag + f"no reference: first beep at {beeps[0]:.4f} s, so capture sample 0 = "
                             f"whole second {-frac:+.4f} s (modulo 1 s)")
            base = -frac
        else:
            base = lag / rate
        ct = beeps + base
        err = (ct - np.round(ct)) * 1000
        intervals = np.diff(beeps)
        jitter = np.max(np.abs(intervals - np.round(intervals))) * 1000
        slope = np.polyfit(beeps, err, 1)[0] if len(beeps) >= 3 else 0.0
        drift = slope * (beeps[-1] - beeps[0])
        lines.append(tag + f"beeps: {len(beeps)} found; offset vs whole seconds: first {err[0]:+.2f} ms, "
                     f"last {err[-1]:+.2f} ms; drift {drift:+.2f} ms over {beeps[-1] - beeps[0]:.1f} s "
                     f"({slope * 1000:+.0f} ppm); worst interval error {jitter:.2f} ms")
        where = f" in segment {k + 1}" if len(pieces) > 1 else " across the capture"
        if abs(drift) > DRIFT_MAX_MS:
            problems.append(f"timing drift {drift:+.2f} ms{where}")
        if jitter > JITTER_MAX_MS:
            bad = int(np.argmax(np.abs(intervals - np.round(intervals))))
            t = beeps[bad + 1]
            problems.append(f"beep spacing off by {jitter:.2f} ms between {beeps[bad]:.3f} s and "
                            f"{t:.3f} s{fmt_events(near(events, beeps[bad], t - beeps[bad]))}")

    exp = expected_names or names
    downmix = ref is not None and cap.channels == 2 and len(exp) > 2
    mapping = map_outputs(names, exp)
    back_policy = not downmix and five1_on_back(x, names, exp, rate)
    if back_policy:
        mapping = {k: v for k, v in mapping.items() if k not in ("SL", "SR")}
        mapping.update(BL="SL", BR="SR")
        notes.append("5.1-to-7.1 policy: the source's SL/SR play on output BL/BR (FFmpeg labels 5.1 as the "
                     "'back' layout 0x3F; ITU 5.1 puts the surrounds at the side). Accepted for now, not an error")

    # Channel map
    lines.append("CHANNEL MAP (source by ID tone)" + (": skipped, stereo downmix (see DOWNMIX)" if downmix else ""))
    found = {}
    for i, n in enumerate(names) if not downmix else []:
        tp = tone_power(x[:, i], rate)
        best = max(tp, key=tp.get)
        total = np.sum(x[:, i] ** 2) * len(x) + 1e-30
        others = sorted((v for k, v in tp.items() if k != best), reverse=True)
        if tp[best] < 1e-6 * total or (others and tp[best] < 10 * others[0] and tp[best] < 1e-3 * total):
            lines.append(f"  {n:>3}: no ID tone" + ("" if n in mapping else " (no source channel)"))
            found[n] = None
            continue
        also = [k for k, v in tp.items() if k != best and v > tp[best] / 16]
        found[n] = best
        want = mapping.get(n)
        if best == want:
            status = "ok" if best == n else ("ok (5.1-to-7.1 policy)" if back_policy else "ok (back/side equivalent)")
        elif want is None and (best, n) in EQUIVALENT and best not in names and best not in mapping.values():
            status = "ok (back/side equivalent)"
        else:
            status = "WRONG"
        lines.append(f"  {n:>3} <- {best}  {status}" + (f"  (also {', '.join(also)})" if also else ""))
        if status == "WRONG":
            problems.append(f"channel map: output {n} carries {best}")
        if also:
            problems.append(f"channel map: output {n} also carries {', '.join(also)} (mixing/crosstalk)")
    if downmix:
        pass
    elif any(v is not None for v in found.values()):
        got = set(v for v in found.values() if v)
        for n in exp:
            if n not in got:
                msg = f"channel map: source {n} missing from every output channel"
                (problems if expected_names else notes).append(
                    msg if expected_names else f"no ID tone on output {n} (no reference: source layout unknown)")
    else:
        notes.append("no channel-ID tones found (capture outside the tone segments?)")

    # Levels and reference comparison
    lines.append("LEVELS" + (" / vs REFERENCE" if ref is not None and not downmix else ""))
    aligned = None
    if ref is not None and not downmix:
        aligned = np.zeros_like(x)
        covered = np.zeros(len(x), bool)
        cols = {n: i for i, n in enumerate(ref.names)}
        for (a, b), lag in zip(pieces, lags):
            if lag is None:
                continue
            rs, re_ = max(a + lag, 0), min(b + lag, len(ref.data))
            if re_ <= rs:
                continue
            covered[rs - lag:re_ - lag] = True
            for i, n in enumerate(names):
                src = cols.get(mapping.get(n))
                if src is not None:
                    aligned[rs - lag:re_ - lag, i] = ref.data[rs:re_, src]
        # Leave the samples right at a seek/switch out of the comparison.
        edge = int(BOUNDARY_WINDOW * rate)
        for c in cuts[1:-1]:
            covered[max(c - edge, 0):c + edge] = False
        if not covered.all():
            notes.append(f"{(~covered).sum() / rate:.3f} s of the capture not compared with the reference "
                         "(beyond it, at a seek/switch, or in a short segment)")
    exact_all = True
    for i, n in enumerate(names):
        rms, peak = np.sqrt(np.mean(x[:, i] ** 2)), np.max(np.abs(x[:, i]))
        line = f"  {n:>3}: rms {db(rms):6.1f} dBFS, peak {db(peak):6.1f} dBFS"
        silent = rms < 10 ** (-70 / 20)
        unused = not downmix and n not in mapping
        if peak > 1.0:
            problems.append(f"output {n} clips: peak {db(peak):+.1f} dBFS")
        if unused and silent:
            lines.append(line + ", unused (silent): no source channel")
            continue
        if unused:
            problems.append(f"output {n} carries sound but has no source channel")
        elif silent:
            if expected_names:
                problems.append(f"output {n} is silent")
            else:
                notes.append(f"output {n} is silent (no reference: source layout unknown)")
        if aligned is not None and not unused:
            diff = (x[:, i] - aligned[:, i])[covered]
            if covered.any() and np.max(np.abs(diff)) == 0 and np.any(aligned[covered, i]):
                line += ", bit-exact"
            else:
                exact_all = False
                lo, hi = (20, 120) if n == "LFE" else (40, 14000)
                parts = []
                for k, (a, b) in enumerate(pieces):
                    m = covered[a:b]
                    if not m.any():
                        continue
                    fx = fft_filter(x[a:b, i], rate, lo, hi)[m]
                    fr = fft_filter(aligned[a:b, i], rate, lo, hi)[m]
                    snr = 10 * np.log10(max(np.sum(fr ** 2), 1e-30) / max(np.sum((fx - fr) ** 2), 1e-30))
                    lvl = db(np.sqrt(np.mean(fx ** 2))) - db(np.sqrt(np.mean(fr ** 2)))
                    parts.append((k, snr, lvl))
                    if snr < SNR_MIN_DB:
                        where = f" in segment {k + 1}" if len(pieces) > 1 else ""
                        problems.append(f"output {n}: SNR {snr:.1f} dB vs reference{where} "
                                        f"(< {SNR_MIN_DB:.0f} dB)")
                for k, snr, lvl in parts:
                    seg = f" seg {k + 1}:" if len(pieces) > 1 else ""
                    line += f",{seg} level {lvl:+.2f} dB vs ref, SNR {snr:5.1f} dB"
                line += f" ({lo}-{hi} Hz), max diff {np.max(np.abs(diff)) if diff.size else 0:.2e}"
        lines.append(line)
    if aligned is not None and exact_all:
        lines.append("  all channels bit-exact with the reference")

    if downmix:
        lines.append(f"DOWNMIX ({len(exp)} ch source -> stereo; measured gain dB per source, Lo/Ro in brackets)")
        segs = entry["segments"] if entry else segments(ref.duration, ref.channels)
        gains = downmix_gains(x, names, ref, [(a, b, lag) for (a, b), lag in zip(pieces, lags)], segs, rate)
        if not gains:
            notes.append("downmix gains not measured (the capture misses the ID-tone segments)")
        for src, g in gains.items():
            parts = []
            for n in names:
                e = LORO.get(n, {}).get(src)
                parts.append(f"{n} {db(g[n]):6.1f}" + (f" [{db(e):5.1f}]" if e else " [  -  ]"))
            lines.append(f"  {src:>3} -> " + ", ".join(parts))
            lv, rv = db(g.get("FL", 0.0)), db(g.get("FR", 0.0))
            if src == "LFE":
                continue
            if max(lv, rv) < MISSING_DB:
                problems.append(f"downmix: source {src} missing from both outputs")
            elif src in LEFT_SRC and rv > lv + SIDE_DB:
                problems.append(f"downmix: source {src} is on the right ({lv:.1f} dB L, {rv:.1f} dB R)")
            elif src in RIGHT_SRC and lv > rv + SIDE_DB:
                problems.append(f"downmix: source {src} is on the left ({lv:.1f} dB L, {rv:.1f} dB R)")
            elif src == "FC" and abs(lv - rv) > SIDE_DB:
                problems.append(f"downmix: source FC is off-centre ({lv:.1f} dB L, {rv:.1f} dB R)")
        if "LFE" in gains:
            lines.append("  (LFE is usually dropped in Lo/Ro)")

    # Gaps and clicks
    lines.append("GAPS AND CLICKS")
    gaps = []
    for i, n in enumerate(names):
        for t, d in find_gaps(x[:, i], rate):
            gaps.append((t, d, n))
    merged = {}
    for t, d, n in sorted(gaps):
        key = next((k for k in merged if abs(k - t) < 0.05), None)
        if key is None:
            merged[t] = [d, [n]]
        else:
            merged[key][0] = max(merged[key][0], d)
            merged[key][1].append(n)
    for t, (d, chs) in sorted(merged.items()):
        msg = (f"gap (silence) at {t:.3f} s for {d * 1000:.0f} ms on {' '.join(chs)}"
               f"{fmt_events(near(events, t, d))}")
        if at_boundary(bounds, t, d):
            lines.append("  " + msg + " (at seek/switch)")
        else:
            lines.append("  " + msg)
            problems.append(msg)
    clicks = {}
    for i, n in enumerate(names):
        for t, mag in find_clicks(x[:, i], rate):
            key = next((k for k in clicks if abs(k - t) < 0.02), None)
            if key is None:
                clicks[t] = [mag, [n]]
            else:
                clicks[key][0] = max(clicks[key][0], mag)
                clicks[key][1].append(n)
    for t, (mag, chs) in sorted(clicks.items()):
        msg = (f"click (discontinuity {mag:.3f}) at {t:.4f} s on {' '.join(chs)}"
               f"{fmt_events(near(events, t))}")
        if at_boundary(bounds, t):
            lines.append("  " + msg + " (at seek/switch)")
        else:
            lines.append("  " + msg)
            problems.append(msg)
    if not merged and not clicks:
        lines.append("  none found")

    if events_path:
        lines.append(f"EVENTS ({len(events)} with kind + pts_100ns; {ev_note})")
        for e in events[:50]:
            lines.append(f"  {e['t']:9.3f} s  {e['kind']}")
        if len(events) > 50:
            lines.append(f"  ... {len(events) - 50} more")
    for n in notes:
        lines.append(f"NOTE {n}")
    return lines, problems


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(prog="analyze", description=__doc__,
                                formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("capture", help="captured WAV (e.g. <out-prefix>.wav from bale-debug.sh audio-tap)")
    p.add_argument("--events", help="JSON event log (<out-prefix>.json)")
    p.add_argument("--ref", help="reference master WAV")
    p.add_argument("--manifest", help="MANIFEST.json from gen-clips (finds the master for --clip)")
    p.add_argument("--clip", help="clip file name from the manifest that was played")
    a = p.parse_args(argv)
    if a.events is None:
        guess = os.path.splitext(a.capture)[0] + ".json"
        a.events = guess if os.path.exists(guess) else None
    try:
        lines, problems = analyze(a.capture, a.events, a.ref, a.manifest, a.clip)
    except (OSError, ValueError, KeyError, json.JSONDecodeError) as e:
        print(f"VERDICT: ERROR {e}")
        return 2
    if problems:
        print(f"VERDICT: PROBLEMS FOUND ({len(problems)})")
        for pr in problems:
            print(f"  - {pr}")
    else:
        print("VERDICT: OK")
    print("\n".join(lines))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
