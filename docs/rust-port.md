# Bale's rules in Rust

Every request, rule and page of Bale is Rust, in the crates of `native/`. Until 2026-12-28 Bale was a C# app whose parts moved one after
another, in numbered slices that comments in the code still cite. This document says what a reader of the code can't see there: which
module holds what, what was measured, and why it is so. How each slice moved is in this file's history in git, up to 2026-12-28.

Direction (owner, 2026-11-10): Rust where possible, GPU work in D3D11 by default (D3D12 only where D3D11 cannot do the job).

## Where rendering is

Everything Bale draws runs on the GPU, most of it from Rust (`native/bale-gpu`): tone mapping, AV1 film grain and the subtitle
overlay (D3D11 swap chain over the video; libass rasterises glyphs on the CPU, which is inherent).
The UI is drawn by Bale's own Rust UI (`native/bale-ui`) on the system compositor.

What stays on the CPU:

- Software video decode (dav1d AV1, FFmpeg MPEG-4 Part 2). GPU AV1 decode is rav1g's job.
- Poster/backdrop JPEG decode (the Rust UI decodes through the system image decoder, `win/pictures.rs`). Memory, not CPU, is the issue there (`docs/ui-memory.md`, 0.2.x).

## What the rules are held to

- **Recorded answers.** Before the C# app went, what it answered was recorded for hundreds of questions per rule. The files are in
  `native/bale-core/tests/fixtures` and `native/bale-app/tests/data`, and the tests of the module read them. A rule that changes on purpose
  changes its file in the same commit.
- **Numbers and texts keep .NET's rules** (`dotnet.rs`), because the recorded answers, the settings and journals on viewers' consoles and what the server
  gets were written by them: `"0.0"` rounds 15 significant digits half away from zero, infinity is "Infinity", upper case leaves some letters as they are.
- serde_json needs `float_roundtrip`: its default float parser can be one ULP off.
- Never return a non-finite double through JSON: serde_json writes NaN and infinity as `null`. Where one can occur it crosses as the text
  "NaN" or "Infinity".
- A plan is read under the server's own names, and only the fields that Bale uses are declared.

## The slices that comments cite

| Slice | What | Where in `native/bale-core/src` |
|---|---|---|
| 1 | Skipping intro, recap and credits | `skip_markers.rs` |
| 3 | Which audio and subtitle track fits what the viewer chose before | `track_preferences.rs`; a play's own picks `player_session/track_picks.rs` |
| 4 | Keys of the remote, held keys | `playback_input.rs` |
| 5 | Seeking: places, skips, the start position | `playback_seek.rs`; which way a seek takes is `native/bale-app/src/player_flow/` |
| 6 | What the hardware decoders can do | `native/bale-gpu/src/decode_probe.rs` |
| 7 | HTTP streams | "HTTP streams (slice 7)" below |
| 7 | Progress and stop reports, and the journal | `playback_progress.rs`, `player_session/` (`journal.rs`, `reporter.rs`, `reporter_queue.rs`) |
| 8 | How fast bytes come | `throughput.rs`, `meters.rs` |
| 9 to 11 | Subtitles: text, fonts, windows of pictures | `pgs_schedule.rs`, `subtitle_stage.rs`, "The player's subtitles" below |
| 12 | Sizes and layout formulas | `layout_tokens.rs`, `layout_helpers.rs` |
| 13 | Saved servers and accounts, addresses as they are typed | `saved_servers.rs`, `app_session/saved_list.rs`, `server_address.rs`, `connection_settings.rs` |
| 14 | Badges on cards | `card_overlay.rs` |
| 15 | Smoothness of a film | `smoothness.rs` |
| 16 | Up Next | `playback_up_next.rs` |
| 17 | Closed captions | `playback_closed_captions.rs` |
| 18 | How subtitles look | `subtitle_appearance.rs` |
| 19 | Sorting and paging of grids | `catalog_browse.rs`, `catalog/grid_list.rs` |
| 21 | Customize Home | `home_layout.rs` |
| 22 | Requests | `request_presentation.rs`, `request_detail.rs`, `request_calls.rs` |
| 23 | Calendar | `calendar_view.rs`, `calendar_locale.rs` with its generated table |
| 24 | Profiles, their pictures, device codes | `profile_form.rs`, `avatar_presets.rs`, `device_code.rs`, `household.rs` |
| 25 | Stats and Options Info | `playback_stats.rs` |
| 26 | Labels of versions, audio and subtitles | `formatting.rs` |
| 27 | Masked log lines, playback problems, the device's name | `log_redaction.rs`, `problem_log.rs`, `device_naming.rs` |

Decoder and route policy: `software_decode.rs`, `hardware.rs`, `route.rs`, `tone_map.rs`, `dolby_vision7.rs`, `display.rs`, and the check of the
decoded frames `video_output_guard.rs`; docs/playback/decoder-policy.md. What Bale claims to a server: `evidence.rs`.

