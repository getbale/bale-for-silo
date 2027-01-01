# Plan: HuitzilAV reads, decodes and routes what Bale plays

Status: steps 1 and 6 are in every build since 2026-12-30 and step 3 since 2026-12-31, with the owner's yes ("Results" below). Step 2 is built (owner,
2026-12-31) and only in debug builds, behind `bale-debug.sh packet-source on`. Since HuitzilAV 0f53a4a it starts and resumes sooner than today's
reader on every line measured and skips at least as fast ("Results"). It waits for the owner's decision. The others wait for the owner's word.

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
| 2 | **HLS from the server** | done: is there | done: is there | connected in debug builds, with HuitzilAV's own network (`film_media/playlist_packets.rs`) |
| 3 | **The server's other repackaged stream** (progressive: one fMP4 answer, forwards only) | done: right times for a first fragment that comes in pieces | done: AV1 without stutter (bale.157) | done: H.264, HEVC and AV1; FFmpeg takes over what HuitzilAV refuses or can't go on with |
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
2. **HLS.** The engine accepts H.264 and HEVC with AAC, AC-3 or E-AC-3. Everything else keeps today's reader. The engine
   also asks for the playlist and its segments, over HTTP/2 or HTTP/3 where the server has them, and goes on after an outage. Bale gives it the
   viewer's headers, a new login after a refusal, Windows' word on certificates, and the rule which addresses are the server's media.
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

