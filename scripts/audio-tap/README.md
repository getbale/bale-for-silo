# Audio tap: test clips and analyzer

PC-side tools to judge a Bale debug audio-tap capture (float32 WAV + JSON event log) without listening.
Python via uv; ffmpeg/ffprobe on PATH. Run everything from this directory.

## 1. Generate test clips

    uv run gen-clips <out-dir>                 # 60 s; 2.0, 5.1, 7.1; all codecs
    uv run gen-clips <out-dir> --duration 30 --layouts 5.1 --codecs flac,ac3

Keep `<out-dir>` outside the repo (never commit media). Per layout it writes `tap-<layout>-master.wav`
(24-bit PCM, WAVE_FORMAT_EXTENSIBLE) plus AAC, AC-3, E-AC-3, Opus, Vorbis, FLAC and TrueHD in MKV
(and MP4 where valid), each with a 320x180 video track, and `MANIFEST.json` (file, codec, layout,
channels, rate, segment timings, encodes that were skipped and why). AC-3, E-AC-3 and ffmpeg's TrueHD
encoder stop at 6 channels, so they have no 7.1 clip. Opus 5.1 is labelled with back speakers
(libopus only takes that layout). The analyzer maps output channels to source channels by exact name
first and uses back/side as the same speakers only for a source channel no output carries by name.

Timeline: 1 s lead, then each channel alone for 1.5 s (+0.5 s pause) with its ID tone
(FL 500, FR 600, FC 700, LFE 60, BL 800, BR 900, SL 1000, SR 1100 Hz), then all channels with their
tones together, then a log sweep 50 Hz-16 kHz (not on LFE), then 1 s tail. A 20 ms 3 kHz beep sits on
every whole second (all channels but LFE), and the video shows a white frame at the same instants.

## 2. Take a capture

Play a clip in Bale, then:

    scripts/bale-debug.sh audio-tap pre|post <seconds> <out-prefix>

This saves `<out-prefix>.wav` and `<out-prefix>.json`.

## 3. Analyze

    uv run analyze <out-prefix>.wav --manifest <out-dir>/MANIFEST.json --clip tap-5_1-ac3.mkv
    uv run analyze <out-prefix>.wav                  # no reference

`<out-prefix>.json` is picked up automatically when it sits next to the WAV (`--events` overrides).
The first line is `VERDICT: OK` or `VERDICT: PROBLEMS FOUND (n)` followed by the problems; exit code
0 = OK, 1 = problems, 2 = unreadable input. Sections: FORMAT, TIMING (capture start in clip time by
cross-correlation, beep drift and spacing), CHANNEL MAP (which source tone each output carries),
LEVELS (rms/peak; with a reference also level, SNR and bit-exact), GAPS AND CLICKS (with events
within 100 ms; "full" is left out there), EVENTS.

Output channels without a source channel (BL/BR when Bale outputs a 5.1(side) source as 7.1) are listed
as "unused (silent)"; sound on one is a problem. A peak above 0 dBFS is a problem ("clips").

A 5.1(side) source whose SL/SR come out on BL/BR of a 7.1 output, with SL/SR silent, passes as
"ok (5.1-to-7.1 policy)" with a NOTE: FFmpeg labels 5.1 as the "back" layout (0x3F), so that is where
Bale's 7.1 output puts the surrounds today. ITU 5.1 places them at the side; the placement is an open
policy question, not a fault.

A stereo capture of a source with more channels (Media Foundation decodes Dolby 5.1 to stereo) gets a
DOWNMIX section instead of the channel map and reference comparison: the measured gain of each source
channel in each output (from the ID-tone segments) next to the standard Lo/Ro matrix
(L = FL + 0.707 FC + 0.707 SL/BL, R likewise, LFE usually dropped). Only a source channel on the wrong
side, an off-centre FC, or a source missing from both outputs is a problem.

Event log: any JSON; `events` is read as a list of objects with a `kind`. An event's time is its
`offset` (frame in the WAV) / rate; without one, `pts_100ns - start_pts_100ns` (or `pts_100ns` as time
since capture start). After a seek the pts is the new playback position, so the offset is what ties an
event to the audio.

Discontinuity and switch events split the capture into segments. Beep timing is checked per segment
(the jump across a boundary is not drift), and with a reference each segment is aligned on its own
("segment 2 starts at reference 30.000 s") and compared per segment; 10 ms on either side of a
boundary is left out of the comparison. A click or gap within 10 ms of a boundary is listed as
"at seek/switch", not as a problem.

Without a reference the analyzer still reports format, gaps, clicks, levels, beep spacing and the
channel map. The source layout is then unknown, so silent outputs and channels without an ID tone are
NOTEs, not problems. A capture that holds only the sweep has no ID tones, so no channel map.

## Self-test

    uv run pytest