**The same version twice (0.1.526, 2026-11-15).** Installing the version that is already on the console left debug port 8790 silently
dropped while Bale ran normally and logged "listening". Relaunches, further reinstalls and a full console restart did not clear it;
a newer version did at once, and a CI re-run of the same commit is one. So same-version reinstalls break the package's inbound networking until the next real
update. `scripts/deploy-xbox.sh` skips them.

## HTTP streams (slice 7)

### The film's reader

Since 2026-12-25 a film is read by the reader of the HuitzilAV media engine (`film_reader.rs` around its `SharedReader`,
https://github.com/huitzilav/huitzilav, pinned by commit), over HTTP/1.1, HTTP/2 or HTTP/3, whichever the server has. What Bale adds:

- One client for all films (`film_reader/client.rs`), with Windows' certificate check. About 25 s of film are read ahead, in
  32 to 180 MiB.
- Which servers have HTTP/3 is kept in the app's private folder between two starts (`known_servers.rs`),
  never logged, and deleted with every sign-in that leaves the device. Another network drops the kept connections.
- The look-ahead below (`resume_ahead.rs`) tells the engine what the demuxer will want next (`film_reader/place.rs`).
- Its demuxers read MKV and MP4 with H.264, HEVC or AV1 in every build (`film_reader/packets.rs`, `film/film_packets.rs`; owner,
  2026-12-28), and FFmpegInteropX takes their packets. FFmpeg's demuxer opens the rest from the same reader: other containers and
  codecs, a film that they refuse, and one without the sound or the subtitle that the viewer chose. A film that breaks in
  the middle on its data goes on there with FFmpeg, once. `bale-debug.sh packet-source off` leaves every film to FFmpeg, to
  compare; the log says `film packets open` or `film packets refused status=…`.
  On the Xbox (2026-12-28, medians, HuitzilAV against FFmpeg): starting a film in its middle takes 0.95 s against 1.38 (MKV
  1080p), 0.95 against 1.18 (MKV 4K) and 0.80 against 1.14 (an episode in MP4); a two-hour MP4 took 1.45 against 1.42 in
  three rounds, 1.22 against 1.59 in twelve earlier ones. Starts from the beginning and skips are within 45 ms of each other
  or quicker.
  PCM in MP4 and MOV: since 2026-12-29 (HuitzilAV 2fe82e0) up to 1,024 samples come as one packet. Before that, a MOV film
  with PCM played at a third of its speed on the Xbox, and `ipcm`/`fpcm` in MP4 went to FFmpeg's demuxer.
- Remuxes, pictures and API calls stay on `http.rs`: a remux is one stream that can't be asked for again. HuitzilAV's MP4 demuxer reads
  the remux in one stream in every build too (`film_media/remux_packets.rs`; owner, 2026-12-31), with the same codecs and the same fallback
  as a file; FFmpeg's then gets a new stream. The log says `packet source open` or `packet source refused`.
- Playlists: HuitzilAV asks for them and their segments itself in every build (`film_media/playlist_packets.rs`; owner, 2027-01-01), over the client
  of the films. What it refuses or can't go on with takes the older way ("HLS through FFmpeg" below). `bale-debug.sh packet-source files` takes
  that way for every playlist.
- Bale's older reader (`range_stream.rs`, below) stays for one version behind the debug builds' `ffmpeg-tune
  prefetch=N`.

Measured on the Xbox on 2026-12-25, new reader against older one:

| Case | New | Older |
|---|---|---|
| 10 s without network, 4K film of 60 Mbit/s | no stall | one of 14.4 s, 346 frames missed |
| Next film, connections still open (n=8 and 24) | 0.73 and 0.76 s | 0.73 and 0.76 s |
| Start from 0, nothing played for 70 s (8 pairs) | 1.56 s | 1.43 s |
| Start in the middle, nothing played for 70 s (8 pairs) | 1.89 s | 1.92 s |
| Skips | 0.27 to 0.29 s | 0.29 to 0.31 s |
| App memory, 4K film of 60 Mbit/s | 810 MiB | 628 MiB |

- HTTP/3 with 0.1 and 1 % loss at 7 Mbit/s, and at 90 Mbit/s without loss: no stall. At 90 Mbit/s it takes as much processor
  time as HTTP/2 (0.16 cores).
- The first film after an app start runs over HTTP/3 where the server is known to have it.
- A server that promises HTTP/3 behind a network that refuses it costs nothing (0.96 against 0.95 s). When UDP stops between two
  films, the next one opens 0.46 s later, once.
- A whole film (89 minutes, 11.6 Mbit/s), once over HTTP/1.1 through a CDN and once over HTTP/3 straight from a Silo server on
  the internet: no stall, no missed frame, no retry, and after the start no read that had to wait. Over HTTP/3 all 7,421 MiB
  came on it, the app's memory was 448 MiB after 10 minutes and 428 MiB after 85, and it took 0.10 processor cores (0.09 over
  HTTP/1.1).
