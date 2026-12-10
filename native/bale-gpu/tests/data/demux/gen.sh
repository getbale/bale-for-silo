#!/bin/bash
# Small synthetic Matroska/WebM fixtures for bale_gpu's demuxer A/B (tests/demux_ab.rs) and their ffprobe
# references. testsrc2 + sine only (made here with ffmpeg and mkvmerge); no real media.
# References (ffprobe 9.0.2), tab-separated, "-" for N/A:
#   <f>.packets.tsv  stream pts duration size key crc32 pos skip_samples discard_padding
#   <f>.seek.tsv     sec stream pts key crc32   (ffprobe -read_intervals sec%+#12: av_seek_frame BACKWARD)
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
mkvmerge -q -o mkvmerge_mp3_laced.mkv h264_mp3.mkv
rm -f subs.srt subs.ass chapters.txt blob.ttf cover.jpg

NA='def n: if . == null or . == "N/A" then "-" else tostring end;'
for f in *.mkv *.webm; do
  ffprobe -v error -show_data_hash CRC32 -show_packets \
    -show_entries 'packet=stream_index,pts,duration,size,flags,pos,data_hash:packet_side_data' -of json "$f" |
    jq -r "$NA"' .packets[] | ((.side_data_list // []) | map(select(.side_data_type == "Skip Samples"))[0] // {}) as $s |
      [.stream_index, (.pts|n), (.duration // 0), .size, (if (.flags|test("K")) then 1 else 0 end),
       (.data_hash|sub("CRC32:";"")), (.pos|n), ($s.skip_samples // 0), ($s.discard_padding // 0)] | @tsv' > "$f.packets.tsv"
  : > "$f.seek.tsv"
  for s in 0.5 1.5; do
    ffprobe -v error -read_intervals "$s%+#12" -show_data_hash CRC32 -show_entries packet=stream_index,pts,flags,data_hash \
      -of json "$f" | jq -r --arg s "$s" "$NA"' .packets[] | [$s, .stream_index, (.pts|n),
      (if (.flags|test("K")) then 1 else 0 end), (.data_hash|sub("CRC32:";""))] | @tsv' >> "$f.seek.tsv"
  done
  ffprobe -v error -show_data_hash CRC32 -show_streams -show_format -show_chapters -of json "$f" > "$f.json.tmp"
  jq -r "$NA"' .streams[] | [.index, .codec_type, (.codec_name|n), (.time_base|n), (.width|n), (.height|n),
    (.sample_rate|n), (.channels|n), (.extradata_size // 0), ((.extradata_hash // "-")|sub("CRC32:";"")),
    (.initial_padding // 0), (.start_time|n), (.disposition.default // 0), (.disposition.forced // 0),
    (.tags.language|n), (.tags.title|n)] | @tsv' "$f.json.tmp" > "$f.streams.tsv"
  jq -r "$NA"' [(.format.start_time|n), (.format.duration|n), .format.nb_streams, (.chapters|length)] | @tsv' \
    "$f.json.tmp" > "$f.format.tsv"
  rm "$f.json.tmp"
done
ls -l
