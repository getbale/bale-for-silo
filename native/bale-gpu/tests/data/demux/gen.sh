#!/bin/bash
# Small synthetic Matroska/WebM fixtures for bale_gpu's demuxer A/B (tests/demux_ab.rs) and their ffprobe
# references. testsrc2 + sine only (made here with ffmpeg and mkvmerge); no real media.
# References (ffprobe 9.0.2, written by refs.sh), tab-separated, "-" for N/A:
#   <f>.packets.tsv  stream pts duration size key crc32 pos skip_samples discard_padding
#   <f>.seek.tsv     sec stream pts key crc32   (ffprobe -read_intervals sec%+#12: av_seek_frame BACKWARD;
#                    0.5 and 1.5 s, more targets for nocues_gops.mkv)
#   <f>.streams.tsv  index type codec time_base width height rate channels extradata_size extradata_crc32
#                    initial_padding start_time default forced language title
#   <f>.format.tsv   start_time duration nb_streams nb_chapters
set -eu
cd "$(dirname "$0")"
FF=(ffmpeg -hide_banner -v error -y -bitexact)
V=(-f lavfi -i "testsrc2=size=64x48:rate=25:duration=2")
A=(-f lavfi -i "sine=frequency=440:sample_rate=48000:duration=2" -ac 2)
X264=(-c:v libx264 -preset veryfast -g 25 -bf 3 -pix_fmt yuv420p -b:v 40k)

printf '1\n00:00:00,500 --> 00:00:01,000\nfirst\n\n2\n00:00:01,200 --> 00:00:01,800\nsecond\n' > subs.srt
"${FF[@]}" -i subs.srt subs.ass
printf ';FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=1000\ntitle=one\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=1000\nEND=2000\ntitle=two\n' > chapters.txt
head -c 3000 /dev/zero | tr '\0' 'F' > blob.ttf
"${FF[@]}" -f lavfi -i testsrc2=s=32x24:d=1 -frames:v 1 cover.jpg

"${FF[@]}" "${V[@]}" "${A[@]}" -i subs.srt -i subs.ass -i chapters.txt -map 0:v -map 1:a -map 2 -map 3 -map_metadata 4 \
  "${X264[@]}" -c:a aac -b:a 32k -c:s:0 srt -c:s:1 ass -metadata:s:a:0 language=eng -metadata:s:s:0 language=fre \
  -metadata:s:s:1 title=styled -disposition:s:1 forced -attach blob.ttf -metadata:s:t:0 mimetype=application/x-truetype-font \
  h264_aac_subs.mkv
"${FF[@]}" "${V[@]}" -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=1.957" -ac 2 \
  -c:v libx265 -preset ultrafast -x265-params "log-level=error:keyint=25:bframes=3" -b:v 40k -c:a libopus -b:a 24k hevc_opus.mkv
"${FF[@]}" "${V[@]}" "${A[@]}" -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -g 25 -b:v 40k -c:a libvorbis -q:a 0 vp9_vorbis.webm
"${FF[@]}" "${V[@]}" "${A[@]}" "${X264[@]}" -c:a libmp3lame -b:a 32k h264_mp3.mkv
"${FF[@]}" "${V[@]}" "${A[@]}" "${X264[@]}" -c:a ac3 -b:a 64k -f matroska pipe:1 > nocues_pipe.mkv
"${FF[@]}" "${V[@]}" "${A[@]}" "${X264[@]}" -c:a aac -b:a 32k -live 1 -f matroska pipe:1 > live.mkv
"${FF[@]}" -f lavfi -i testsrc2=s=64x48:r=25:d=1 -f lavfi -i sine=d=1 "${X264[@]}" -c:a aac -b:a 32k \
  -attach cover.jpg -metadata:s:t mimetype=image/jpeg -metadata:s:t filename=cover.jpg cover_attach.mkv
mkvmerge -q -o mkvmerge_vorbis_laced.mkv vp9_vorbis.webm
mkvmerge -q -o mkvmerge_aac_laced.mkv h264_aac_subs.mkv
mkvmerge -q --no-cues -o mkvmerge_nocues.mkv h264_aac_subs.mkv
# No Cues, several keyframes per cluster (GOP 0.4 s, clusters ~0.8 s, audio first in most clusters): the seek
# must land on the last keyframe at or before the target, not on the cluster's first one.
"${FF[@]}" -f lavfi -i "testsrc2=size=64x48:rate=25:duration=6" -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=6" \
  -ac 2 -c:v libx264 -preset veryfast -g 10 -keyint_min 10 -sc_threshold 0 -bf 3 -pix_fmt yuv420p -b:v 40k -c:a aac -b:a 32k \
  -cluster_time_limit 2500 -cluster_size_limit 1000000 -f matroska pipe:1 > nocues_gops.mkv
mkvmerge -q -o mkvmerge_mp3_laced.mkv h264_mp3.mkv
# Timing rules (bale_demux.h): PGS tracks FFmpeg reads on for (one seen at 1.2 s, one only after its 5 s
# analyze window), VFW MPEG-4 (no pts at probe, VOL header as extradata) and MPEG-2 without CodecPrivate.
python3 -I supgen.py early.sup 64 48 1200 3000
python3 -I supgen.py late.sup 64 48 6500
"${FF[@]}" -f lavfi -i testsrc2=size=64x48:rate=25:duration=7 -c:v libx264 -preset veryfast -g 25 -bf 3 -pix_fmt yuv420p \
  -b:v 20k v7.mkv
mkvmerge -q -o pgs_late.mkv v7.mkv --language 0:eng early.sup --language 0:ger late.sup
"${FF[@]}" "${V[@]}" -f lavfi -i sine=d=2 -c:v mpeg4 -vtag XVID -bf 2 -g 25 -c:a libmp3lame -b:a 32k vfw.avi
mkvmerge -q -o vfw_mpeg4.mkv vfw.avi
"${FF[@]}" "${V[@]}" -c:v mpeg2video -flags -global_header -g 50 mpeg2_inband.mkv
rm -f subs.srt subs.ass chapters.txt blob.ttf cover.jpg early.sup late.sup v7.mkv vfw.avi
./refs.sh

ls -l