- Which protocol a film gets depends on the address the viewer signed in with: the server's film addresses carry that name. A
  CDN that only speaks HTTP/1.1 keeps films on HTTP/1.1, even when the server behind it has HTTP/3.
- A cold start is the one thing that isn't faster. The older reader opens its connections when Play is pressed; the engine can
  only connect once it knows the film's address. A CDN in front of the server makes this visible: the first answer on a new
  connection took 540 ms there, the second one 165 ms.
- Compare cold starts only with every start alone. A film that another reader played 10 s before starts up to 0.7 s sooner.

### How a film opens

Since 2026-12-23. Opening and resuming a film used to be a chain of requests, each sent once the one before
was answered and a whole MiB of it was there: the length, the head, what the head points to behind the clusters, the index,
the place. Now:

- The opening asks for the first block (`bytes=0-1048575`) and keeps it. Before, it asked for everything, took the length from
  the answer and dropped the rest.
- A read has its bytes as they arrive (`range_stream/arriving.rs`), not once the block is complete. What the player waits for
  goes before blocks fetched ahead, and a fetch that breaks off goes on at the byte it had reached.
- A look-ahead (`resume_ahead.rs`) reads the same few Matroska elements as the demuxer, as they arrive, and asks for
  what the demuxer will want next: the elements behind the clusters that the SeekHead names, the index, and the block of the
  last cue at or before the player's start, which the reader's `open` is told. It only fetches blocks early. When it doesn't
  understand a file it ends, and all goes as without it.
- In Matroska a block is fetched from the place the player goes to, not from its beginning: half a MiB of film before the place
  came first. In other containers sound and picture lie apart, so there blocks stay whole.
- Nothing is fetched after blocks that only serve the opening (the head of a resumed film, the index), and at a resumed place
  nothing beyond its first second until that is there: what follows shared the line with what the viewer waits for.
- The demuxer no longer reads on, up to 5 MB, until every PGS track has a packet: FFmpeg wants its picture size, which each
  packet states again (`BALE_DEMUX_CFG_WHOLE_PROBE` brings it back for comparisons).
- A play opens three connections at the key press, beside its first question to the server (`player/session.rs`), so that these requests don't each begin with a handshake.
- What plays has connections of its own, three per server (`http.rs`, `Pool::Film`). ureq hands out the connection that has
  rested longest. In one pool with the menus a film's requests took turns on all of theirs and came back to each only after
  seconds, and a server starts slowly again on a connection that has rested (RFC 5681, section 4.1). With eight of the menus'
  connections resting, a line of 100 Mbit/s and 130 ms gave a film 22 to 25 Mbit/s, now 48 to 60. A film of 60 Mbit/s on that
  line stood still for 16 to 18 s of 30, now for 3 s on average (0 to 8 s in seven runs).
- Two blocks ahead stay the measure: three, five or eight brought no steady gain on far or tight lines, and a skip's first
  picture came after 0.34, 0.55 and 0.80 s instead of 0.20 s, because the blocks ahead share the line with it.

Tried on 2026-12-22 on simulated lines and not kept (a film read at its own pace, 25 to 45 s per run):

- More look-ahead (up to 16 blocks, five rules for when to grow it), a second fetch for a slow block, closing slow
  connections. With 0.1 % packet loss a 15 Mbit/s film no longer stopped (0.3 to 6 s before), nor did a film
  whose round trip rose from 20 to 200 ms, but on a tight line (60 Mbit/s film, 100 Mbit/s, 130 ms) all of them
  stopped for longer (up to 16 s) than the reader as it is (0 to 6 s).
- The opening request's answer as the first block, on its own: the first picture came 200 to 500 ms earlier, but
  skips on a near line took 0.5 to 0.6 s instead of 0.33 s. (Kept since 2026-12-23, together with the rest above.)

The cause of both is one request per block: every connection idles for a round trip per block, and the three
share a tight line evenly only by chance. One long request per read position had no stops on the tight line, but
stopped for longer than this reader with packet loss.

### The older range reader

`range_stream.rs` reads 1 MiB blocks into an LRU of 32, 2 to 16 ahead, with three fetch workers. A block that fails is asked for once more on demand,
then through the outage retry window (`retry_window.rs`, docs/player-plan.md "Playback reliability"). A server without ranges is read in sequence, with a
reopen past 256 KiB forward or backward. Readers share blocks by `Arc`, so an evicted block lives until its last reader drops it. `close` wakes blocked reads.
Every response is read to its end: ureq otherwise closes the connection instead of keeping it, and each block pays a new TCP and TLS
handshake (24 to 34 waits of 9 to 10 s in 25 s of a 4K film, against 3 of 1 to 1.6 s; the test
`a_films_blocks_share_a_connection_per_worker` guards it).

