#!/bin/bash
# ffprobe 9.1 references (FFmpeg 74e43935, the build the wrapper links; FFPROBE=<path> picks the binary)
# for the shared-layer A/B (tests/demux_ab.rs) of the clips gen.sh makes. Same columns
# as tests/data/demux/gen.sh, plus dts at the end of <f>.packets.tsv (MPEG-TS stores it):
#   <f>.packets.tsv  stream pts duration size key crc32 pos skip_samples discard_padding dts
#   <f>.seek.tsv     sec stream pts key crc32   (ffprobe -read_intervals sec%+#12: av_seek_frame BACKWARD)
#   <f>.streams.tsv  index type codec time_base width height rate channels extradata_size extradata_crc32
#                    initial_padding start_time default forced language title
#   <f>.format.tsv   start_time duration nb_streams nb_chapters
#   <f>.seek3.tsv    the wrapper's seek calls, written when SEEKREF=<seekref binary> is set (../demux/seekref.c)
#   <f>.timing.tsv   index start_pts duration_ts   (FFmpeg's stream timings in time-base ticks, "-" for N/A)
set -eu
FFPROBE=${FFPROBE:-ffprobe}
cd "$(dirname "$0")"
NA='def n: if . == null or . == "N/A" then "-" else tostring end;'
for f in *.ts *.m2ts; do
  "$FFPROBE" -v error -show_data_hash CRC32 -show_packets \
    -show_entries 'packet=stream_index,pts,dts,duration,size,flags,pos,data_hash:packet_side_data' -of json "$f" |
    jq -r "$NA"' .packets[] | ((.side_data_list // []) | map(select(.side_data_type == "Skip Samples"))[0] // {}) as $s |
      [.stream_index, (.pts|n), (.duration // 0), .size, (if (.flags|test("K")) then 1 else 0 end),
       (.data_hash|sub("CRC32:";"")), (.pos|n), ($s.skip_samples // 0), ($s.discard_padding // 0), (.dts|n)] | @tsv' \
    > "$f.packets.tsv"
  : > "$f.seek.tsv"
  for s in 0.5 1.5; do
    "$FFPROBE" -v error -read_intervals "$s%+#12" -show_data_hash CRC32 -show_entries packet=stream_index,pts,flags,data_hash \
      -of json "$f" | jq -r --arg s "$s" "$NA"' .packets[] | [$s, .stream_index, (.pts|n),
      (if (.flags|test("K")) then 1 else 0 end), (.data_hash|sub("CRC32:";""))] | @tsv' >> "$f.seek.tsv"
  done
  if [ -n "${SEEKREF:-}" ]; then
    # Seconds after the video start, cur:target (forward when target > cur), 24 packets each.
    cases="0:0.5 0:1.3 1.8:0.7 0.2:1.96 1.5:0 0.6:0.6"
    # shellcheck disable=SC2086
    "$SEEKREF" "$f" 24 $cases > "$f.seek3.tsv"
  fi
  "$FFPROBE" -v error -show_data_hash CRC32 -show_streams -show_format -show_chapters -of json "$f" > "$f.json.tmp"
  jq -r "$NA"' .streams[] | [.index, .codec_type, (.codec_name|n), (.time_base|n), (.width|n), (.height|n),
    (.sample_rate|n), (.channels|n), (.extradata_size // 0), ((.extradata_hash // "-")|sub("CRC32:";"")),
    (.initial_padding // 0), (.start_time|n), (.disposition.default // 0), (.disposition.forced // 0),
    (.tags.language|n), (.tags.title|n)] | @tsv' "$f.json.tmp" > "$f.streams.tsv"
  jq -r "$NA"' [(.format.start_time|n), (.format.duration|n), .format.nb_streams, (.chapters|length)] | @tsv' \
    "$f.json.tmp" > "$f.format.tsv"
  jq -r "$NA"' .streams[] | [.index, (.start_pts|n), (.duration_ts|n)] | @tsv' "$f.json.tmp" > "$f.timing.tsv"
  rm "$f.json.tmp"
done
