"""gen-clips: write audio-tap test clips (lossless master WAV + encodes) and MANIFEST.json."""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys

from .common import BEEP_FREQ, BEEP_LEN, ID_FREQ, LAYOUTS, synthesize, write_wav_pcm24

# codec key: (ffmpeg encoder args, containers, max channels or None)
CODECS = {
    "aac": (["-c:a", "aac", "-b:a", "{kbps}k"], ["mkv", "mp4"], None),
    "ac3": (["-c:a", "ac3"], ["mkv", "mp4"], 6),
    "eac3": (["-c:a", "eac3"], ["mkv", "mp4"], 6),
    "opus": (["-c:a", "libopus", "-b:a", "{kbps}k"], ["mkv", "mp4"], None),
    "vorbis": (["-c:a", "libvorbis", "-q:a", "6"], ["mkv"], None),
    "flac": (["-c:a", "flac"], ["mkv", "mp4"], None),
    "truehd": (["-c:a", "truehd", "-strict", "-2"], ["mkv"], 6),
}
LOSSLESS = {"flac", "truehd"}


def video_input(duration: float, fps: int = 25) -> list[str]:
    # Black video with one white frame at every whole second, aligned with the audio beeps.
    graph = (f"color=c=black:s=320x180:r={fps}:d={duration},"
             f"drawbox=x=0:y=0:w=iw:h=ih:color=white:t=fill:enable='eq(mod(n,{fps}),0)'")
    return ["-f", "lavfi", "-i", graph]


def encode(master: str, out: str, codec: str, layout: str, duration: float) -> tuple[bool, str]:
    args, _, _ = CODECS[codec]
    nch = len(LAYOUTS[layout][0])
    args = [a.format(kbps=64 * nch) for a in args]
    lay = ["-ch_layout", LAYOUTS[layout][1]]
    if codec == "opus" and layout == "5.1":
        # libopus accepts 5.1 with back speakers only: relabel side as back, no mixing.
        lay = ["-af", "channelmap=channel_layout=5.1"]
    cmd = ["ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i", master,
           *video_input(duration), "-map", "1:v", "-map", "0:a",
           "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
           *args, *lay, "-shortest", out]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        if os.path.exists(out):
            os.remove(out)
        return False, (r.stderr.strip().splitlines() or ["ffmpeg failed"])[-1]
    return True, ""


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(prog="gen-clips", description=__doc__)
    p.add_argument("outdir", help="output directory (keep it outside the repo)")
    p.add_argument("--duration", type=float, default=60.0, help="clip length in seconds (default 60)")
    p.add_argument("--rate", type=int, default=48000)
    p.add_argument("--layouts", default="2.0,5.1,7.1")
    p.add_argument("--codecs", default=",".join(CODECS))
    p.add_argument("--no-encode", action="store_true", help="write the master WAVs only")
    a = p.parse_args(argv)

    os.makedirs(a.outdir, exist_ok=True)
    manifest = {"version": 1, "rate": a.rate, "beep": {"freq": BEEP_FREQ, "length": BEEP_LEN,
                "every": 1.0, "video": "white frame at every whole second, rest black"},
                "id_freq": ID_FREQ, "clips": [], "skipped": []}
    for layout in a.layouts.split(","):
        names = LAYOUTS[layout][0]
        data, segs = synthesize(layout, a.duration, a.rate)
        dur = data.shape[0] / a.rate
        stem = f"tap-{layout.replace('.', '_')}"
        master = os.path.join(a.outdir, f"{stem}-master.wav")
        write_wav_pcm24(master, data, a.rate, names)
        base = {"layout": layout, "channels": names, "rate": a.rate, "duration": dur,
                "segments": segs, "master": os.path.basename(master)}
        manifest["clips"].append({**base, "file": os.path.basename(master), "codec": "pcm24",
                                  "container": "wav", "lossless": True})
        print(f"wrote {master}")
        if a.no_encode:
            continue
        for codec in a.codecs.split(","):
            _, containers, maxch = CODECS[codec]
            for cont in containers:
                out = os.path.join(a.outdir, f"{stem}-{codec}.{cont}")
                if maxch and len(names) > maxch:
                    why = f"{codec} encoder supports at most {maxch} channels"
                    ok = False
                else:
                    ok, why = encode(master, out, codec, layout, dur)
                if ok:
                    manifest["clips"].append({**base, "file": os.path.basename(out), "codec": codec,
                                              "container": cont, "lossless": codec in LOSSLESS})
                    print(f"wrote {out}")
                else:
                    manifest["skipped"].append({"file": os.path.basename(out), "reason": why})
                    print(f"skipped {out}: {why}", file=sys.stderr)
    with open(os.path.join(a.outdir, "MANIFEST.json"), "w") as f:
        json.dump(manifest, f, indent=2)
        f.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