The Windows stream around it and around the film's reader (`winrt_stream.rs`): `ReadAsync` runs on the Windows thread pool and reads
straight into the caller's `IBuffer` memory, filling the request unless it is `Partial`. The buffer crosses to that thread as an
`AgileReference`. Seek and Position share one atomic position; `Close` marks only the adapter closed, and the WinRT object keeps the stream alive.

### Credentials

A 401 makes a stream ask its owner for new headers (`auth_client.rs`), once per generation of the rejected headers however many fetches met it, and wait up
to 15 s for them; the request then retries once. A second 401 is `Unauthorized`, which the demand retry doesn't repeat. When the
renewal fails the old headers come back, so that the read fails now and not after the wait. A token that the session renews ahead of its end is handed
over too, so playback should not normally meet a 401 at all.

Redirects (2026-12-21, `http_redirect.rs`; `Api::follow` for the API's requests): Bale follows them itself. One on
the same scheme, host and port (or from a default-port http address to its https) keeps the headers; any
other host gets no login, profile or device header and no request body, and its 401 never refreshes the login.

### The forward-only stream

`progressive_stream.rs`, for a server's remux: one response with no Range, only a 200 accepted (409 is `RangeRefused`; 401 refreshed and retried
once at open). A pump thread reads 64 KiB chunks into a queue of 256 (16 MiB); reads take the front chunk and never fail, ending the data at
the body's end, after a fault or once closed, with `faulted` and `completed` to tell them apart. One request carries the whole title,
so it has no overall deadline, only a 30 s stall limit per body read. The WinRT `IInputStream` reads the buffer's capacity before touching its length.

### Connections

- A film's first connections are opened ahead, with a small GET at the public `/api/v1/health` route that is read to its end, and idle connections live 60 s
  (ureq's default of 15 s expired spares between seeks). Before that an open after a seek took 0.72 to 0.99 s, since a seek drops the
  remux's unfinished connection; then 0.30 to 0.38 s (0.1.544).
- When DNS returns several addresses, the client alternates IPv4 and IPv6 and starts the next connect after 250 ms or
  immediately on failure (`http_connect.rs`). It prefers the last working address and drops the cached DNS answer if every attempt fails. The race
  shares the connect deadline.
- If TLS reports an unknown issuer, the client retries that hop once with the platform verifier. Windows can obtain missing
  intermediates and still applies its certificate policy. Later requests to that host go directly to the platform verifier. Both
  agents share DNS and working addresses.
- A busy server (429, 503, 504) is asked three times more, after its Retry-After (seconds or an HTTP date) or else 3, 6 and 12 s
  (`http::retry_delay`); when the retries run out the read fails as `Busy` without a demand retry. `close` cuts such a wait short.
- The User-Agent names Bale, its version and the console to the user's own server, and only "Bale" anywhere else.
- Media is asked for without compression: Silo serves it as it is whatever the request asks (`apiv2/encoding.go`), and the agent decodes nothing.

Against .NET's `SocketsHttpHandler` in 2026-11 (console, 4K HEVC, wired Ethernet, remote server): the same throughput (about 190 Mbit/s), waits and
seek times, for somewhat less CPU per byte. At the bitrates of films either costs well under 0.01 cores.

### HLS through FFmpeg

The fallback since 2027-01-01: HuitzilAV reads the playlists ("The film's reader" above). Owner, 2026-11-15; the only way from 2026-11-17 to then.
Silo's HLS is simple (checked in silo-server): one rendition, never an
adaptive ladder (a multivariant playlist only attaches subtitle groups to its single variant);
media playlists are complete VOD lists (`copy_keyframe_plan.go`, `GenerateFullManifest`) or
FFmpeg's own append-only EVENT playlist while a copy remux is produced
(`stabilizeCopyHLSRemountTimeline`); segments are MPEG-TS, or fMP4 after one EXT-X-MAP init, and
either concatenates into one stream; long queries ride on EXT-X-DEFINE `{$silo_query}`. So no HLS
client logic is needed beyond reading the playlist:

- `hls.rs` parses it (single variant, EXT-X-DEFINE NAME/VALUE, VOD/EVENT, EXT-X-MAP) and refuses
  what it can't play (keys, byte ranges, discontinuities, gaps, parts, ladders, separate audio,
  QUERYPARAM/IMPORT) with `HlsUnsupported`: the play is then planned anew. Every child URI is checked (same scheme,
  host, port, media routes, no traversal; never escaped).
