#!/bin/bash
# ffprobe 9.0.2 references for the Matroska/WebM fixtures gen.sh makes (columns: see gen.sh), plus
#   <f>.timing.tsv   index start_pts duration_ts   (FFmpeg's stream timings in time-base ticks, "-" for N/A)
# usage: refs.sh [files...]   (default: every fixture here)
set -eu
cd "$(dirname "$0")"
if [ $# -eq 0 ]; then set -- *.mkv *.webm; fi
NA='def n: if . == null or . == "N/A" then "-" else tostring end;'
for f in "$@"; do
  ffprobe -v error -show_data_hash CRC32 -show_packets \
    -show_entries 'packet=stream_index,pts,duration,size,flags,pos,data_hash:packet_side_data' -of json "$f" |
    jq -r "$NA"' .packets[] | ((.side_data_list // []) | map(select(.side_data_type == "Skip Samples"))[0] // {}) as $s |
      [.stream_index, (.pts|n), (.duration // 0), .size, (if (.flags|test("K")) then 1 else 0 end),
       (.data_hash|sub("CRC32:";"")), (.pos|n), ($s.skip_samples // 0), ($s.discard_padding // 0)] | @tsv' > "$f.packets.tsv"
  : > "$f.seek.tsv"
  secs="0.5 1.5"
  # No Cues, several keyframes per cluster: before the first keyframe, on and between keyframes, past the end.
  if [ "$f" = nocues_gops.mkv ]; then secs="0 0.39 0.4 0.5 0.79 0.8 1.3 1.5 2.1 3.0 4.7 5.9 9"; fi
  for s in $secs; do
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
  jq -r "$NA"' .streams[] | [.index, (.start_pts|n), (.duration_ts|n)] | @tsv' "$f.json.tmp" > "$f.timing.tsv"
  rm "$f.json.tmp"
done
