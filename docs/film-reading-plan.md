# Plan: HuitzilAV reads, decodes and routes what Bale plays

Status: steps 1 and 6 are in every build since 2026-12-30, with the owner's yes ("Results" below). The others wait for the owner's word. The threads of
HuitzilAV and of the FFmpegInteropX fork have checked steps 1 to 5 by reading their code, and agree with the details below.

## Goal

HuitzilAV is the one place where media is read, decoded, converted and routed, for Bale and for other players (owner, 2026-12-29).
Bale connects to it and shows the result. So:

- Before Bale gets a media part, look whether HuitzilAV has it. If not, it is built there.
- Bale's own media parts are replaced by HuitzilAV's one after the other, each measured first.
- FFmpeg no longer takes films apart into packets, except for rare old formats and as the fallback.

Since 2026-12-28 HuitzilAV reads MKV and MP4 with H.264 or HEVC. FFmpeg's demuxers read everything else until its step is done.

## How much each part is

One library, one file per title (the first 3,000 of films and episodes, 2026-12-29). Other libraries differ: recordings from TV are
often TS, and a slow line means more films converted by the server, which come as HLS.

| Files | Of 3,000 | Read by |
|---|---|---|
| MKV and MP4 with H.264 or HEVC | 2,648 (88 %) | HuitzilAV already |
| MKV with AV1 | 296 (10 %) | FFmpeg, step 1 |
| MKV with MPEG-2, VP9 or VC-1 | 28 (1 %) | FFmpeg, step 4 |
| AVI, all MPEG-4 | 25 (1 %) | FFmpeg, step 5 |
| TS | 2 | FFmpeg, step 5 |
| MPEG program stream | 1 | FFmpeg stays |

In the whole library on 2026-12-10 (97,853 titles): MKV 91.6 %, MP4 7.1 %, AVI 0.9 %, TS 0.3 %, MPEG program stream 26 files.

## Steps

Each step ends with a working Bale, is measured against FFmpeg in the same test build, and is the owner's to switch on for normal builds.

| Step | What | HuitzilAV | Fork | Bale |
|---|---|---|---|---|
| 1 | **AV1 in MKV and MP4** | done: hands over AV1 | done: maps it (bale.151) | done: pin, checks |
| 2 | **HLS from the server** | small: is there | is there | link it instead of the debug DLL, checks |
| 3 | **The server's other repackaged stream** (progressive: one fMP4 answer, forwards only) | small: is there, needs a test | nothing | connect the stream |
| 4 | **VP9, MPEG-2, VC-1 and MPEG-4 in MKV and MP4** | medium | medium | pin, checks |
| 5 | **TS, M2TS and AVI files** | medium | small | recognize them, checks |
| 6 | **PGS, DVD and DVB subtitles drawn by HuitzilAV** (independent of the others) | done: DVB after a skip, small damage | done: hands the packets over undecoded (bale.154) | connected; Bale's own DVD and DVB decoders are gone, PGS stays for `.sup` windows |
| 7 | **Clean-up,** one version after the last step | nothing | medium: about 2,300 lines go | `bale_demux`, `hls.rs` and `segment_media.rs` go, if nothing falls back on them |
| 8 | **Sound decoded by HuitzilAV:** FLAC, PCM, ALAC, MP2, MP3, Vorbis, Opus | nothing | small: one way for all of them instead of seven | connect it, remove Bale's own six decoders |
| 9 | **TrueHD and sound conversion in HuitzilAV** (sample rate, speakers) | medium: neither exists there | with step 8 | HuitzilAV takes over the work of `bale_truehd` and `bale_swr`, both go. `bale_swr`'s code can't move there: its channel matrix is a port of FFmpeg's (LGPL), so HuitzilAV writes its own from public documents |

**Why this order:** step 1 covers most of the files that are left. Steps 2 and 3 cover everything that the server converts or repackages. They
may also make skips faster, because HuitzilAV can skip inside an open HLS stream, where Bale opens a new one today (2.9 to 3.8 s in 2026-11).

## What each step has to respect

1. **AV1.** The setup bytes stay as FFmpeg gives them, because rav1g reads them directly. They usually contain the sequence header,
   which states size and bit depth. A file without it is refused at first, and FFmpeg plays it. Released on its own, because it is measured on its own.
2. **HLS.** The engine accepts H.264 and HEVC with AAC, AC-3 or E-AC-3. Everything else keeps today's reader. Bale's own network code for
   it exists (`packet_source_net.rs`: login, outages, growing lists) and stays. In 2026-12 HEVC conversions started 344 ms later than with
   FFmpeg (9 pairs, range 8 to 708 ms). Nobody knows why yet, so that is measured first.