- `HlsSource` feeds the init and segments, from the one holding the start time, into the
  forward-only pump (`BodySource`), re-reading a growing playlist every half target duration (up
  to 60 s per segment). Requests go through `AuthClient`, the range stream's headers, 401 refresh
  and busy retries. Since
  2026-11-25 a failed request or a cut segment retries through an outage (`outage_budget.rs`) and
  each segment is scanned for media (`segment_media.rs`); docs/player-plan.md "Playback reliability".
- Route: `hls_through_ffmpeg` sends HLS to FFmpeg's forward-only input (audio ordinal 0) and lets
  the console tone map cover `server_remux_hls`. The mount's clock starts at the opened segment
  (since FFmpegInteropX zeroes the first timestamp). Seeks inside
  the server's window remount locally at the target's segment, so playback lands at that segment's
  start (at most one segment early); outside it the server reanchors as before. A stream that ends
  early remounts locally.
- Console A/B on 0.1.551/0.1.552 (2026-11-16, forced HLS, `server_remux_hls`, start at 900 s,
  then seeks to 2000, 3000 and 1500 s; two rounds each):

  | | Windows HLS | FFmpeg HLS |
  |---|---|---|
  | 4K HEVC HLG remux, start to playing | 6.2 / 7.8 s | 7.3 / 7.8 s |
  | Seek to playing (6 seeks) | 2.7–5.9 s, mean 4.3 s | 2.9–3.8 s, mean 3.2 s |
  | Landing error | −1.8 to +1.4 s | −3.0 to −0.2 s (segment start) |
  | Not-playing samples after start/seeks | 0 | 0 |

  FFmpeg HLS decoded the HLG remux with d3d11va and the console tone map (correct picture on the SDR
  display). A 1080p HEVC 10-bit remux with several original audio tracks first failed: the mount
  compared FFmpeg's one packaged audio stream with the original's track count (909a498 now
  expects one stream on every Silo package). After the fix it played (system HEVC, E-AC-3), and
  PGS subtitles rendered in sync, also after a seek. Not covered: a growing EVENT playlist read
  far ahead of the remux, and text subtitles.

## Buffering quality

`buffering.rs` lowers the quality when playback keeps buffering. It is silo-server's design
(`docs/design/2026-10-17-buffering-quality.md`), ported from silo-apple's `BufferingQualityController.swift` and `BufferingSignalMapper.swift`,
and replays the server's own vectors, with and without `buffering_quality_v1`.

- It has no clock and does nothing by itself: a call carries the time, the settings and the measured throughput, and leaves an ordered
  list of steps. The player's flows (`native/bale-app/src/player_flow/quality.rs`) carry them out in that order.
- It decides every timer (long stall, suppression, rearm, pill) and its deadline; one that fires comes back as an event.
- Every Auto lowering carries `observed_rebuffer` and the measured figure only when that is below the delivered bitrate (evidence of a slow
  line, docs/player-plan.md "Buffering quality").

## Rail model

ui-spec §2.3 rule 7. Where a card stands follows from numbers only, never from a size read back from the screen.

- `native/bale-ui/src/rail.rs` has one row: the focused card and the first visible slot. Left and Right stop at the ends, walk across the visible slots
  without scrolling, and scroll by one pitch past the first or last. Since the position is a slot number, the end of a row and the place after a return are exact.
- `native/bale-core/src/rail/focus.rs` finds the card that a return lands on (behavior-spec RT-3), also when rows or cards moved meanwhile.
- `native/bale-core/src/rail/seasons.rs` has the season window of a series' continuous episode rail (PM-Series-3/6, TM-11): which seasons are loaded and
  which index belongs to which. Seasons that aren't loaded are skeletons at the edge, without bitmaps, and only real episodes take the focus.
- A row holds views only for the cards that can meet the screen and one ahead, which keeps its pictures bounded within the Xbox's 3328 MiB
  of shared app memory and 2857 MiB GPU budget.

## API calls, sign-in and pictures (2026-12-22)

The API's calls (`api.rs`, "Page data" below), the questions a
server answers everyone (`server_probe.rs`) and the speed test send theirs through `http_request.rs`: the same agent as
the video, so the same address race, certificate check and connections.

- One thread per call. An answer is complete when it arrives, at most 64 MiB decoded, and is read in Rust.
- A cancelled call ends at once for its caller. The native request notices at its next bytes and stops.
- Only these requests ask for compressed answers (gzip, br). A GET, HEAD, PUT or DELETE whose connection closed before
  the answer is sent once more; a POST never is, nor what its caller sends once (`Rules::ONCE`).
