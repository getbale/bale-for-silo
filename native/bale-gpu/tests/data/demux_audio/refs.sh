#!/bin/sh
# Writes params.tsv with FFmpeg 9.1 (74e43935): file, stream, codec, profile, sample rate, channels, channel mask, raw bits,
# coded bits, bit rate, frame size. FFMPEG = its install prefix.
set -eu
cc -O1 codecpar.c -I"$FFMPEG/include" -L"$FFMPEG/lib" -lavformat -lavcodec -lavutil -o codecpar
LD_LIBRARY_PATH="$FFMPEG/lib" ./codecpar ./*.mkv | sed 's|^\./||' > params.tsv
rm codecpar
