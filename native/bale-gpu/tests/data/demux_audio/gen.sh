#!/bin/sh
# Makes the audio parameter fixtures: short Matroska files of a generated tone, one per codec and shape. Needs
# an ffmpeg with libfdk_aac, libmp3lame, libopus and libvorbis; run it here. refs.sh then writes params.tsv.
set -eu
e() { # name rate layout options...
    n=$1 r=$2 l=$3
    shift 3
    ffmpeg -nostdin -v error -y -f lavfi -i "aevalsrc=exprs=0.1*sin(440*2*PI*t):s=$r:d=0.12" \
        -af "aformat=channel_layouts=$l" "$@" -map_metadata -1 -fflags +bitexact -flags:a +bitexact "$n.mkv"
}
e aac_lc_stereo 48000 stereo -c:a aac
e aac_lc_mono 44100 mono -c:a libfdk_aac
e aac_lc_51 48000 5.1 -c:a libfdk_aac
e aac_he_explicit 48000 stereo -c:a libfdk_aac -profile:a aac_he
e aac_hev2_explicit 44100 stereo -c:a libfdk_aac -profile:a aac_he_v2 -b:a 32k
# ADTS in between drops the SBR statement: the ambiguous case.
for p in aac_he aac_he_v2; do
    ffmpeg -nostdin -v error -y -f lavfi -i "aevalsrc=exprs=0.1*sin(440*2*PI*t):s=48000:d=0.12" \
        -af aformat=channel_layouts=stereo -c:a libfdk_aac -profile:a "$p" -b:a 32k -f adts t.aac
    ffmpeg -nostdin -v error -y -i t.aac -c copy -bsf:a aac_adtstoasc -map_metadata -1 -fflags +bitexact "${p}_unstated.mkv"
done
rm -f t.aac
e ac3_51 48000 '5.1(side)' -c:a ac3 -b:a 192k
e ac3_mono 44100 mono -c:a ac3
e eac3_51 48000 '5.1(side)' -c:a eac3 -b:a 192k
e eac3_stereo 32000 stereo -c:a eac3
e truehd_51 48000 '5.1(side)' -c:a truehd -strict -2
e truehd_96 96000 stereo -c:a truehd -strict -2
e mlp_44 44100 stereo -c:a mlp -strict -2
e dts_51 48000 '5.1(side)' -c:a dca -strict -2
e flac_24 96000 stereo -c:a flac -sample_fmt s32
e flac_51 48000 5.1 -c:a flac
e alac_24 48000 5.1 -c:a alac -sample_fmt s32p
e alac_16 44100 stereo -c:a alac
e opus_51 48000 5.1 -c:a libopus
e opus_mono 48000 mono -c:a libopus
e vorbis_71 48000 7.1 -c:a libvorbis
e vorbis_22 22050 mono -c:a libvorbis
e mp3_lsf 24000 mono -c:a libmp3lame
e mp3_44 44100 stereo -c:a libmp3lame
e mp2_48 48000 stereo -c:a mp2
e pcm_24 48000 5.1 -c:a pcm_s24le
e pcm_16 44100 stereo -c:a pcm_s16le
e pcm_f32 48000 stereo -c:a pcm_f32le