- The speed test (`speed_test.rs`) counts its bytes natively and answers with the reading.
- Host names with letters outside ASCII are asked in their punycode form.
- Pictures (`pictures.rs`): one download per picture however many cards ask for it, at most 16 per
  host including redirects. The store retries dropped connections, HTTP 429 and 5xx, and reports a failure's status to
  the app log. It remembers a 404 or 410 for one minute, and for that address only: Silo also answers 404 for an
  expired address, and it fetches a missing picture again once a client has asked for it. The app's `art` cache trims
  from 512 MiB to 400 MiB, oldest use first.
- Home's live events socket (`events_socket.rs`) uses tungstenite with the shared Rust
  address race and TLS certificate checks. Each socket dials directly through the connector, keeps the ticket in the
  offered subprotocols.

Measured against .NET 11 on a simulated 130 ms line (medians): the first call 458 and 463 ms, twelve at once 404 and
786 ms, twelve more 146 and 328 ms; the same order with 1 % of the packets lost.

## Page data

What a page shows is read, kept and changed in Rust (owner, 2026-12-22):

- `native/bale-core/src/catalog/`: what Bale reads of the server's answers (serde structs with only the fields in use),
  the card, the rows, the badges and what a card shows (`face.rs`). Every page of cards uses it.
- A page's data never changes: an edit (watched, favorite, removed from Home) answers with a new one that shares the untouched cards,
  so what was there before an edit is still there to go back to.
- The reads and writes are `landing_calls.rs`, `grid_calls.rs`, `title_calls.rs`, `calendar_calls.rs`, `request_calls.rs`, `settings_calls.rs`, `account_calls.rs` and
  `playback_calls.rs`. The pages that start them are in `native/bale-app`.
- Calls (`api.rs`) carry the session's login (`sign_in.rs`), which is renewed ahead of its end, and once after a 401, before the call is
  sent again.
- A new endpoint is written against silo-server's `contracts/api/v2/openapi.json`: a function beside its likes, which the page's own calls in bale-app start.

**Reading the server's JSON.** An unknown field is ignored; a field that is missing, null
or of another type counts as absent. One odd field must never cost the whole page.

A rollback gives every card of the title its own row's art back. Coming back to History, Watchlist or Favorites reads the list again behind the cards on screen
and redraws it only if something changed. A person's later pages are asked for with the audiobook setting of the first.

## The player's subtitles (docs/rust-app-plan.md, part 7b)

`native/bale-core/src/player_subtitles/` has them since 2026-12-27: what a plan has the player draw (`drawn.rs`) and where its
files may come from (`address.rs`), the text with its fonts (`text.rs`), the windows of picture subtitles (`windows.rs`), the
pictures in the film itself (`in_file.rs`), the closed captions (`captions.rs`), the clock and the layout. Fetching, reading a text and
decoding pictures are workers' jobs; everything else happens on the UI thread. The layer that draws is bale_gpu.dll, whose functions
`native/bale-native/src/gpu_layer.rs` finds when the first film opens: without the library a film plays without subtitles.
The player's owner (`native/bale-native/src/player/subtitles.rs`) says when a film opens, plays and closes and makes the text's style;
the flows ask the server for another track. Samples of files and places: `native/bale-core/tests/fixtures/subtitle-files.json`, `picture-windows.json`.

## The player's controls (docs/rust-app-plan.md, part 7c)

`native/bale-app/src/player_face/` has what the viewer sees over the film and presses since 2026-12-27: the controls with the
scrubber (`controls.rs`), the Options shelf (`shelf.rs`), the skip pill (`skip_pill.rs`), Up Next (`up_next.rs`), the notices, the
buffering pill and the start screen. There is one object per visit to the player. It has no clock of its own: the page's tick, a key and
an answer of the server each go in with the facts of that moment (`facts.rs`), and what the face wants done to the film comes back as
requests (`request.rs`) that the player's flows carry out. The whole face is drawn once at the end of each call.

`native/bale-native/src/player/` (`controls.rs`, `layer.rs`) holds the object and its layer, and passes on the keys, the window's size
and the text size. A key needs its answer at once, so it is a direct call and not a message. A panic in the face puts it to sleep without a picture until the next key, and the film goes on.

The tracks picked in the player belong to the play (`native/bale-core/src/player_session/track_picks.rs`).

## The film itself (docs/rust-app-plan.md, part 7d)

The player asks two things of it: with what it opens, and to open it.

- `native/bale-core/src/film_opening/` answers with what a film opens: the route, the engine's output, FFmpegInteropX's settings and
  options, the guard on the decoded frames, the start, the refusals and the lines for the log. It is one function without side effects,
  held to recorded answers for every kind of film (`tests/fixtures/film-openings.json`, `film-settings.json`).
  Of what FFmpeg could do, bale_gpu converts the decoded sound (`bale_swr`), and HuitzilAV reads and draws the film's own PGS, DVD
  and DVB subtitles in bale_gpu (`bale_sub_packets`), in every build since 2026-12-30. FFmpeg takes over by itself if bale_gpu can't.
  `ffmpeg-tune swr=off` and `subpackets=off` leave both to it for a comparison.
