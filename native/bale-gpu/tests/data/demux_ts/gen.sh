#!/bin/bash
# Small MPEG-TS/M2TS clips for bale_gpu's demux_ts unit tests (testsrc2 + sine, made here with
# ffmpeg; tsedit.py builds the Blu-ray TrueHD + AC-3 core PID and the re-cut access-unit clips).
set -eu
cd "$(dirname "$0")"
X=(-y -v error -threads 1 -fflags +bitexact)
V=(-f lavfi -i testsrc2=size=64x64:rate=25:duration=2)
A=(-f lavfi -i sine=frequency=440:sample_rate=48000:duration=2)
H264=(-c:v libx264 -preset veryfast -g 10 -bf 2 -pix_fmt yuv420p -x264-params bitexact=1)
M2TS=(-f mpegts -mpegts_m2ts_mode 1)
ffmpeg "${X[@]}" "${V[@]}" "${A[@]}" -map 0 -map 1 "${H264[@]}" -c:a aac -b:a 32k -ac 1 ts_h264_aac.ts
ffmpeg "${X[@]}" "${V[@]}" "${A[@]}" -map 0 -map 1 -c:v libx265 -preset ultrafast \
  -x265-params "log-level=error:keyint=10:bframes=2" -pix_fmt yuv420p -c:a ac3 -b:a 64k -ac 1 ts_hevc_ac3.ts
ffmpeg "${X[@]}" "${V[@]}" "${A[@]}" -map 0 -map 1 "${H264[@]}" -c:a ac3 -b:a 64k -ac 1 "${M2TS[@]}" m2ts_h264_ac3.m2ts
# Blu-ray style TrueHD with its AC-3 core in the same PID (stream_id_extension 0x72/0x76).
ffmpeg "${X[@]}" "${V[@]}" "${A[@]}" -map 0 -map 1 -map 1 "${H264[@]}" -strict -2 -c:a:0 truehd -c:a:1 ac3 \
  -b:a:1 64k -ac 2 -metadata:s:a:0 language=eng "${M2TS[@]}" _thd_split.m2ts
python3 -I tsedit.py thdcore _thd_split.m2ts m2ts_truehd_core.m2ts
rm -f _thd_split.m2ts
# First timestamp 3 s before the 33-bit wrap: timestamps before it become negative.
ffmpeg "${X[@]}" "${V[@]}" "${A[@]}" -map 0 -map 1 "${H264[@]}" -c:a aac -b:a 32k -ac 1 \
  -output_ts_offset 95441 ts_wrap.ts
# Access units re-cut: three per PES, and PES boundaries 100 bytes into each access unit.
python3 -I tsedit.py regroup merge 3 ts_h264_aac.ts ts_au_merge3.ts
python3 -I tsedit.py regroup straddle 100 ts_h264_aac.ts ts_au_straddle.ts
# Millisecond timestamps remuxed (30 fps as 2970/3060-tick steps) with 44.1 kHz AAC: FFmpeg's end-of-file
# estimate rounds the frame durations its own way (r_frame_rate, AV_ROUND_DOWN).
ffmpeg "${X[@]}" -f lavfi -i testsrc2=size=64x64:rate=30:duration=3 \
  -f lavfi -i sine=frequency=440:sample_rate=44100:duration=3 -map 0 -map 1 \
  -c:v libx264 -preset veryfast -g 15 -bf 2 -pix_fmt yuv420p -x264-params bitexact=1 -c:a aac -b:a 32k -ac 1 _ms.mkv
ffmpeg "${X[@]}" -i _ms.mkv -map 0 -c copy -f mpegts ts_ms_jitter_aac44.ts
rm -f _ms.mkv
ls -l