3. **Progressive.** The stream comes in like a file whose length is unknown and that starts at 0. Bale's option to open at a place stays unset,
   because it would skip. A skip and a change of the audio track open a new stream, as a skip does today. A cut connection ends the
   stream, and Bale opens it again.
4. **The other codecs.**
   - Two additions to `huitzil_pks_track`, in fields that are reserved today, so version 2 stays: the first keyframe (VP9 states its bit
     depth only there, and some AV1 and MPEG-2 files have no setup bytes), and the four-letter code of MPEG-4, which FFmpeg's decoder needs
     for the faults of old encoders.
   - VC-1 goes to the system decoder, so its times and key flags have to be the same as from FFmpeg, packet for packet. Bale's old demuxer
     differed in one key flag and 2 to 3 times per 200 packets. If HuitzilAV can't match them, VC-1 stays with FFmpeg.
5. **TS and AVI.** The film's zero (`first_times`) is only known for MKV and MP4 so far. AVI has no display times for films with B-frames: MPEG-4
   plays without them, because FFmpeg decodes it. H.264 and HEVC in AVI don't, and stay with FFmpeg. Blu-ray PCM needs a
   number of its own.
6. **Subtitles.** The fork passes the packets on with their times, whoever read the film. HuitzilAV waits until a picture is due and draws it then, so
   changes within a DVD subtitle work too. Bale's rules for the place on the screen stay. Compared packet by packet with FFmpeg before the switch.
   Bale's converter for decoded sound (`bale_swr`) replaces FFmpeg's until step 9: the same samples at the same time in ten formats, and the same
   processor time (2026-12-29, Xbox).
7. **Sound.** FFmpeg and Windows still decode AC-3, E-AC-3, AAC and DTS. HuitzilAV can take AAC from another Rust library, which matters for AAC with more than
   six channels: Windows can't play it.

## Bale's other media parts

| Part | HuitzilAV | Then |
|---|---|---|
| `.sup` files next to a film | reads and draws them | goes after step 6 |
| Closed captions (CEA-608) | reads and draws them | compare colours and italics first |
| SRT and WebVTT | reads and draws them | compare the look first |
| ASS with its styles | only the words | stays with libass |
| Tone mapping, film grain, output to screen and speakers | not its job so far | stays in Bale: made for the Xbox's graphics chip |

## Marks on the Xbox

The same as for direct play on 2026-12-28, in turns with FFmpeg, at least 12 rounds:

- start, resume and skip: median at most 50 ms slower
- at most 10 MiB more memory and 0.03 cores more
- no missed frame, no stall, sound in sync, the same picture
- outages of 15 s and 60 s are survived, and what HuitzilAV refuses still plays through FFmpeg

## Results

**Step 1, AV1** (2026-12-29, test builds 496 and 497, 1080p SDR TV, in turns with FFmpeg's demuxer):

- Two films, 12 rounds each: start 21 ms slower and 12 ms faster, resume 0.5 and 17.5 ms slower, skips 13.5 ms faster to 13 ms slower (medians).
- Memory 8 MiB more in one film, 13 MiB less in the other and 1.5 MiB more in 4K HDR10 at 60 Mbit/s; the same processor time. No missed frame, no
  stall. Outages of 15 s and 60 s are survived.
- Four clips (1080p, 4K HDR10 at 60 Mbit/s, WebM, film grain) give the same still pixel by pixel. The sound of three films is the same,
  sample by sample.

**Step 6, subtitles** (2026-12-30, test build 497):

- On the PC, against FFmpeg's decoders as a black box: 12 real PGS tracks (1,061 packets) are the same from start to end, after 1,049 skips and
  drawn late. DVD changes within a subtitle show now. HuitzilAV shows more of damaged PGS and DVB, with a few exceptions it keeps on purpose.
- On the Xbox: PGS and DVD stills are the same pixel by pixel. DVB keeps its colours after a skip, where FFmpeg shows them pale.

## What FFmpeg still does afterwards

- Reading WMV, FLV and MPEG program streams (VOB), and films that HuitzilAV refuses or gives up on.
- Decoding: the graphics chip for HDR, 4K on smaller TVs and Dolby Vision 7, rare video formats in software, and Dolby and DTS sound.
- The types inside FFmpegInteropX.

So all of its libraries still ship. The package gets smaller only with a smaller FFmpeg build, which is a decision of its own.
