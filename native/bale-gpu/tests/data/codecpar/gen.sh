#!/bin/bash
# Tiny 64x64 test clips for bale_gpu's codecpar unit tests (testsrc2, made here with ffmpeg).
set -eu
X=(-y -v error -threads 1)
S=(-f lavfi -i testsrc2=size=64x64:rate=24 -frames:v 1)
S2=(-f lavfi -i testsrc2=size=64x64:rate=24 -frames:v 2)
ffmpeg "${X[@]}" "${S[@]}" -c:v libx264 -profile:v high -pix_fmt yuv420p -color_primaries bt709 -color_trc bt709 -colorspace bt709 -color_range tv -x264-params chromaloc=1 -f h264 h264_high.h264
ffmpeg "${X[@]}" "${S2[@]}" -c:v libx264 -profile:v main -pix_fmt yuv420p -flags +ildct+ilme -x264-params tff=1 -f h264 h264_il_tff.h264
ffmpeg "${X[@]}" -f lavfi -i testsrc2=size=128x96:rate=25 -frames:v 1 -c:v libx264 -profile:v baseline -pix_fmt yuv420p -f h264 h264_base_128x96.h264
ffmpeg "${X[@]}" "${S[@]}" -c:v libx265 -pix_fmt yuv420p10le -color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc -x265-params "log-level=error:hdr10=1:repeat-headers=1:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,50):max-cll=1000,400" -f hevc hevc_main10_hdr.hevc
ffmpeg "${X[@]}" "${S[@]}" -c:v libsvtav1 -preset 12 -pix_fmt yuv420p10le -svtav1-params "color-primaries=bt2020:transfer-characteristics=smpte2084:matrix-coefficients=bt2020-ncl:color-range=studio:chroma-sample-position=vertical:mastering-display=G(0.17,0.797)B(0.131,0.046)R(0.708,0.292)WP(0.3127,0.329)L(1000,0.005):content-light=1000,400" -f obu av1_hdr.obu
ffmpeg "${X[@]}" "${S[@]}" -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -pix_fmt yuv420p10le -f ivf vp9_p2.ivf
ffmpeg "${X[@]}" "${S[@]}" -c:v mpeg2video -vf setfield=tff -flags +ildct+ilme -aspect 16:9 -color_primaries bt709 -color_trc bt709 -colorspace bt709 -f mpeg2video mpeg2_il.m2v
ls -l