- `film_media/` has the film's bytes: the address, the login that is renewed while the film runs, and the reader.
- `film_order/` has the order in which the parts open and close, what ends an opening (`cancel.rs`), and what the page hears of an
  open film (`watch.rs`). Films close one after another (`turns.rs`), because a new film may only take memory once the last one's is
  free. All three are tested on Linux with pretended parts.
- `film_streams.rs` holds the decoders, the Dolby Vision base layer and the audio track against the plan.
- `native/bale-native/src/film/` has the real parts: FFmpegInteropX's source, the device, the engine in bale_gpu.dll, the picture and
  the system's media controls. Each film has a worker thread that does everything that takes time and looks at the engine ten times a
  second, and a helper thread for calls that take FFmpegInteropX's source lock.

The picture is a composition surface made from the engine's swap chain, in a visual under the subtitles and the controls.

The player makes every call on the UI thread and never waits; what becomes of the film comes back as news on that thread, in order. Who
may open, replace or stop a film, and when, is "The player's flows" below. HDMI's switch is `native/bale-app/src/program/hdmi.rs`, with its calls of Windows in bale-xbox.

## What the console can do (docs/rust-app-plan.md, part 9a)

`native/bale-native/src/console/` asks Windows, bale_gpu.dll, rav1g.dll and FFmpegInteropX.dll what this Xbox can decode, show and
pass on as sound, and who it is to a server. One `Console` in the process has the answers, a file for each subject:

| File | What it finds out | When |
| --- | --- | --- |
| `decoders.rs` | the largest picture of each hardware decoder | once, on a worker, when the window is shown |
| `rav1g.rs` | whether rav1g.dll is usable; warms it up ahead of a film | once, with the decoders; a resting Home or a title page |
| `stage.rs` | what the console's tone map can do; compiles its shaders | when first asked; a resting Home |
| `sound.rs` | what the audio output does with Dolby | at the start, when the output changes, when the app comes back |
| `display.rs` | HDMI modes, the current mode, HDR | on the UI thread, each time it is asked |
| `claims.rs` | what a start tells the server, and what Auto goes by | each start; at the launch, for each title page and with Hardware Decoding |
| `identity.rs` | device id, names, version, channel | each time it is asked |
| `rest.rs` | when Home has rested long enough for the two warm-ups | the page asks |

The rules are bale-core's: the claims are one function (`evidence/console.rs`), tested against recorded answers
(`evidence/console/tests.rs`), and the headers a server gets are `client_identity.rs`. What touches Windows is `console/system/`; the
rest runs in the Linux tests against a made-up console. Pages, the start, the player and the debug server ask the `Console` itself.

## What the pages need of Windows (docs/rust-app-plan.md, part 9b)

The same `Console` answers it, and `native/bale-native/src/pages/window/` uses the answers. The rules are bale-core's and
bale-app's, which know nothing of Windows.

| Subject | Asked of Windows | Rules |
| --- | --- | --- |
| numbers, times, days, the time zone | `console/region.rs` | `region_formats/`, `time_zone/` |
| settings kept on this Xbox, the accent | (the settings store) | bale-app's `in_session/kept*.rs`, `viewer_accent.rs` |
| high contrast | `console/look.rs` | `pages/window/colours.rs` |
| the network | `console/network.rs` | `connection_speed.rs` |
| the console's captions | `console/captions.rs` | `system_captions.rs` |
| the pictures' folder | `console/pictures.rs` | `pictures.rs` |
| links, "Leave Bale?", "Sign out?" | `pages/window/questions.rs` | bale-app's `overlays/`, `navigation/` |
| QR codes | | bale-app's `qr_code.rs`, drawn by bale-ui's `qr.rs` |

Texts are what .NET wrote: `tests/fixtures/region-formats.json` and `time-zones.json` in bale-core come from .NET's own answers for
every culture and every Windows time zone. The one known difference is the Hebrew calendar chosen by hand: Bale then uses the
language's usual calendar.

What the player goes by too, the audio language, the buffering quality and whether subtitles look as the console's captions, is in
`in_session/player_settings.rs`. A film never waits for the server's settings: until they are read, the buffering quality of the last time
counts.

## The player's flows (docs/rust-app-plan.md, part 7e)

Who may do what when in the player: starting, mounting, recovering, seeking, changing tracks and quality, the
watchdogs, reconnecting, renewing a lost session, the end of a film, leaving, suspending. docs/player-flows.md describes each flow.

