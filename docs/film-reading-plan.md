# Plan: HuitzilAV reads, decodes and routes what Bale plays

Status: steps 1 and 6 are in every build since 2026-12-30 and step 3 since 2026-12-31, with the owner's yes ("Results" below). Step 2 is built (owner,
2026-12-31) and only in debug builds, behind `bale-debug.sh packet-source on`. It waits for one thing in HuitzilAV, the first skip over HTTP/1.1
("Results"), then the owner decides. The others wait for the owner's word.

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

**Step 2, HLS** (2026-12-31, debug builds 512 to 514, HuitzilAV with its own network against today's reader, in turns, medians).

Over HTTP/3, the server asked directly (H.264 1080p, 19 Mbit/s, 4 rounds):

| | Beginning | Skip, twice | Resume |
|---|---|---|---|
| Today's reader | 3,292 ms | 2,894 and 2,820 ms | 3,084 ms |
| HuitzilAV | 2,706 ms | 1,801 and 1,781 ms | 2,302 ms |

Over HTTP/1.1, the same server behind a CDN that has nothing newer, and answers the first request of a connection about 360 ms later than the next ones:

| Film | Beginning | Skip, twice | Resume |
|---|---|---|---|
| HEVC, repackaged (4 rounds) | 1,518 against 1,227 ms | 1,649 and 1,622 against 1,520 and 1,760 ms | 1,253 against 1,933 ms |
| The same film, converted to H.264 (3 rounds) | 1,263 against 1,430 ms | 1,247 and 1,334 against 1,300 and 1,381 ms | 1,256 against 2,005 ms |
| H.264, 19 Mbit/s, repackaged (1 to 7 readings each) | 2,291 to 3,394 against 1,845 to 2,621 ms | first 2,351 to 2,586 against 1,667 to 2,307 ms, second 1,392 to 1,761 against 1,637 to 1,648 ms | 1,538 to 2,877 against 2,841 to 3,110 ms |

- **Open: the first skip over HTTP/1.1 while the film still loads.** It closes the connections of the segments under way, so the playlist and the
  setup segment each wait for a new one. After 20 s, with everything loaded, the same skip takes 1,650 ms. Bale's pool keeps a used connection in
  reserve. Reported to HuitzilAV, whose part it is.
- A cut of 15 s: HuitzilAV plays on without a stop, today's reader stands still for 14 s. A cut of 60 s: the film stops after 15 s and goes on 1.9 s
  after the line is back. Today's reader stops after 1.7 s and goes on after 1.5 s.
- The same sound, sample by sample, and the same picture times, in H.264 (194 pictures) and HEVC (204).
- Steady play: 3.3 MiB more memory, the same processor time, no missed picture, no stall (3 rounds). Both tell the quality rules about the same
  speed of the line (117 to 137 against 131 Mbit/s).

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