**Step 2, HLS** (2026-12-31, debug builds 512 to 517, HuitzilAV with its own network against today's reader, in turns, medians).

The server asked directly (debug build 518, HuitzilAV 0f53a4a, 6 rounds; today's reader has no HTTP/3):

| Film | | Today's reader | HuitzilAV, HTTP/3 allowed | HuitzilAV, HTTP/2 only |
|---|---|---|---|---|
| H.264, 19 Mbit/s, repackaged | Beginning | 3,205 ms | 1,197 ms | 1,238 ms |
| | Skip, twice | 2,938 and 2,937 ms | 1,497 and 1,500 ms | 1,495 and 1,448 ms |
| | Resume | 3,157 ms | 1,266 ms | 1,268 ms |
| HEVC, repackaged | Beginning | 1,833 ms | 1,181 ms | 1,158 ms |
| | Skip, twice | 2,670 and 2,889 ms | 1,349 and 1,497 ms | 1,380 and 1,514 ms |
| | Resume | 2,387 ms | 1,120 ms | 1,148 ms |

Over HTTP/1.1, the same server behind a CDN that has nothing newer, and answers the first request of a connection about 360 ms later than the next ones
(debug build 517, HuitzilAV c854766, 12 rounds, 4 for the converted film):

| Film | Beginning | Skip, twice | Resume |
|---|---|---|---|
| H.264, 19 Mbit/s, repackaged | 1,378 against 2,534 ms | 1,598 and 1,448 against 1,805 and 1,676 ms | 1,363 against 2,708 ms |
| HEVC, repackaged | 1,278 against 1,472 ms | 1,366 and 1,458 against 1,530 and 1,721 ms | 1,118 against 1,983 ms |
| The same film, converted to H.264 | 1,238 against 1,699 ms | 1,334 and 1,347 against 1,327 and 1,391 ms | 1,342 against 1,825 ms |

- HuitzilAV c854766 did the most for the H.264 film. The sound of a segment lies behind all of its pictures, so every start waited for nearly the
  whole segment. The sound now comes with a request of its own. Two used connections also stay open for the next skip: 2.5 s after the
  beginning it takes 1,470 to 1,710 ms, before 2,351 to 2,586.
- A cut of 15 s through the CDN: HuitzilAV plays on without a stop, today's reader stands still for 14 s. A cut of 60 s: the film stops after 22 s and
  goes on 1.5 s after the line is back. Today's reader stops after 1.7 s and goes on after 1.5 s.
- Over HTTP/2 and HTTP/3 the same film had only 11 s in reserve, because Bale allowed 4 MiB for each answer. The engine keeps strictly to that there,
  while over HTTP/1.1 the system holds more. Since 2027-01-01 it's 15 MiB, and the reserve is 15 to 21 s (next table).
- Servers behind nginx with HTTP/3: with nginx's default settings each segment came slowly, and a film of 19 Mbit/s stopped after a skip. Since
  HuitzilAV 0f53a4a such a film goes on over HTTP/2 within a segment. In its test on simulated lines the stops of 0.15 to 10.2 s are gone.
- Servers on Kestrel with HTTP/3 (Jellyfin): the sound came late after a skip, or the picture froze for 2.6 to 5.4 s. HuitzilAV 5fa6686 asks for
  such films over HTTP/2, and in its tests nothing stands still any more. Not tested on the Xbox, Silo's server isn't one of them.
- The same sound, sample by sample, and the same picture times, in H.264 (208 pictures) and HEVC (213), also with the server asked directly.
- Steady play: the same memory and processor time, no missed picture, no stall (3 rounds). Both tell the quality rules about the same
  speed of the line (117 to 137 against 131 Mbit/s).

The buffer for each answer (2027-01-01, debug builds 522 and 524, HuitzilAV 5fa6686, H.264 with 19 Mbit/s, the server asked directly, medians of 5
rounds in ms: beginning, two skips, resume). Lines of the same run can be compared, the line was slower than the night before:

| Run | Buffer | Under way at once | HTTP/2 only | HTTP/3 allowed |
|---|---|---|---|---|
| 1 | 4 MiB | 2 MiB | 1,698 / 1,662 / 1,633 / 1,523 | 1,279 / 1,510 / 1,585 / 1,366 |
| 1 | 8 MiB | 4 MiB | 1,565 / 1,481 / 1,430 / 1,413 | |
| 1 | 16 MiB | 8 MiB | 2,062 / 1,651 / 1,930 / 1,444 | 1,333 / 1,435 / 1,394 / 1,246 |
| 2 | 8 MiB | 4 MiB | 1,546 / 1,450 / 1,433 / 1,407 | 1,409 / 1,517 / 1,607 / 1,419 |
| 2 | 15 MiB | 4 MiB | 1,422 / 1,468 / 1,421 / 1,417 | 1,388 / 1,535 / 1,560 / 1,397 |
| 2 | 16 MiB | 8 MiB | 2,074 / 1,609 / 1,749 / 1,338 | |

With 16 MiB over HTTP/2 the film is open just as early, but the sound that is asked for beside the segment comes 0.4 to 0.8 s later. 15 MiB keeps the
smaller window and still holds a whole segment. Over HTTP/1.1 it's as fast as 4 MiB or faster. Steady play: the same memory and processor time as
with today's reader, no missed picture, no stall.

**Step 3, the remux as one stream** (2026-12-31, debug builds 508 to 510, HuitzilAV against today's reader with FFmpeg's demuxer, 12 rounds
each, medians):

| Film | Beginning | Skip of 30 s, twice | Resume |
|---|---|---|---|
| H.264, 1080p | 954 against 1,019 ms | 1,140 and 1,143 against 1,456 and 1,472 ms | 1,397 against 1,722 ms |
| HEVC, 1080p | 1,054 against 1,289 ms | 1,224 and 1,212 against 1,493 and 1,497 ms | 1,346 against 1,656 ms |
| AV1, 1080p | 927 against 944 ms | 1,082 and 1,119 against 1,328 and 1,337 ms | 1,183 against 1,681 ms |

- Memory after 45 s: 0.5 and 6.7 MiB more; processor time the same. No missed frame, no stall.
- The sound of all three is the same, sample by sample, and in H.264 and HEVC about 200 pictures each have the same times. HEVC sat 83 ms late until HuitzilAV 23384f5: its times depended on how much of the
  first fragment was there.
- Two faults were found on the way and are fixed for every reader. A remux or playlist whose connection broke went on at the film's last seconds
  instead of its place (`player_flow/place.rs`). And the film stayed on its error, though the server was back, when the server had no other
  way for the film (`player_flow/recovering.rs`).
- AV1 stuttered, and not because of HuitzilAV: FFmpegInteropX kept the sound waiting while a picture waited for a free texture (bale.157).
  It also threw away up to seven pictures right after the start in 4 of 5 films (bale.158: none in 6).
- After a real outage of 15 s the film goes on by itself, at its place, with both readers alike.

## What FFmpeg still does afterwards

- Reading WMV, FLV and MPEG program streams (VOB), and films that HuitzilAV refuses or gives up on.
- Decoding: the graphics chip for HDR, 4K on smaller TVs and Dolby Vision 7, rare video formats in software, and Dolby and DTS sound.
- The types inside FFmpegInteropX.

So all of its libraries still ship. The package gets smaller only with a smaller FFmpeg build, which is a decision of its own.