- `native/bale-app/src/player_flow/` is the state (`PlayerFlow`), one per visit to the player. An event goes in (a key's request, news of the
  film, an answer of the server, a tick, a time that has come), and it calls what it wants done on a `World` (`world.rs`), at once and in order. It has no lock, no
  thread and no clock of its own. The *pipeline* (`pipeline.rs`) is the right to open, replace or stop a film: one flow has it, the others wait
  their turn, are refused or are dropped, each as docs/player-flows.md says.
- Every order that has an answer has a number. An answer whose number nobody waits for any more is dropped, in one place.
- A step that panics ends the visit, not the app (`guarded.rs`): the film closes, the server gets its stop, and the viewer is back on the page
  before with "This couldn't open".
- The tests (`player_flow/tests/`) play with a pretended film, server and clock. `random.rs` throws thousands of random events at the state
  and checks what must always hold: one film at a time, everything opened is closed, nothing waits for ever.
- `native/bale-native/src/player/` is the owner. A `Visit` holds the film, the subtitles, the controls and the play, carries out what the state
  asks (`world.rs`, `orders.rs`, `films.rs`, `questions.rs`) and has the timer that ticks ten times a second. A thread or a timer knows a
  visit by its number only, so an answer for one that is over reaches nobody.

The program around it has the window with its size, the keys and the switch of HDMI; `player_host.rs` has what is asked of it. The debug
commands go straight to the owner (`debug.rs`).

A thousand questions about the rules, with their answers, are kept in `native/bale-core/tests/fixtures/film-rule-questions.txt`.

## The app's log (2026-12-28)

`bale.log`: `native/bale-core/src/app_log.rs` has the form of a line, the redaction, the limit of 1 MiB and
what becomes of a full file; `native/bale-native/src/app_log.rs` adds LocalState's folder and Windows' clock. A debug build keeps the newest 2,000 lines in memory for
`bale-debug.sh log`.

The lines of `ui::log::write` stay in their own ring of 500 (`rust-player`, `"log"`): a page writes 40 to 60 of them each time it opens,
one for each card and row, most of them on the UI thread while it draws. Only a debug build keeps that ring; in a viewer's build `write` does
nothing.

What fails goes to `bale.log` as well: `app_log::failure` and `app_log::failed` in bale-native, `ui::log::failure` and `ui::log::failed`
in bale-ui. Such a line has fixed words and a code or a kind, never a system's or a server's text. While the app runs, the same line is written
five times and 200 different ones altogether (`native/bale-core/src/app_log/repeats.rs`), so that a timer or a page that fails again and again
can't fill the file.

## The debug server (2026-12-28)

Debug builds only (the feature `debug-probes`). `native/bale-app/src/debug_server` has every request and answer, tested on Linux
against a made-up window (`Around`); `native/bale-native/src/debug_server` has the socket, the window's thread and the pressed keys.
It answers what is about the window, the pages, the player and what is stored. The probes with a player of their own were C# and are gone.

What is measured of the film that plays is read on the player's own look, once a second: `native/bale-app/src/film_measures` makes the
rows of what `native/bale-native/src/film` and bale_gpu.dll say, and keeps what one film's rows need from look to look.

## Rules

- The software-decode allowlist and every other owner-set policy keep their comments.
- Never log tokens, URLs, headers or media titles.

## Rust 1.100.0 (2026-11-16)

Local stable moved 1.99.1 -> 1.100.0. Both crates pass CI's checks unchanged on it (`cargo fmt
--check`, `cargo clippy --all-targets -D warnings`, `cargo test`; bale-gpu for
`x86_64-pc-windows-msvc`); Cargo's new `unused_dependencies` lint finds nothing. CI is not pinned, so
it picks 1.100 up when the runners do; pin a `rust-toolchain.toml` only once Bale uses a 1.100 API.

What applies to Bale (release notes: rust-lang/rust RELEASES.md, "Version 1.100.0"):
- **Stable custom allocators** (`std::alloc::Allocator`, `Vec::new_in`, `Box::new_in`): a per-playback
  arena or pool for the range stream's 1 MiB blocks, subtitle payloads and upload staging, so a
  stopped player hands memory back in one piece. Fits the 0.2 memory work (docs/ui-memory.md), not
  before.
- **`core::mem::DropGuard`**: scoped cleanup on every exit path in bale-gpu's D3D11/D3D12 and FFI code;
  use when touching that code.
- **Small library additions**: `str::trim_prefix`/`trim_suffix`, `Vec::from_fn`, `bool::toggle`,
  `Box`/`Arc::map`; use as code is touched, no sweep.
- **Cargo dependency cooldowns** (minimum publish age, RFC 3923) and `[lints.cargo]`: worth turning on
  for supply-chain hygiene when the manifests next change.
- **Not relevant**: `-Cprofile-sample-use` (Bale's hot native code is C: dav1d/FFmpeg), the 32-bit x86
  ABI change, ARM/WASM target changes, the build-directory layout change (no script reads `target/*/deps`).
