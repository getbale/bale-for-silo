# Porting Bale's C# logic to Rust

Direction (owner, 2026-11-10, confirmed 2026-11-15): new code in Rust where possible, existing C#
ported where it makes sense, GPU work in D3D11 by default (D3D12 only where D3D11 cannot do the job).

## Where rendering already is

Everything Bale draws itself already runs on the GPU, most of it from Rust (`native/bale-gpu`):
tone mapping, AV1 film grain and the subtitle
overlay (D3D11 swap chain over the video; libass rasterises glyphs on the CPU, which is inherent).
The UI is drawn by Bale's own Rust UI (`native/bale-ui`, in `bale_native.dll`) on the system compositor, on the
GPU; XAML is left only as the page frames and the video and subtitle surfaces it hosts.
No page does hand-written CPU drawing.

What stays CPU-bound and is **not** part of this port:

- Software video decode (dav1d AV1, FFmpeg MPEG-4 Part 2). GPU AV1 decode is rav1g's job.
- Poster/backdrop JPEG decode (the Rust UI decodes through the system image decoder, `win/pictures.rs`). Memory, not CPU, is the issue there (`docs/ui-memory.md`, 0.2.x).
- The UI. It already moved to Rust in its own rewrite (owner 2026-12-11: Rust on the system compositor, not
  D3D11, not FerroUI; every page, dialog and the player draw through `native/bale-ui` since 2026-12-18), so it
  is not a slice of this port. Its look and behaviour follow `docs/ui`.

## What gets ported

Pure decision logic in `src/Bale.Core`, in slices. Each slice:

1. Moves into a pure-Rust crate, `native/bale-core` (no Windows dependencies), which `native/bale-native`
   builds, with the pages, as a cdylib for `x86_64-pc-windows-msvc` (packaged as `bale_native.dll`, static CRT like
   bale-gpu) and for Linux (`libbale_native.so`), so the Linux test run (and `bale-cli`, until it became a Rust program on 2026-12-28) keeps working. (Until
   2026-12-26 there were two libraries, `bale_core.dll` and `bale_ui.dll`.)
2. Keeps its C# public surface as a thin wrapper, so callers and the existing C# tests do not
   change. The existing tests become the parity suite: a slice is done when they pass against Rust.
3. Crosses the C ABI with JSON (serde on the Rust side, System.Text.Json source generation on the
   C# side). These calls run once per playback decision, not per frame, so the cost is negligible
   and the ABI stays two functions: `bale_core_call(name, json) -> json` and `bale_core_free`.
   Errors come back as a JSON error value; Rust panics are caught at the boundary.
4. Adds Rust unit tests for anything the C# tests do not cover.
5. Keeps the C# original in `tests/Bale.Core.Tests/Reference/` and compares it with the Rust port on
   thousands of random inputs (`RustPortDifferentialTests`). Delete a reference once its slice has
   shipped and been verified on the console for a while.

### Wire details

- A plan crosses under the server's own names (`PlaybackPlanJson`); Rust declares only the fields it
  reads. Bale's records cross snake_case; Rust gives them no defaults and C# rejects unknown result
  keys, so a misnamed field fails loudly.
- Doubles may be NaN or infinite (tests and replans produce them): both sides use .NET's named
  literals ("NaN", "Infinity"), never `double.ToString()` ("∞").
- Results deserialized into C# records must carry every init-only property: System.Text.Json's
  generated code sets a missing one to null/false, not to its C# initializer (this broke
  `ConsoleEvidence.Default`'s empty lists until Rust wrote them all).
- serde_json needs `float_roundtrip`: its default float parser can be one ULP off, so a double
  arriving from C# could differ from the one sent (caught by the formatter test on large values).
- Text Rust formats for C# must follow .NET's rules: `"0.0"` rounds 15 significant digits half away
  from zero, and the invariant culture writes infinity as "Infinity" (`dotnet::format_fixed`).
- Never return a non-finite double through JSON: serde_json writes NaN and infinity as `null`.
- A C# `InvalidDataException` becomes `{"invalid_data": message}` and is rethrown unchanged.

### Slices, in order

1. **Infrastructure** (done, 60c2c82, verified on the console in 0.1.524). Crate, CI (fmt, clippy
   and tests on Linux; Windows build with static-CRT and export checks), packaging, C# loader, ABI
   version check, `SoftwareDecodePolicy.NormalizeCodec` end to end. The C# test
   `LowerCasesLikeToLowerInvariant` caught a casing difference (.NET leaves U+0130 unchanged), so
   each ported string helper gets a test against the .NET original. (That C# property went on 2026-12-27; the cases are
   `dotnet.rs`'s own.)
2. **Decoder and route policy** (done, 8c9c4e2, verified on the console in 0.1.525): `SoftwareDecodePolicy`,
   `HardwareDecodeLimits`, `PlaybackRoutePolicy`, `ConsoleToneMapPolicy`, `DolbyVision7Policy`,
   `DisplayHdrPolicy`, `DisplayMatchPolicy`. `PlaybackFormatting.Decodes`/`IsDolbyVision` stayed
   C# until slice 6; `CanManage` passed their answers in. The FFmpeg output guard runs in bale-core
   (`video_output_guard.rs`, `winrt_video_output_guard.rs`). It releases each request before returning.
   Since 2026-12-27 the film in Rust holds it, and the route is decided inside `film_opening`: C# has no access to either.
3. **Capability claims** (done, d3050cb; routes verified on the console in 0.1.526, same six titles
   as slice 2). Open: the first launch after installing 0.1.526
   died silently (no log line, no dump) during the first debug `play`, after the debug server had
   timed out twice. Follow-up (same day): three cold stop/launch cycles with
   the same commands did not crash. Reinstalling the *same* version 0.1.526 then left debug port 8790
   silently dropped while Bale ran normally and logged "listening"; relaunches, further reinstalls
   and a full console restart did not clear it, and the PC side was ruled out. Installing a newer
   build (0.1.527, a CI re-run of the same commit) fixed it at once, and its first launch played
   normally. So same-version reinstalls break the package's inbound networking until the next real
   update; the Rust crates do no networking. The first-launch exit stays unexplained and has not
   recurred. `ConsoleEvidence` (baseline, probe-based
   claims, AV1/MPEG-4 software claims). `PlaybackClaims` stayed C# until 2026-12-28; the claims are one
   function now ("What the console can do").
4. **Plan handling, pure parts** (done, ab3d951; verified on the console in 0.1.529: six titles,
   embedded PGS and an SRT sidecar; owner's scope 2026-11-15):
   the choice of the audio track (`audio_selection.rs`, asked by the film in Rust only), `PlaybackVersionNotice.Describe` (now asked by the player's controls in Rust only),
   the subtitle formats and embedded tracks (now `subtitles.rs` and `player_subtitles/drawn.rs`), and `PlaybackFormatting.SubtitleLanguageKey`
   with its alias table. `ResolutionRank` and `Decodes` stayed C# (passed in) until slice 6.
   Kept in C#: `PlaybackMediaUrl` for the film (a security check that must use the same `Uri` parser as the code
   that fetches); a subtitle's address is checked and fetched by Rust (`player_subtitles/address.rs`). `PlaybackStartBuilder`/`PlaybackReplan` stayed C# until the requests moved too: they are now
   `native/bale-core/src/player_session/` (`start_body.rs`, `replan_body.rs`), with the play's whole session.
5. **Meters and timing** (done, 56f5e34; verified on the console in 0.1.530: AV1 frame meter and
   late-frame trace, a progressive seek re-anchor, a 190 Mbps speed test, live bandwidth): `PlaybackFrameDeliveryMeter`,
   `PlaybackLateFrameTrace`, `PlaybackFrameRecordProcessor`, `PlaybackThroughputMeter`,
   `ConnectionSpeedMeter` and `PlaybackSeekReanchor`. The per-frame and per-read meters use a second
   ABI (`abi_meters.rs`): Rust owns each meter behind a handle (a `SafeHandle` in C#, freed by the
   GC), calls take `#[repr(C)]` structs and numbers, no JSON. ABI version 2. Since
   2026-12-27 the delivery meter and the trace are only reached through the frame record processor.

6. **Detail helpers** (done, 355a0e1; verified on the console in 0.1.531: six titles' Auto versions
   and routes, last-played precedence over display matching; owner 2026-11-15):
   `PlaybackFormatting.SelectVersion` (with Auto's display match), `Decodes`, `IsDolbyVision` and
   `ResolutionRank`. `CanManage` and the version notice now compute these in Rust instead of taking
   C#'s answers. The resolution regex follows .NET's Unicode `\d`/`\b`
   (`unicode-general-category`), and frame rates parse with .NET's `NumberStyles.Float` grammar.
   Detail label text (`VersionCompactLabel` and friends) followed in slice 26.

7. **HTTP streams** (owner 2026-11-15: "skeptical, but try it"). Step 0 is a go/no-go spike, not a
   port: `bale-debug.sh rusthttp` downloads the speed-test probe with a Rust HTTP + TLS stack (ureq,
   rustls, bundled webpki roots) inside the app, with the exact headers the C# client would send, and
   reports throughput and the thread's CPU time. Compare with `speed test` (C# `SocketsHttpHandler`),
   running `threads` alongside each. Port only if Rust connects from the app container and is at least
   as fast for no more CPU; otherwise remove the spike (ureq, `http_probe.rs`, `RustHttpProbe`, the
   debug route) and keep the streams in C#. (The port went ahead: ureq and rustls are the production media
   transport since. `rusthttp` and `fetchbench` were removed on 2026-12-22, when C# had no HTTP stack of its own left
   to compare with; the media faults are debug-server only, Cargo feature `debug-probes`.)

   Spike results (console, 0.1.532, 2026-11-15, remote server over wired Ethernet, app idle on Browse):

   | Run | Throughput | CPU over a 12 s sample |
   |---|---|---|
   | C# `speed test` 1 / 2 | 149 / 229 Mbps (last 3 s) | 0.017 / 0.035 cores (process) |
   | Rust `rusthttp` 1 / 2 | 177 avg, 189–190 Mbps last 3 s | 0.012 cores (process); thread 140–250 ms per 10 s |

   Rust connects from the app container (TLS with bundled roots works) and matches C# throughput, for
   somewhat less CPU per byte. At real stream bitrates (10–80 Mbps) either costs well under 0.01 cores.
   A third Rust run got HTTP 429: the probe endpoint rate-limits repeated tests.

   During real playback (0.1.532, 20 s `threads` samples, start=600 s): 4K HEVC original at 18.6 Mbps
   (FFmpeg demux, D3D11 decode, console tone map) used 0.36 cores in all, 0.26 of it on the unnamed
   system threads (.NET thread pool, Media Foundation, FFmpeg's demuxer and the network together) and
   0.075 on the UI thread. 1080p AV1 at 2.3 Mbps used 0.52 cores, 0.42 of it dav1d. Scaling the spike's
   cost per byte, the network share at 18.6 Mbps is about 0.003 cores, around 1% of playback's CPU.

   Owner's goal is control and lower latency/jitter, not CPU, so the next measurement is the player's
   own fetch pattern: `bale-debug.sh fetchbench` replays the range stream's 1 MiB range requests, three
   in flight, through the app's C# transport and through Rust, in four separate regions of the
   playing file (C#, Rust, Rust, C#), and compares time-to-first-byte and block-time tails.

   First run (0.1.534, 4K HEVC original playing, two rounds of 48 × 1 MiB, 3 in flight): medians were
   equal (time to first byte ~153 ms for both: the round trip to the remote server), but Rust's tail was
   worse (TTFB p95 290–615 ms vs 170–214; blocks over 500 ms: 3–4 per Rust run vs 0–1 per C# run). Each
   Rust run built a fresh connection pool, so its first blocks paid TCP + TLS handshakes while C# reused
   the player's warm pool. The benchmark now keeps one Rust pool for the app's lifetime and warms one
   connection per worker before timing.

   Warm rerun (0.1.535, three rounds, 12 runs of 48 × 1 MiB during 4K playback):

   | | TTFB p50 | TTFB p95 | TTFB max | Block p95 | Blocks > 500 ms | Throughput |
   |---|---|---|---|---|---|---|
   | C# (6 runs) | 144–147 ms | 168–232 | 235–580 | 280–603 | 5 in total (3 in one run) | 98–109 Mbps |
   | Rust (6 runs) | 162–167 ms | 220–259 | 233–271 | 299–737 | 3 (all in the first run) | 87–104 Mbps |

   Mixed: Rust's median time to first byte is ~18 ms higher in every run, its worst first byte is
   steadier (C# has occasional 480–580 ms spikes), and block tails and throughput are the same within
   noise. No clear latency win for a port.

   Owner 2026-11-15: lean towards Rust to keep GC out of the playback read path, which only works if
   Rust owns the whole path (its own IRandomAccessStream handed to Media Foundation/FFmpegInteropX,
   block cache, HTTP); C# would only create it and push refreshed auth headers. Step 1 before that
   port: close the ~18 ms median. ureq already sets TCP no-delay, but resolves DNS before looking in its
   pool (a lookup, on a spawned thread, per request); the benchmark agent now uses a caching resolver.

   With the caching resolver (0.1.536, three rounds during 4K playback):

   | | TTFB p50 | TTFB max | Block max | Blocks > 500 ms | Throughput |
   |---|---|---|---|---|---|
   | C# (6 runs) | 150–153 ms | 170–546 | 343–1224 | 3 (in 2 runs) | 93–115 Mbps |
   | Rust (6 runs) | 152–163 ms | 217–457 (217–255 after the first run) | 287–1058 | 4 (all in the first run) | 88–113 Mbps |

   The median gap fell from ~18 ms to ~5 ms, inside run-to-run noise. After its first run Rust had no
   block over 500 ms and its worst first byte stayed at 217–255 ms; C# still had occasional 0.5–1.2 s
   blocks. Step 1 passes; the stream port (steps 2–6) may go ahead.

   Step 2, the Rust range stream (`range_stream.rs`, handle ABI `abi_stream.rs`, C# `RustRangeStream`
   via `PlaybackMedia.OpenNativeStreamAsync`): the 1 MiB blocks of the C# `HttpRangeStream` it
   replaced, 32-block LRU, 2–16 prefetch, three fetch workers, one demand retry (since 2026-11-25 followed by the outage retry window,
   `retry_window.rs`, docs/player-plan.md "Playback reliability"), a joined failed prefetch retried as demand, and
   the sequential fallback (reopen past 256 KiB forward or backward). Readers share blocks by `Arc`,
   so an evicted block lives until its last reader drops it (C#'s leases). `close` wakes blocked reads
   before the SafeHandle frees the handle. Headers come from `SiloClient.CaptureHeadersAsync` for the
   media's captured profile plus the plan's stream headers. Tests (`RustRangeStreamTests`) run both
   stacks against a real loopback HTTP server: byte-exact random reads, one fetch per block, paced
   prefetch hits (9 of 10 blocks for both), the no-range fallback, retries, invalid ranges, waking a
   stalled read, and identical identity/credential headers. Deliberately breaking prefetch, the demand
   retry or the Content-Range check fails them.

   Since 2026-12-25 a film is read by the reader of the HuitzilAV media engine (`film_reader.rs` around its `SharedReader`,
   https://github.com/huitzilav/huitzilav, pinned by commit), over HTTP/1.1, HTTP/2 or HTTP/3, whichever the server has. The
   functions the app calls, the Windows stream (`winrt_stream.rs`) and the sign-in's renewal stayed. What Bale adds:

   - One client for all films (`film_reader/client.rs`), with Windows' certificate check. About 25 s of film are read ahead, in
     32 to 180 MiB.
   - Which servers have HTTP/3 is kept in the app's private folder between two starts (`known_servers.rs`, C# `FilmServers`),
     never logged, and deleted with every sign-in that leaves the device. Another network drops the kept connections.
   - The look-ahead below (`resume_ahead.rs`) tells the engine what the demuxer will want next (`film_reader/place.rs`).
   - Its demuxers read MKV and MP4 with H.264 or HEVC in every build (`film_reader/packets.rs`, `film/film_packets.rs`; owner,
     2026-12-28), and FFmpegInteropX takes their packets. FFmpeg's demuxer opens the rest from the same reader: other containers and
     codecs, a film that they refuse, and one without the sound or the subtitle that the viewer chose. A film that breaks in
     the middle on its data goes on there with FFmpeg, once. `bale-debug.sh packet-source off` leaves every film to FFmpeg, to
     compare; the log says `film packets open` or `film packets refused status=…`.
     On the Xbox (0.2.9032.471, 2026-12-28, medians, HuitzilAV against FFmpeg): starting a film in its middle takes 0.95 s against
     1.38 (MKV 1080p), 0.95 against 1.18 (MKV 4K) and 0.80 against 1.14 (an episode in MP4); a two-hour MP4 took 1.45 against
     1.42 in three rounds, 1.22 against 1.59 in twelve earlier ones. Starts from the beginning and skips are within 45 ms of
     each other or quicker.
   - Remuxes, HLS, pictures and API calls stay on `http.rs`: a remux is one stream that can't be asked for again.
   - Bale's older reader, described in the rest of this slice, stays for one version behind the debug builds' `ffmpeg-tune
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

   How a film opens, since 2026-12-23. Opening and resuming a film used to be a chain of requests, each sent once the one before
   was answered and a whole MiB of it was there: the length, the head, what the head points to behind the clusters, the index,
   the place. Now:

   - The opening asks for the first block (`bytes=0-1048575`) and keeps it. Before, it asked for everything, took the length from
     the answer and dropped the rest.
   - A read has its bytes as they arrive (`range_stream/arriving.rs`), not once the block is complete. What the player waits for
     goes before blocks fetched ahead, and a fetch that breaks off goes on at the byte it had reached.
   - A look-ahead (`resume_ahead.rs`) reads the same few Matroska elements as the demuxer, as they arrive, and asks for
     what the demuxer will want next: the elements behind the clusters that the SeekHead names, the index, and the block of the
     last cue at or before the player's start, which `bale_core_range_open` is told. It only fetches blocks early. When it doesn't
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

   Not yet matched (step 6): the C# client also sends Kiota's User-Agent, offers compressed encodings,
   and gets Kiota's automatic retries on 429/503 with Retry-After. (The 401 refresh is step 4, below.)
   Not used by playback yet.

   Step 3, the Rust IRandomAccessStream (`winrt_stream.rs`, windows-rs `#[implement]`): `ReadAsync`
   returns an `IAsyncOperationWithProgress` run on the Windows thread pool that reads the range stream
   straight into the caller's `IBuffer` memory (`IBufferByteAccess`), filling the request unless it is
   `Partial`. The buffer crosses to the pool thread as an `AgileReference`. Seek and
   Position share one atomic position; `Close` marks only the adapter closed, as the C# adapter did.
   The handle became a shared reference (`Arc`) so the WinRT object keeps the stream alive.
   `MediaRangeStream` is the base the player and its stats use. During the port the debug switch
   `stream-adapter rust` opened the Rust stream, with the C# one still the default.

   First console run (0.1.538, 4K HEVC original, 25 s, same position, alternating): the Rust stream
   played, but with 24–34 stream waits totalling 9–10 s against C#'s 3 waits and 1–1.6 s, and a per-fetch
   rate of ~15 Mbps against 136–159. Cause: block fetches stopped reading at the last expected byte, so
   ureq never saw the body end and closed the connection instead of pooling it; every block paid a new
   TCP + TLS handshake and slow start (loopback test: 11 connections for 10 blocks). Fixed by reading to
   the end of each response; `BlockFetchesReuseConnections` guards it.

   Retest (0.1.539, `stream-adapter rust`): parity with C#.

   | Run (25 s or a seek sequence) | C# stream waits / total | Rust stream waits / total |
   |---|---|---|
   | 4K HEVC from 50:00, round 1 | 3 / 1.15 s | 3 / 1.51 s |
   | 4K HEVC from 50:00, round 2 | 5 / 0.94 s | 5 / 1.04 s |
   | 4K VP9, three seeks | 17 / 4.1 s | 20 / 3.8 s |

   Also on Rust: Xvid AVI and 1080p AV1 software decode (0 late frames), H.264 system decode, three
   seeks per title, four rapid stop/start cycles with no hang, no errors logged. Not yet exercised:
   the Media Foundation (non-FFmpeg) route, for want of a library original that takes it.

   Step 4, credentials (the C# `SiloRequestHandler` rules). A 401 makes Rust call the owner's
   callback (`bale_core_range_set_refresh`, an `[UnmanagedCallersOnly]` C# method) with the
   generation of the rejected headers, once per generation however many fetches met it, and wait up
   to 15 s for `set_headers`; the request then retries once, and a second 401 is `Unauthorized` (7,
   an `HttpRequestException` with status 401), never retried again by the demand-fetch retry. C#
   forces the refresh with the rejected bearer (`CaptureHeadersAsync(..., rejectedAccessToken)`, so
   a token another request already rotated is reused), and ignores callbacks for headers it already
   replaced. On a failed refresh it hands back the old headers so the read fails now rather than
   after the wait. A 401 at open (no callback yet) is refreshed and retried from C#. One between the
   open and the callback's installation waits for it (`AuthClient::expect_refresher`, 2026-12-24). A
   one-minute timer also hands over a token the session refreshed ahead of expiry (two-minute
   margin), so playback should not normally meet a 401 at all. `close` clears the callback under its
   lock before returning, so the C# GCHandle (weak) is freed only after the last possible call.
   Loopback tests cover a mid-stream 401, a second 401, a 401 at open, the timer hand-over and a
   stale callback; removing the retry, the stale check or the hand-over fails them.

   Redirects (2026-12-21, `http_redirect.rs`; `Api::follow` for the API's requests): Rust follows them itself. One on
   the same scheme, host and port (or from a default-port http address to its https) keeps the headers; any
   other host gets no login, profile or device header and no request body, and its 401 never refreshes the
   login. Tests: `RedirectCredentialTests`, `BaleCoreApiTests` and the modules' own.

   Step 5, the forward-only stream (`progressive_stream.rs`, `abi_progressive.rs`): one response with
   no Range, only a 200 accepted (409 `RangeRefused` = 8, 401 refreshed and retried once at open). A
   pump thread reads 64 KiB chunks into a 256-chunk queue (16 MiB, as the C# channel); reads take the
   front chunk and never fail, ending the data at the body's end, after a fault or once closed, with
   `faulted` and `completed` as in the C# stream it replaced (`ProgressiveHttpStream`). One
   request carries the whole title, so it has no overall deadline, only a 30 s stall limit per body read (`timeout_per_read`); the C# stream
   waits for the server's stall reap instead. `close` frees the queue and wakes the reader; a pump
   inside a body read leaves when that read returns. The WinRT `IInputStream` (`winrt_stream.rs`)
   never faults, reading the buffer's capacity before touching its length, as the C#
   `ForwardInputStream` did. C# shares the contract through `MediaProgressiveStream`; `stream-adapter
   rust` opened it during the port.
   Loopback tests run both stacks for a full read, a truncated body and a 409, plus a 401 at open,
   close waking a blocked read, and the read-ahead bound; making truncation look complete, unbounding
   the queue or not waking readers on close fails them.

   Console A/B (4K HEVC, `delivery progressive`, `stream-adapter pooled|rust`, two rounds each): both
   played 40 s plus three reanchor seeks and a 20 s pause with no stall (position kept pace with the
   clock in every sample) and no errors; CPU was the same. Rust seeks were first ~0.4 s slower: opening
   the remux took 0.72–0.99 s against C#'s 0.33–0.42 s. A seek drops the remux's unfinished
   connection, and the Rust pool then had none, while the C# pool had just been warmed by the replan
   request, so every Rust open paid TCP and TLS handshakes. `RustTransport.WarmConnection` (a small GET
   at the public `/api/v1/health` route, read to its end) now runs when a Rust playback attempt starts,
   when a reanchor starts, and after each Rust progressive open, and idle connections live 60 s as in
   SocketsHttpHandler (ureq's default is 15 s, which expired spares between seeks). On 0.1.544 the
   open after a seek takes 0.30–0.38 s (C# 0.33–0.35 s); a start right after launch can still pay one
   cold connection (0.75 s, then 0.36 s).

   When DNS returns several addresses, the client alternates IPv4 and IPv6 and starts the next
   connect after 250 ms or immediately on failure. It prefers the last working address and drops
   the cached DNS answer if every attempt fails. The race shares the connect deadline.
   If TLS reports an unknown issuer, the client retries that hop once with the platform verifier.
   Windows can obtain missing intermediates and still applies its certificate policy. Later requests
   to that host go directly to the platform verifier. Both agents share DNS and working addresses.

   Step 6, the wire gaps, measured on the C# stream over the loopback server first. Every C# media
   request carries `User-Agent: kiota-dotnet/<version>` and `Accept-Encoding: gzip, deflate, br`, and
   Kiota's RetryHandler retries 429/503/504 three times, after Retry-After (seconds or an HTTP date)
   or else 3, 6 and 12 s, adding `Retry-Attempt: n`; when the retries run out the read fails without
   the stream's own demand retry (four requests in all). Rust now does the same (`http::retry_delay`,
   `call_with_retry`, error `Busy` = 9 mapped to a 503 HttpRequestException) for block fetches, the
   open probe, the sequential reopen and the progressive open; a range stream's `close` cuts a retry
   wait short. Since 2026-12-24 the User-Agent names Bale, its version and the console to the user's own server
   (`SiloRequestHeaders.UserAgent`), and only "Bale" anywhere else.
   Deliberately not copied: Accept-Encoding, since Silo serves media identity-encoded whatever the
   request asks (`apiv2/encoding.go`) and the Rust agent decodes nothing; and a C# quirk where a retry
   repeats the Silo identity headers (`X-Silo-Client: Bale, Bale`), because the retry passes through
   `SiloRequestHandler` again. Tests run both stacks for a retried 429/503 and for four busy answers;
   ignoring Retry-After or demand-retrying a busy block fails them.

   Final console A/B (0.1.546, `stream-adapter pooled|rust`; 30 s of play, then three seeks; stream
   waits as count / total wait):

   | Title | C# play | Rust play | C# after seeks | Rust after seeks | Seek time C# / Rust |
   |---|---|---|---|---|---|
   | 4K HEVC direct, round 1 | 4 / 1.31 s | 5 / 1.17 s | 12 / 2.61 s | 10 / 2.86 s | 0.54–0.68 / 0.69–0.96 s |
   | 4K HEVC direct, round 2 | 3 / 1.12 s | 5 / 1.56 s | 8 / 2.04 s | 9 / 2.56 s | 0.58–0.79 / 0.55–0.86 s |
   | 4K VP9 direct | 8 / 1.65 s | 8 / 1.54 s | 29 / 3.94 s | 25 / 3.31 s | 0.64–1.07 / 0.72–0.84 s |
   | 1080p AV1 software | 3 / 0.97 s | 3 / 1.57 s | 7 / 1.91 s | 6 / 2.29 s | 0.78–1.20 / 0.80–0.89 s |
   | 4K HEVC progressive | no stall | no stall | no stall | no stall | 2.70–3.03 / 2.88–3.25 s |

   AV1 had 0 late frames on both; pause and resume worked on both; CPU was within noise; no errors in
   the log over 47 Rust mounts. Verdict: parity, no measurable win or loss on this network.

   Decision (owner, 2026-11-15): the Rust streams are the default (f899b54), in release builds and as
   the debug switch's default. The C# streams (`HttpRangeStream`, `ProgressiveHttpStream`), their WinRT
   adapters and the `stream-adapter` switch were deleted 2026-12-19; until then the tests named above ran
   both stacks, and they now test the Rust streams alone. Checked on
   0.1.547: with no switch set, direct play logs `stream adapter=rust` and the forward-only delivery
   `rust-forward`. bale_core already carries route policy and the other ported slices, so there is no
   separate C# fallback if it fails to load. API calls followed in 12-22 (see "API calls, sign-in and
   pictures" below).

   Also from this decision: the console tone map now covers `server_remux_progressive` (af495b0), whose
   video is the source's own stream copy. On 0.1.547 the HLG title through the forced forward-only
   delivery plays via FFmpeg d3d11va with `Bale tonemap active` and a correct picture. Since 2026-11-16
   the HLS remux takes it too, through FFmpeg (see "HLS through FFmpeg" below).

   **HLS through FFmpeg** (owner, 2026-11-15; the default for every build since the console A/B
   below, owner 2026-11-16; Windows' HLS and its `hls-engine` debug switch were removed 2026-11-17). Silo's HLS is simple (checked in silo-server): one rendition, never an
   adaptive ladder (a multivariant playlist only attaches subtitle groups to its single variant);
   media playlists are complete VOD lists (`copy_keyframe_plan.go`, `GenerateFullManifest`) or
   FFmpeg's own append-only EVENT playlist while a copy remux is produced
   (`stabilizeCopyHLSRemountTimeline`); segments are MPEG-TS, or fMP4 after one EXT-X-MAP init, and
   either concatenates into one stream; long queries ride on EXT-X-DEFINE `{$silo_query}`. So no HLS
   client logic is needed beyond reading the playlist:

   - `hls.rs` parses it (single variant, EXT-X-DEFINE NAME/VALUE, VOD/EVENT, EXT-X-MAP) and refuses
     what it can't play (keys, byte ranges, discontinuities, gaps, parts, ladders, separate audio,
     QUERYPARAM/IMPORT) with `HlsUnsupported` (10): the player then remounts on Windows' source for
     that attempt. Every child URI is checked like `PlaybackMediaUrl.IsAllowedChild` (same scheme,
     host, port, media routes, no traversal; never escaped, so stricter); a differential test runs
     193 cases against the C# rule.
   - `HlsSource` feeds the init and segments, from the one holding the start time, into the
     forward-only pump (`BodySource`), re-reading a growing playlist every half target duration (up
     to 60 s per segment). Requests go through `AuthClient`, the range stream's headers, 401 refresh
     and busy retries, now shared; `NativeHeaderRefresh` is the C# side for both streams. Since
     2026-11-25 a failed request or a cut segment retries through an outage (`outage_budget.rs`) and
     each segment is scanned for media (`segment_media.rs`); docs/player-plan.md "Playback reliability".
   - Route: `hls_through_ffmpeg` sends HLS to FFmpeg's forward-only input (audio ordinal 0) and lets
     the console tone map cover `server_remux_hls`. The mount's clock starts at the opened segment
     (`PlaybackTimeline.StartingAt`, since FFmpegInteropX zeroes the first timestamp). Seeks inside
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
     far ahead of the remux, and text subtitles. Windows' HLS was the fallback for a playlist the
     Rust reader refused until 2026-11-17 (owner: removed so the engine player can take every route);
     such a playlist now fails to a replan.

8. **Buffering quality** (lowering quality when playback keeps buffering; not yet verified on the
   console). `BufferingQualityController` and `BufferingSignals` moved to `buffering.rs`, ported line
   for line from the C# port of silo-apple's `BufferingQualityController.swift` /
   `BufferingSignalMapper.swift` and the server's design (`docs/design/2026-10-17-buffering-quality.md`),
   comments and citations kept. The C# classes are thin wrappers with the same public surface, so the
   player page and the tests did not change. Stays C#: the records and enums the page reads, the
   wire spellings (`BufferingQualityWire`), `BufferingQualityPlans.From` (it reads a plan),
   `BufferingSignals.Apply`, the clock (`PolledBufferingQualityClock`), and the two meters keyed on
   the identity of C# stream objects, `PlanThroughput` and `MediaSilence`.

   - **ABI, until 2026-12-28** (gone since: the player's flows hold the controller and the signals themselves). It was
     `abi_buffering.rs`, a handle per controller, freed by its `SafeHandle`:
     `bale_core_buffering_create` / `_destroy` / `_call`. A call takes one JSON event (`type` plus its
     fields) with `now` (the clock's `ElapsedMs`), `mode`, `sends_fields` and `measured_kbps`, and
     returns `steps`, the `state` the page reads between calls (`pill`, `pill_pending`,
     `kept_estimate_kbps`, `current_plan_id`), and the event's answer (`returned` for `Back` and
     `StartDeadlinePassed`, `replan` for `ClientReplan`, `summary` for `RunningSummary`). The wrapper
     caches the state, so the per-tick reads (`Pill`, `CurrentPlanId`) never cross, and
     `SetCompetingPillVisible`, which the page reports every tick, crosses only when it changes (Rust
     ignores a repeat too). `LowerRung` and `StepDownEstimate` are plain `bale_core_call` functions
     (`buffering.lower_rung`, `buffering.step_down_estimate`). The signal mapper runs on every tick, so
     it takes the snapshot as six bits and returns at most two calls packed one per byte
     (`bale_core_signals_create` / `_destroy` / `_update` / `_plan_adopted` / `_invalidate` /
     `_note_request_failed` / `_note_data_arrived` / `_plan_has_run`); a tick with nothing to report
     allocates nothing. ABI version stays 2 (exports were only added).
   - **Measured throughput.** `MeasuredThroughputKbps` stays a C# callback; the wrapper reads it once
     before every call and passes the value in. The original read it only when a decision needed it,
     but nothing a call does changes what the page's callback reads (the plan's meter and the network
     generation), so the value is the same; the callback has no side effects. Since 2026-11-25 every
     Auto lowering carries `observed_rebuffer` and the figure only when it is below the delivered
     bitrate (slow-link evidence, docs/player-plan.md "Buffering quality"); `send_replan` decides it,
     and `Reference/BufferingQualityController.cs` got the same rule so the differential test still
     compares the two.
   - **Timers.** Rust decides every timer (long stall, suppression, rearm, pill) and its deadline and
     reports it as a step: `schedule` (timer, deadline) or `cancel` (timer). The wrapper mirrors each one
     onto the injected `IBufferingQualityClock`, one clock timer per Rust timer, and a firing comes back
     as a `timer` event. So the polled model is unchanged (the page fires the clock from its UI tick,
     on the UI thread), firing order is the clock's own (deadline, then scheduling order, interleaved
     with the page's debug stall timer on the same clock), and the test clock's `Pending` and
     `NextDueMs` still count the controller's timers. A timer scheduled over a waiting one of the same
     kind leaves the old one waiting, as the original's overwritten field did.
   - **Output order.** Steps come back in the order the original performed them; the wrapper takes the
     new state, then applies the steps in order, raising outputs through `Output` between the timer
     steps. An output handler may call back in (the page calls `ReplanRefused` from inside a replan it
     cannot send); that nested call applies its own steps and state before the rest. In the original
     every replan is the last thing a call does, so the nested call sees the same state.
   - **Not identical, deliberately:** an output handler sees the state as of the end of the call. The
     only difference this makes is during `PlanAdopted`: the outgoing plan's summary handler now sees
     the new plan's `CurrentPlanId` and the original saw null; the page's summary handler does not read
     it. Within one call Rust uses one `now`, where the original read the clock several times (the
     same value on the test clocks; at most a millisecond apart on `Environment.TickCount64`).
   - **Tests.** The C# suite runs unchanged against Rust: the 66 conformance vectors with and without
     buffering_quality_v1, `BufferingQualityControllerTests`, `BufferingSignalsTests`. Rust replays the
     same vectors file itself (`buffering/tests.rs`, `include_str!`) through a host harness that mirrors
     the wrapper and the polled clock, plus the signal cases and the JSON shape (`abi_buffering.rs`).
     `RustPortBufferingDifferentialTests` runs the originals (`Reference/`) and the port side by side on
     400 random streams of 200 events (plans, waits, pills and answers, mode and measurement changes,
     re-entrant refusals, debug stall timers on the same clock), comparing every output, its time, and
     the state and pending timers after each event, and requires every action, notice, pill and replan
     field to occur. Allowing a negative `started_ago_ms`, which no vector uses, fails it.

### Rail model (owner 2026-12-03, next after the card overlays)

ui-spec §2.3 rule 7 on Xbox. The model is Rust in `native/bale-core` behind the C ABI: slot math and the
row's exact extent (count × pitch), the offset for a remembered card, which indexes are visible, faded and
prefetched, focus moves (neighbour, edge stops, Explore all), and the §6.7 focus-memory store. The XAML side
is a thin rail control: it asks the model for positions and the offset, places a fixed pool of card views
there, animates the offset, and reports input and focus. It reads no size back from XAML. It replaces the
stock ListView in Home rows first, then the other pages, and deletes the wrappers built around the stock
list (measured panel swap, extent waits, drift repair, slot-offset retries). The C# `RailSlotLayout` and
`FocusMemory` tests become the port's differential tests. This was the first UI-logic slice, from before the
Rust UI rewrite (12-11) replaced the XAML layer.

Focus memory on Xbox (moved from ui-spec §6.7 rules 7–9 (old numbering) when behavior-spec.md took over, 12-03):
`bale-debug.sh focus-memory` prints the store (page entries, zones, item ids, hints), so a wrong return shows
what was remembered, not what the screen looked like. Each page that moves to the store deletes its old restore
code (departure capture, drift repair, slot hold, `IRestoresFocus`/`FocusRetry` loops); layout v1's restore code
goes with layout v1. CI tests cover sequences such as: focus card 2 of row 1 → Detail → row 1 reorders → Back;
item removed; row removed; rows added above; Back twice; a tab switch and return; playback and return. New tests
cite behavior-spec rule IDs (RT-*, FR-*, PM-*).

#### Rail model (phase 1) (2026-12-03)

Phase 1 builds the model and changes no behaviour: no XAML, `Rail.cs` and the pages are untouched. Phase 2 puts a thin
rail control on it in Home rows.

- **Moved to Rust** (`native/bale-core/src/rail/`): `RailSlotLayout` (measure, metrics, snap/max/extent,
  `ScrollOffset`, `RestoreOffset`, focus-lift bounds; `layout.rs`), `ArtworkWindow`, `MenuArtworkBudget` and
  `MenuArtworkPlan` (`artwork.rs`), `FocusMemory` and `BrowseFocus.Resolve` (`focus.rs`). The C# types keep their
  public API and forward. `BrowseFocus.CardKey` stays C# (it reads `CardMenu.IsProgressRow` and the C# card records);
  C# passes each card's key across. Ids cross as UTF-16 code units, so comparisons stay .NET's ordinal ones; the
  zones read-out (`FocusMemory.Zones`, debug only) comes back as JSON, where an unpaired surrogate turns into U+FFFD.
- **New: the rail model** (`model.rs`, C# `Bale.Core.Browse.RailModel`): created from a slot layout, a card count
  and whether Explore all follows. It answers an item's x, card size, pitch, the exact extent (side inset + count ×
  pitch + trailing inset), the end offset, the offset for an index in a slot (§6.7 rule 4, `FocusAt`/`OffsetFor`), a
  reveal (`FocusIndex`), Left/Right steps with edge stops (`Step`), count changes (`SetCount`: focus clamps to the new
  end, offset snaps into range and keeps focus shown), the windows at any offset (visible, on screen, with edges +
  one ahead = `ArtworkWindow.ForRail`, prefetch two more) and the view's pool size (cards that can meet the canvas + 1;
  11 on Home's poster rows). Step rules are `Rail.cs`'s, unchanged: steps start from the offset the rail chose, walk
  the visible slots without scrolling, scroll one pitch past the first/last slot, index 0 goes to 0, short rows never
  scroll, Left on the first and Right on the last item stop.
- **Not ported**: `RailSlotHold`, `RailSlotPlace`, drift repair and `RailScrollState`'s held-key pacing. The first
  three exist because the stock list estimates its extent; with an exact extent they go away in phase 2 (§6.7 rule
  8). Pacing is input timing for the view, not geometry.
- **ABI** (`abi_rail.rs`, version stays 2, exports only added): stateless layout calls take a `#[repr(C)]`
  `SlotLayout` by pointer; the focus store and the rail model are handles (`SafeHandle` in C#, `Mutex` in Rust);
  rows cross as `RowsArg` (UTF-16 id lists, per-row card counts and Explore-all flags). C# side:
  `src/Bale.Core/Native/BaleCoreRail.cs`.
- **Tests**: Rust unit tests in each `rail/` file and `abi_rail.rs` (20 cards + Explore all: index 19/20, offset
  1410.5 and extent 2370.5 on Home's v2 poster layout; count changes on return; Explore all as a remembered target;
  the pool covers every offset). C#: `RustPortRailDifferentialTests` runs the originals in `tests/Bale.Core.Tests/Reference`
  against the Rust-backed types on random inputs (measure incl. its errors, every layout method, windows, budget, plan,
  Browse's return, random focus-store sequences); `RailModelTests` covers the model through the wrapper; the existing
  `RailSlotLayout`, `FocusMemory`, `BrowseFocus`, `ArtworkWindow` and `MenuArtworkPlan` tests pass unchanged.
- **Removed later (2026-12-19)** as unused once the Rust UI (`native/bale-ui`) replaced the XAML rails: the rail
  model (`model.rs`, C# `RailModel`, the `bale_core_rail_model_*` exports) and `MenuArtworkBudget`/`MenuArtworkPlan`
  (the `bale_core_rail_artwork_capacity`/`headroom`/`plan` exports), with their tests. bale-ui keeps its own copies.
- **Removed 2026-12-22**: the C# `BrowseFocus.Resolve` and its export `bale_core_rail_browse_resolve`. The landing's rows
  live in Rust now ("Page data" below), and `catalog/landing.rs` calls `resolve_return` itself. The rest of `BrowseFocus` went on 2026-12-26 with the C# landing page.
- **Removed 2026-12-23**: the focus store's rules for rows of cards (`FocusMemory.Remember`, `ObserveRows`, `ResolveZone`,
  `ResolveItem`, `ItemCount`, the progress key and `RowsArg`; `bale_core_rail_item_count` and
  `bale_core_rail_memory_remember`/`observe_rows`/`resolve_zone`/`resolve_item`). `BrowseFocus.CardKey` is
  `Row::card_key` in `catalog/rows.rs`. The rest of the store went the same day (`FocusMemory`, `CalendarFocus`, the other
  `bale_core_rail_memory_*` exports, `offset_for_slot` and `bale-debug.sh focus-memory`): Calendar was its last user, and
  its month finds the card to return to by itself ("Page data", `calendar_calls/month.rs`).

#### Rail model (phase 2) (2026-12-03)

Home's and the library landings' slot rows (BrowsePage's `RowTemplate`) draw from the model; Detail, Calendar and rows
without a slot layout keep the stock ListView. `bale-debug.sh rail-view [model|list]` switched rows built afterwards
(memory only, default `model`) for a console A/B (removed in phase 3).

- **`Controls/RailView.cs`**: a code-only `UserControl` → `Grid` (the edge fade clips it) → `RailViewport` (clips to the
  row; top/bottom focus headroom from the configured ListView's padding, so the row keeps its height) → `RailStrip`
  (cards at `X(i)`, moved by one `TranslateTransform`). A fixed pool of `RailItem` (`ContentControl`, the row's template
  selector) of `PoolSize` views is rebound as the row moves: `RailRealization` (Core, tested) binds both ends of a step,
  the focus moving in and out, then the faded edges and one ahead; views keep the card they show while it stays in range.
  Layout numbers are cached after each model change.
- **Input**: Left/Right on a card → `RailModel.Step` with `RailScrollState`'s held-key pacing; the target is bound, then
  focused, then the strip slides (Storyboard, 250 ms cubic ease-out: the stock ChangeView animation has no public
  duration, 250 ms is the pace stand-in it was measured against). Ends stop. Up/Down stay with the page. Focus arriving
  another way re-syncs the model (and reveals the card if it was off its slots). Presses no one else handles (Explore all)
  raise `ItemInvoked` on release; media cards stay the card menu's.
- **Page** (`BrowsePage.RailView.cs`): a return places a row's saved offset at once (`PlaceSaved`, layout v1's tree
  restore) or Home focus memory's position (`FocusAt`/`PlaceAt`), binds the card and focuses it in one pass. Artwork
  windows come from `RailModel.Windows`. The model view's `MediaRail` keeps its public surface; `CardFocused`/`CardBlurred`
  senders are the rail view.
- **navlog**: `rail rowN shown card=… items=… offset=… shown=… extent=… max=… focus=… pool=… realized=a-b bound=… kind=model`,
  plus `restore` and `capture` lines with the same numbers.

Phase 3 (after console verification) deletes, for these rows and then for every page that moves over: `Rail.cs`'s
measured-panel swap (`MeasuredItemsPanel`, `PlaceStoredOffset`, `ClearMeasuredPanel`, `MeasuredHomeRail` in
BrowsePage.xaml), `RailSlotHold` and `RailSlotPlace` (`TryRestoreSlotOffset`, `SlotSettled`, `ReleaseSlotHold`,
`WatchHold`/`OnHeldLayout`, `Depart`, `CaptureSlotOffset`, `_unloadedSlotOffset`), drift repair (`OnViewChanged`'s
`_driftRepairs`), `TrySetSlotOffset`/`Reveal`/`PinAfterLayout`/`ScrollToSlot`, BrowsePage's extent waits and slot retries
(`TryRestoreRailOffset`, `FinishRailSetup`, `RailSettled`, `SlotSettleWaits`, `ShowCardFocusAfterLayout`, the
`FocusRetry` slot loops in `TryFocusRow`/`RestoreCardFocus`/`MoveStoredHomeFocus` and its `GiveUp` panel fallback,
`DepartRails`), the ListView in `MediaRail` with the `rail-view` switch, and `scroll-row`'s ScrollViewer path (park
through `RailView` instead). Detail's rails need a `RailView` with the episode/cast/trailer templates, `Pin`/`Center`
modes (season chips centre) and their own focus visuals; Calendar needs its pill/day selection driving `FocusAt` and its
6-slot layout.

#### Rail model (phase 3) (2026-12-03)

The stock-ListView path for Home's, the library landings' and compact For You's slot rows is deleted after the console
check of phase 2 (0.2.940: row ends, Explore all and its focus ring, Back from Detail, Explore all and playback returns,
fast scrolling, Up/Down). The model is the only path for these rows; behaviour is unchanged.

- **Deleted**: the `rail-view` debug switch (`RailViewMode`, `/rail-view`); the measured-panel swap
  (`MediaRail.MeasuredItemsPanel`, `MeasuredHomeRail`, `Rail.PlaceStoredOffset`/`ClearMeasuredPanel`) and Rail's Home
  focus-memory gate (`FocusMemoryEnabled`); in BrowsePage the slot waits and holds (`SlotSettleWaits`, `RailSettled`,
  the slot branches of `TryRestoreRailOffset`, `TryFocusRow` and `RestoreCardFocus`, `ShowCardFocusAfterLayout`), the
  per-row `Rail.Depart` (`DepartRails` is now `FixDepartFocus`: it only fixes the return focus), and Home focus memory's
  ListView branches with their `GiveUp` panel fallback (`FocusStoredCard`, `PlaceStoredOffset`).
- **Stays, and why**:
  - `MediaRail`'s ListView: Detail, Calendar, Search, Requests and request-detail rails use it, and For You outside the
    compact marquee has rows without a slot layout. On a slot row it stays collapsed and empty and only carries the
    configured padding and margins the rail view copies.
  - BrowsePage's ListView path for those non-slot rows: `FinishRailSetup` and `TryRestoreRailOffset` (plain offset
    restore after the extent is measured), the `FocusRetry` loops in `FocusRow`/`RestoreCardFocus` (also used by rail
    views not built yet), `Rail.Reveal`/`PinAfterLayout`.
  - `Rail.cs`'s slot machinery (`RailSlotHold`/`RailSlotPlace`, `TryRestoreSlotOffset`, `SlotSettled`,
    `ReleaseSlotHold`, the hold watch, `Depart`, `CaptureSlotOffset`, `_unloadedSlotOffset`, drift repair,
    `TrySetSlotOffset`, `ScrollToSlot`, `ResetSlotPosition`): Detail's rails (episodes, cast, trailers, similar,
    collections) set `SlotLayout` and use all of it; Calendar sets `RailSlotLayout.Calendar`.
  - The legacy (non-focus-memory) Home return: shipping builds had no focus router yet, so it was the production path
    until phase 4 below removed it.
- **scroll-row** works on rail-view rows: it moves only the strip (`RailView.DebugPark`), never the model, so the next
  Left/Right slides from the parked spot to the model's next slot. ListView rails and grids keep `ChangeView`.
- **To move Detail and Calendar over later**, Detail needs a `RailView` with the episode/cast/trailer templates and
  their focus visuals, `Pin`/`Center` modes (season chips centre), its section anchors and Memory return
  (`DetailPage.Memory.cs` capture/restore through the model instead of `CaptureSlotOffset`/`TryRestoreSlotOffset`) and
  layout v2's per-rail slots; Calendar needs its pill/day selection driving `FocusAt`, per-row memory and its 6-slot
  layout. When both have moved, `Rail.cs`'s slot machinery and `RailSlotHold.cs` can go.

#### Rail model (phase 4: all builds) (2026-12-03)

Owner decision 2026-12-03, after the phase 3 console check of the focus-memory return (Back from Detail at a row end in
141 ms with no snap, Explore all and playback returns, fast scrolling, Up/Down): the §6.7 focus-memory store, the XAML
focus router and Home's focus-memory return are part of every build, not only `DEBUG_SERVER` ones.

- **Moved out of `DEBUG_SERVER`**: `Services/XamlFocusRouter.cs`, `BrowsePage.FocusRouter.cs`, `ShellPage.FocusRouter.cs`
  (with the shell-owned `HomeFocusMemory`), `DetailPage.FocusRouter.cs`, `BrowsePage.FocusMemory.cs`; the App key
  hooks (`TryDirection`, `TryBack`, the repeat-Back guard, `NoteLandingFocusInput`); the shell's Home focus guard and
  top-bar menu dwell; Browse's focus-memory wiring (store hand-off, row observation, `PlaceAt` on attach, measured row
  heights, apply/return restores); Detail's focus generations and routed replacements (episodes, collections); the
  overlay zones (`CardMenuHost.RouterOverlay`, card/More/selector menus, `OverlayMenuPanel`, dialogs, sign-out) and
  `Rail.ItemAtSource`/`FocusRoutedItem`.
- **Stays debug-only**: `bale-debug.sh focus-memory` (`XamlFocusRouter.DescribeMemory`, `TrackHome`), navlog `home`
  and `rail` lines (`RailView.DebugNote`), the Home return breakdown and the re-entry ablations. A focus move that
  gives up logs its reason (`Home: focus memory gave up (…)`) in every build.
- **Deleted**: the `focus-router` switch (`XamlFocusRouter.Enabled`/`Describe`/`SetEnabled`, the saved
  `DebugFocusRouter` setting, `/focus-router`, the `bale-debug.sh` command, `HomeFocusSwitchChanged` and
  `LandingFocusSwitchChanged`) and the legacy Home return it fell back to: `UsesHomeFocusMemory` (now `IsHome`), the
  index-based restore in a Home read's apply (`RestoreCardFocus(preserveScroll: previous == RememberedTarget())`), the
  snapshot resolve of Home's focused row on a tree rebuild (`BrowseFocus.Resolve(shown, view.Focus)`), the return's row
  re-pin in `RestoreTreeOffsets` (`_returnPinsRow`, now a local of `RebuildHomeRows`) and Home's branches of
  `RestoreCardFocus`'s retry. Library and For You landings keep the snapshot restore (`BrowseTreeRestore`,
  `RememberedTarget`, `_returnFocus`, `RestoreTreeOffsets`).
- **Compile check of the shipping build**: CI's debug-server Xbox job ends with a plain `msbuild` Build of
  `BaleDebugServer=false` (no MSIX, no AOT, nothing published). Locally, `scripts/check-cswinrt.sh --release` compiles
  the shipping C# on Linux; besides XAML-pass noise, a name that is not an `x:Name` in its `CS0103`/`CS1061`/`CS0117`
  errors is code that only exists under `DEBUG_SERVER` (that is how `Rail.ItemAtSource`/`FocusRoutedItem` were found).

#### Rail model (phase 5: Detail) (2026-12-03)

Detail draws Episodes, Cast, Trailers, Collections and Similar in `RailView` in all builds. Each uses its
existing card template and focus treatment. Layout v2 uses the `LayoutTokens` Wide, Cast and Poster presets.
Compact uses the existing HomeLandscape and HomePoster grid, with square cast art. V1 derives a slot count
from its configured card size, gap, insets and the Xbox canvas width. Its final offset now lies on a whole slot
(FR-8). The existing header and padding configuration lives in the shared `MediaRail` host. The season chips
still use the centering `Rail` attached to their ItemsControl.

- **Episode window (PM-Series-1/3/4/6, TM-11, FR-11):** Rust's `rail/seasons.rs` computes the five-season
  window, contiguous loaded run, season-to-index ranges and index-to-season lookup, and slot compensation for
  insertions and evictions. C# requests the neighbouring seasons through `DetailFeed`, presents the existing
  grid skeleton at an unloaded edge and gives the focus router only real episode indexes. A late fill preserves
  the current episode's view and slot, including during a step animation. The next direction input can reach
  the new cards. No single-season edge step is needed.
- **Artwork:** five seasons hold episode data. Realized slots acquire stills through the normal artwork path
  and release them when their view is recycled. Skeletons use no bitmaps. This keeps rail texture residency
  bounded by the pool within Xbox's 3328 MiB shared app memory and 2857 MiB GPU budget.
- **Season selection and player return (PM-Series-2/4/5, TM-10):** the 70 ms dwell selects the season and places
  its first episode. Playback Back resolves the successor before the fade, including a numbered-season crossing
  if the player finished before its Up Next read. A partly watched episode retains its return target.
- **Return (RT-3/7):** Detail uses the same Rust focus-memory store with keys from its already ordered card
  rails. Each rail restores the item by id or index hint and the remembered slot through `RailView.PlaceAt`.
  PageFrame applies focus in the prepared tree. The Details page keeps the exact vertical and season-chip
  offsets for its own ScrollViewers. `layout-check page=detail-series` reads the owned episode shelf.
  `focus-memory` includes Detail's card positions when Detail is active, and `navlog` reports its model rails.
- **Remaining work:** Calendar still sets `RailSlotLayout.Calendar` on a stock rail. Search, Requests,
  Request Detail and non-slot For You still use ListView-backed paths. `Rail.cs` and its slot machinery stay
  until the remaining callers migrate. The Home rail API and existing ABI exports stay compatible.

#### Rail model (phase 6: Calendar and For You) (2026-12-03)

Calendar's day rows and the standalone For You feed's v1 rows draw in `RailView` in all builds; no Browse or Calendar
card row uses the stock ListView any more. Card sizes are unchanged in every layout mode.

- **Calendar day rows (PM-Cal-1/3, RT-1..3, RT-7):** each day shelf decides `UseModelView(RailSlotLayout.Calendar)` in its
  `Loading` (the 6-slot 124x186 layout it already used through `Rail.SlotLayout`, pinned against Skyline.xaml). The page
  keeps choosing every entry (`SuppressEntryRedirect`): the strip's Down and Select on a day focus the day's first card,
  Up/Down between rows the row's remembered card (`FocusItem`, which keeps the row where it stands when the card is in
  view). Calendar owns a Rust `FocusMemory` for the page's life: zone = `CalendarFocus.DayZone(date)` (RT-2: day +
  content id), written on every card focus with index and slot hints. The Detail return still locates the event in Core
  (`CalendarWeek.Locate`, which follows a corrected air date to its new day), then places the remembered slot with
  `PlaceAt` before focusing without animation. `focus-memory` lists the Calendar store while Calendar is shown; navlog
  `rail` lines name the day zone. Calendar has no `layout-check` page yet (future work, phase 7).
- **Week strip (PM-Cal-2):** not a card rail; it stays an ItemsControl with its `Rail` for selected-day entry. Calendar is
  not routed by the frame's `XamlFocusRouter` (only Detail and Browse landings are), so its keys reach the page; every
  Left/Right in the strip is now decided in the page's `PreviewKeyDown` by `CalendarFocus.MoveInWeekStrip` (days, the
  week arrows, Today), before the dates' Rail sees the key, instead of through `Rail.EdgeReached`.
- **For You v1 rows (FR-8):** `RowView.SlotLayout` is never null now. Outside the compact marquee and layout v2 it is
  `HomeRowVirtualization.ForYouSlotLayout`: `RailSlotLayout.FromFixedCards` over the sizes v1 draws (88x132 posters with
  8 slots, 180x101.25 thumbs with 4, 48 epx sides from SkylineBrowseRailInset, 20 epx gap from SkylineCardItemGap). The
  row keeps SkylineBrowseRailStyle and its default glow (`RowView.FixedCards`); the only visible change is the row end on
  the last whole slot. These rows now get Browse's model paths: saved-offset returns (`PlaceSaved`), focus-router
  bindings and the tree capture.
- **Deleted**: Browse's ListView row path (AttachRail's `Rail` branch, `FinishRailSetup`, `TryRestoreRailOffset`, the
  ListView branches of `TryFocusRow`, `RestoreCardFocus`, `OnRowsGettingFocus`, `OnRowsLayoutUpdated`, the router binding,
  artwork windows, offset capture and release, `LiveCard`, `TreeRailList`), `Rail.EnsureScroller` and
  `Rail.PinAfterLayout`; Calendar's `ShelfList`, `OnCardClick` and `FocusDateEdge`.
- **Left for the final deletion:** `Rail.cs`'s slot machinery has no caller left: the `SlotLayout` property and
  everything behind it (`RailSlotHold`/`RailSlotPlace` in `RailSlotHold.cs`, `TryRestoreSlotOffset`, `SlotSettled`,
  `ReleaseSlotHold`, the hold watch, `Depart`, `CaptureSlotOffset`, `_unloadedSlotOffset`, drift repair, `TrySetSlotOffset`,
  `ScrollToSlot`, `ResetSlotPosition`, the slot branches of `Reveal`, `FocusFirst` and `OnGotFocus`). `Rail` itself stays
  for non-card and stock lists: Calendar's filter pills, week dates and state actions, Detail's season chips
  (`Center`), Search, Requests and Request Detail rails (`MediaRail.Attach`), Settings pickers, profiles, dialogs and
  toolbars; `XamlFocusRouter.RailZone(Rail)`/`FocusRail`/`ItemIndex` and `Rail.ItemAtSource`/`FocusRoutedItem` serve the
  season chips. `MediaRail`'s ListView stays for Search and Requests.

#### Rail model (phase 7: slot machinery deleted) (2026-12-03)

Console check of 0.2.949 passed (week-strip edges, strip to first card, per-row memory, Detail opens once, Back to the
same card, Home row-end return, layout-check). Every card row on every page that had a slot layout now draws in
`RailView`, so `Rail.cs`'s slot machinery is gone.

- **Calendar PM-Cal-3, both halves:** `CalendarFocus.SelectDay` (Select on a day: its first card, else the first card
  of the next day with events in the shown week, else focus stays on the day) and `CalendarFocus.SelectedDayForCard`
  (a focused card selects its day in the strip; selection state only, no focus move or scroll, so the strip's entry, the
  selected day, is that card's day when Up leaves the rows).
- **Deleted:** `Rail.SlotLayout` and everything behind it: `RailSlotHold.cs` (`RailSlotHold`, `RailSlotPlace`,
  `HeldLayout`), `TryRestoreSlotOffset`, `SlotSettled`, `ReleaseSlotHold`, the hold watch (`WatchHold`, `OnHeldLayout`,
  `HeldOffsetShows`, quiet passes), `Depart`, `CaptureSlotOffset`, `_unloadedSlotOffset`, drift repair in
  `OnViewChanged` and the `scroll-row` park it honoured (`Rail.DebugParkedScroller`), `TrySetSlotOffset`,
  `ScrollToSlot`, `SlotOffsetNow`, `ResetSlotPosition`, the slot branches of `Reveal`, `FocusFirst`, `OnGotFocus` and
  `PrepareHorizontalStep`, and the slot navlog notes (`DebugNote`, `DebugSlotState`, `DebugPanelState`). Their tests
  went with them.
- **What `Rail.cs` still does** (non-card rails and stock lists): Left/Right edge stops with `EdgeReached` and held-key
  pacing (`RailScrollState`); entry on `EntryItem`/`Remembered` in `GettingFocus`; `Pin` (focused item to the start
  padding) and `Center` (season chips); `Reveal` (`ScrollIntoView`), `Focus`/`FocusItem` with
  `preserveHorizontalOffset` (Requests, Request Detail: focus without pinning), `FocusFirst` (Requests); the list's
  bring-into-view stops at the rail; `ItemAtSource`/`FocusRoutedItem` for `XamlFocusRouter.RailZone(Rail)`,
  `FocusRail` and `ItemIndex` (Detail's season chips); `HasFocusWithin`, `FindChild` and `Epx` helpers. Users: Calendar's
  filter pills, week dates and state actions, Detail's season chips, Search, Requests and Request Detail
  (`MediaRail.Attach` and its ListView), Settings pickers, profiles, Home section editor, dialogs and toolbars.
- **Future work:** a `layout-check` Calendar page and migrating Settings and Search to the shared router.

### Next candidates (review 2026-12-05, not scheduled)

A read-only review of the C# at 2b04ba82 for what to move next. Owner (2026-12-05): the goal is moving away from
C#, not memory; saved for later. Order by C# logic removed; line counts are approximate, gains unmeasured. Each
slice follows the usual pattern: the C# wrapper keeps its API and the existing C# tests are the parity suite.

| Order | Slice | C# moved | Main files | Notes |
|---|---|---|---|---|
| 1 | Intro/recap/credits skip (done) | ~570 | Playback/IntroSkipPrompt.cs, PlaybackSkipMarkers.cs, PlaybackMarkers.cs | Ported to `skip_markers.rs` / `abi_skip_markers.rs` (`SafeHandle`, explicit clock, fixed-layout tick results); `IntroSkipPromptTests`, `PlaybackSkipMarkersTests`, `MarkerTimelineTests` pass unchanged, plus `RustPortSkipMarkersDifferentialTests`. Since 2026-12-27 only the player's controls in Rust use them ("The player's controls" below): no C# access any more |
| 2 | Focus decisions (done) | ~410 | Browse/FocusRouter.cs, FocusMap.cs | Ported to `focus_router.rs` / `abi_focus_router.rs` (immutable `SafeHandle` cached per `FocusMap`, fixed-layout per-move args/results with no per-move string allocations); `FocusRouterTests`, `GridFocusRouterTests`, `CalendarFocusMapTests`, `SearchFocusMapTests` pass unchanged, plus `RustPortFocusRouterDifferentialTests`. Removed 2026-12-26: every page in Rust moves its own focus, and the Calendar was the last to use it |
| 3 | Track preference matching (done) | ~455 | Playback/PlayerTrackPreferences.cs, Detail/PlaybackTrackChoices*.cs | Ported to `track_preferences.rs` over `bale_core_call` (JSON); one module serves both Detail and the player while keeping each path's current owner-key, bounds and subtitle-identity rules; `PlayerTrackPreferencesTests`, `SeriesAudioChoiceTests`, `PlaybackSelectorTests` pass unchanged, plus `RustPortTrackPreferencesDifferentialTests`. Since 2026-12-27 the picks made in the player belong to the play itself (`player_session/track_picks.rs`), and `PlayerTrackPreferences.cs` is gone |
| 4 | Remote/hold-key input state (done) | ~310 | Playback/PlaybackControls.cs, PlaybackRemoteKeys.cs | Ported to `playback_input.rs` / `abi_playback_input.rs` (`#[repr(C)]` state structs owned by C# wrappers, no heap handles or per-call allocations; `PlaybackControlsText` stays in C#); `PlaybackControlsTests`, `PlaybackRemoteKeysTests`, `DebugPlaybackControlTests`, `TrailerLaunchTests` pass unchanged, plus `RustPortPlaybackInputDifferentialTests`. Since 2026-12-27 nothing of it has C# access any more ("The player's controls" below); its cases are replayed in `recorded_scripts.rs` |
| 5 | Seek maths and decisions (done) | ~120 | Playback/PlaybackTimeline.cs, PlaybackSeek.cs, PlaybackReplanSeek.cs, PlaybackStartPosition.cs, branches of Xbox PlayerPage.Seek.cs | Ported to `playback_seek.rs` / `abi_playback_seek.rs` (fixed-layout scalars and nullable seconds, no per-call allocations); `PlaybackTimelineTests`, `PlaybackSeekTests`, `PlaybackReplanSeekTests`, `PlaybackStartPositionTests` plus `RustPortSeekDifferentialTests` |
| 6 | Production D3D11 decoder probe | ~200 | Xbox Services/HardwareDecodeProbe.cs | Done (`native/bale-gpu/src/decode_probe.rs`): typed `windows-rs` D3D11 video-device walk, versioned report struct + `bale_gpu_decode_probe_release`; read by `native/bale-native/src/console/decoders.rs` since 2026-12-28 |
| 7 | Progress/stop reports and the journal (done) | ~120, then ~400 | Playback/PlaybackProgressReporter.cs, PlaybackJournal.cs, FilePlaybackJournal.cs | First the pure rules (`playback_progress.rs`: position validation, the 10 s content-movement threshold, the 10 s heartbeat, sequence numbers, receipt validation, stop planning and 250/500 ms retries, journal key replacement and 8-tombstone pruning). Since the player session moved, also the rest, in `player_session/`: the journal file (`journal.rs`, the same `playback.v1.json`), the reporter (`reporter.rs`) and its one queue per viewer (`reporter_queue.rs`), behind `abi_player.rs`. C# keeps `PlaybackProgressReporter` as the way to ask. `PlaybackJournalFileTests` proves that each language reads the other's file, and `RustPortProgressDifferentialTests` compares the reporter with the C# one it was |
| 8 | Throughput evidence (done) | ~140 | Playback/PlanThroughput.cs, SegmentThroughput.cs | Ported windowing, delta accumulation and kbps bounds to `throughput.rs` / `abi_throughput.rs` (fixed-layout `#[repr(C)]` state structs owned by C# wrappers, no heap handles or per-call allocations; C# keeps stream-object identity checks); `BufferingQualityRequestTests` and `PlaybackThroughputMeterTests` pass unchanged, plus `RustPortThroughputDifferentialTests` |
| 9 | PGS subtitle scheduling (done) | ~50 | Playback/PgsSubtitleRange.cs, pure scheduling in Xbox PlayerPage.PgsSubtitles.cs | Ported window math (`At`, `Contains`, `NeedsRefresh`), refresh planning (`PlanRefresh`), video dimension clamping and 10 s retry backoff to `pgs_schedule.rs` / `abi_pgs_schedule.rs` (fixed-layout scalars/structs, no heap handles or allocations); `PgsSubtitleRange.RequestUri` (UriBuilder) and `PlayerPage.PgsSubtitles.cs` overlay binding, fetch/cancellation, semaphore, clock push and logging stay in C#; `PgsSubtitleRangeTests`, `PlaybackPgsLifecycleTests` and `PlaybackSubtitlesTests` pass unchanged, plus `RustPortPgsScheduleDifferentialTests`. Since 2026-12-27 all of it is Rust ("The player's subtitles" below) |
| 10 | Subtitle & font staging (done) | ~120 | Playback/PlaybackSubtitles.cs (`PlaybackSubtitleText`, `SubtitleFontBundle`), Playback/PlaybackMedia.cs (`StageSubtitleAsync`), Xbox `PlayerPage.Subtitles.cs` & `SubtitleOverlay.cs` | Ported UTF-8/UTF-16 BOM text normalization, streaming JSON + base64 font-bundle parsing (64 KiB read buffer, never buffering the 46 MiB wire JSON), and authenticated Rust HTTP fetch (`ureq`, identity transfer, 401 refresh-once, cooperative cancel/timeout) to `subtitle_stage.rs` / `abi_subtitle_stage.rs` behind a `SafeHandle` (`StagedSubtitle`); `SubtitleOverlay` borrows native pointers directly into `bale_gpu` with zero managed copies, and `PlayerPage.Subtitles` skips duplicate `AddFont` calls when reusing a cached payload on the same kept overlay. Stays in C#: `PlaybackMediaUrl` URL validation, `PlaybackSubtitleResolver.Resolve`/`ResolveEmbeddedPgs`, `GetSubtitleAsync`/`GetSubtitleFontsAsync` compatibility APIs, `PlayerPage.Subtitles` lifecycle/semaphore/appearance/logging, and `native/bale-gpu`. Opt-in 42.67 MiB font-bundle + 2 MiB ASS loopback benchmark (`BALE_SUBTITLE_BENCH=1`): managed allocations dropped from 241.76 MiB (156.77 MiB retained) to 0.048 MiB (0.000 MiB retained), with 34.00 MiB native live / 34.32 MiB peak and 0.000 MiB after dispose. `PlaybackSubtitlesTests` and `SubtitleTextStyleWiringTests` pass unchanged, plus `RustPortSubtitleStagingDifferentialTests`. Since 2026-12-27 all of it is Rust ("The player's subtitles" below), and the benchmark, which measured the C# side, is gone |
| 11 | PGS `.sup` window staging (done) | ~60 | Playback/PlaybackMedia.cs (`StagePgsSubtitlesAsync`), Playback/PlaybackSubtitles.cs (`StagedPgsWindow`), Xbox `PlayerPage.PgsSubtitles.cs` & `PgsSubtitleWindow.cs` | Extended `subtitle_stage.rs` / `abi_subtitle_stage.rs` (`bale_core_subtitle_stage_fetch_binary`) to fetch raw binary PGS `.sup` windows (up to 16 MiB, no BOM/UTF-16 conversion, reusing slice 10's `ureq` client, 401 refresh-once, cooperative cancel/timeout and streaming size cap) behind `StagedPgsWindow` (`SafeHandle`); `PlayerPage.PgsSubtitles` disposes the native staging buffer immediately after `PgsSubtitleWindow.Decode` borrows its pointer directly into `bale_gpu`'s `bale_sub_pgs_decode` with zero managed copies. Stays in C#: `PgsSubtitleRange.RequestUri` URL building, `GetPgsSubtitlesAsync` compatibility API (and custom `HttpMessageHandler` test-mock fallback), `PlayerPage.PgsSubtitles` lifecycle/semaphore/generation checks/overlay binding/logging, and `native/bale-gpu`. Opt-in 16.00 MiB `.sup` loopback benchmark (`BALE_SUBTITLE_BENCH=1`): managed allocations dropped from 58.00 MiB (37.07 MiB retained) to 0.034 MiB (0.000 MiB retained), with 16.00 MiB native live / 16.32 MiB peak and 0.000 MiB after dispose. `PgsSubtitleRangeTests`, `PlaybackPgsLifecycleTests` and `PlaybackSubtitlesTests` pass unchanged, plus `RustPortPgsStagingDifferentialTests`. Since 2026-12-27 all of it is Rust ("The player's subtitles" below), and the benchmark is gone |
| 12 | Layout formulas (done) | ~490 | Layout/LayoutTokens.cs, AccentMark.cs, EdgeFadeMask.cs, OverlayMenuLayout.cs, AzColumnLayout.cs, TopBarTab.cs | Ported `LayoutTokens` to `layout_tokens.rs` / `abi_layout.rs` (computed once per platform into a fixed-layout `#[repr(C)]` `LayoutTokensTable` struct cached on the C# `LayoutTokens` instance, zero per-read FFI calls or allocations; `Snap` and `DialogButtonWidth` also call Rust) and pure layout helpers (accent colour parsing and contrast derivation, `EdgeFadeMask` / `EdgeRamp`, `OverlayMenuLayout` / `OverlayMenuViewport`, `AzColumnLayout`, `TopBarTabState` / `TopBarLayout`) to `layout_helpers.rs` / `abi_layout.rs` (allocation-free `#[repr(C)]` FFI). Stays in C#: `LayoutCheck.cs`, `LayoutCheckRailSlots.cs`, `ScrollRowProbe.cs` (debug layout-check / scroll-row probe tooling), `LayoutColors.cs` (compile-time ARGB/opacity constants) and `CaptionScroll.cs` (small `TimeSpan` helper). `UiTokensSpecTests`, `LayoutTokensTests`, `EdgeFadeMaskTests`, `OverlayLayoutTests`, `AzColumnLayoutTests`, `TopBarLayoutTests` and `BaleGpuDebugExportTests` pass unchanged, plus `RustPortLayoutTokensDifferentialTests`. The accent has been Rust's alone since part 9b (`viewer_accent.rs`), with its cases |
| later | Gradient staging | | | Only if profiling says so |

What slice 5 left in `PlayerPage.Seek.cs` (which way a seek takes, the seeks that wait, the remount, the watchdog, the report) is
`native/bale-app/src/player_flow/` since 2026-12-28 ("The player's flows" below).

1 and 6 touch different files and can run in parallel. Rejected: DebugServer and debug probes, Kiota feeds/auth,
artwork cache (values are XAML objects), LAN discovery, wholesale XAML view ports. Existing Rust: nothing should move
back; when those files next change, share the counting allocator between the two crates and add layout checks to
the debug frame record (defined in bale-gpu frames.rs, bale-core frames.rs and C# NativeFrameDelivery).

### Next candidates (review 2026-12-07, Gemini 4 Neon, read-only)

**Paused after slice 17 (owner 2026-12-08), restarted 2026-12-18.** Slices 18, 19 and 21 to 27 are done; slice 20 dropped (see its row). The tidy-ups are still open.

All twelve 12-05 slices are done. Next wave, ordered by C# logic removed per unit of risk; all touch different
files and can run in parallel. Parity tests listed exist today.

| Order | Slice | C# moved | Main files | Parity tests | FFI shape |
|---|---|---|---|---|---|
| 13 | Saved server and account registry (done) | ~690 | Connection/SavedServerRegistry.cs, ServerAddress.cs, Settings/ConnectionSettings.cs | Ported URL/host normalization (`TryParse`, `ToBaseUrl`, `IdFor`, `DisplayName`, `HostLabel`), registry validation, V1/legacy migration, sorting/grouping, server/account mutations, sign-in adoption, launch routing, HTTP approval checks, and `ConnectionSettings` / `ConnectionSpeedNotice` formatting to `saved_servers.rs` and `connection_settings.rs` over `bale_core_call` (JSON). Since 2026-12-27 the list itself is Rust too (`app_session/saved_list.rs`: file, first read, every change), with whoever is signed in, what ends when somebody leaves, the server's reachability and the counts of profiles (`app_session.rs`); what the C# list did on 220 recorded changes is `tests/fixtures/saved-server-changes.json` of bale-core. In C# `SavedServerRegistry` only shows the list and passes changes on, `AppSession` asks for the rest, and `TimeZoneInfo.ConvertTime` makes the local day. Settings and secrets of this device, with their names in one table, are `app_storage.rs`. Since 2026-12-27 Settings is Rust (`settings_page.rs` in `native/bale-app`): the lines that `ConnectionSettings` showed are a fixture of the Rust tests. When the connection is read and tested is `connection_speed.rs`; C# only says what Windows knows of the network. The rules for an address that somebody types (what is tried, in which order, and what consent to plain HTTP covers) are `server_address.rs`, for the sign-in page of `native/bale-app` | JSON over `bale_core_call` |
| 14 | Card overlay preferences and metrics (done) | ~385 | Browse/CardOverlayPreferences.cs, CardOverlayMetrics.cs, CardOverlayValues.cs | Ported preference parsing (`FromResponses`), badge resolution (`Resolve`), and catalog overlay value extraction (`ValuesFromCatalog`) to `card_overlay.rs` over `bale_core_call` (JSON), and `CardOverlayMetrics.Measure` plus `CardOverlayColor` (`Parse`, `Tint`, `Contrast`, `ReadableText`) to `card_overlay.rs` / `abi_card_overlay.rs` (allocation-free `#[repr(C)]` FFI). Stays in C#: public records/enums, `CardOverlayMetrics` derived properties/font constants, `CardOverlayValues` Kiota model extraction + `BrowseFeed.PrettyResolution`/`Runtime` + `CultureInfo.GetCultureInfo().DisplayName`. `CardOverlayTests` passes unchanged, plus `RustPortCardOverlayDifferentialTests`. Left C# on 2026-12-24 with the last C# cards: `Resolve`, `ValuesFromCatalog` and the three colour functions, which only the tests still call from outside (`CardOverlayCalls`) | JSON; `#[repr(C)]` metrics |
| 15 | Playback smoothness meter (done) | ~205 | Playback/PlaybackSmoothnessMeter.cs | Ported state machine, stall accounting, rolling 10 s window, dropped-frame delta tracking, media-time accumulation, and snapshot computation to `smoothness.rs` behind the handle ABI in `abi_meters.rs` (`SafeHandle` + `#[repr(C)]` `NativeSmoothnessSnapshot`, zero per-tick allocations). Stays in C#: `PlaybackSmoothnessSnapshot` with its `MissedText`/`StallsText`/`PlaybackTimeText` invariant formatting. Since 2026-12-27 the film feeds it (`film_order/watch.rs`): C# only makes one and reads it, and its cases are replayed in `recorded_scripts.rs` | `SafeHandle` + `#[repr(C)]` structs, no per-tick allocations |
| 16 | Up Next state and successor (done) | ~240 | Playback/PlaybackUpNext.cs | Ported `NextInSeason`, `First`, `NextSeason`, `NextUpPrompt` (`Clamp`, `CrossesPromptPoint`), and `PlaybackUpNextState` to `playback_up_next.rs` / `abi_playback_up_next.rs` (`#[repr(C)]` `UpNextState` owned by C#, allocation-free `stackalloc` for <=256 episodes/seasons). Stays in C#: `SeriesPlaybackReturn`. A series page's look-up of what follows a finished episode (`NextForReturnAsync`) was C# until step 4 of "Page data" (`title_page/returns.rs`). `PlaybackUpNextTests` passes unchanged, plus `RustPortUpNextDifferentialTests`. Since 2026-12-27 only the player's controls in Rust use it ("The player's controls" below): no C# access any more | `#[repr(C)]` state owned by C# |
| 17 | Closed caption channel state (done) | ~190 | Playback/PlaybackClosedCaptions.cs | Ported `ClosedCaptionsState` (`Observe`, `Pick`, `PickTrack`, `PlanPlays`, `Listed`, `Offers`, `UsesShortTitle`) and static helpers (`IsChannel`, `TrackIndexOf`, `ChannelOf`, `Taps`) to `playback_closed_captions.rs` / `abi_playback_closed_captions.rs` (`#[repr(C)]` state owned by C#, allocation-free). Stays in C#: `ServerSubtitleShows` (Kiota `PlaybackPlan`), `Names` (log formatting), `TitleOf` string construction, and `WithEntries` (`PlaybackSelectorOption` list projection). `ClosedCaptionsTests`, `PlaybackClosedCaptionsTests` and `PlayerClosedCaptionsWiringTests` pass unchanged, plus `RustPortClosedCaptionsDifferentialTests`. Since 2026-12-27 the state is Rust's, and C# has a copy for the menus' rows ("The player's subtitles" below); that copy went the same day, and the rows are the player face's ("The player's controls" below) | `#[repr(C)]` state owned by C# |
| 18 | Subtitle appearance schema (done) | ~185 | Settings/SubtitleAppearance.cs | Ported sparse decoding (`FromWire`, incl. .NET `bool.TryParse`/`long.TryParse` rules for string values), `Sanitized`, `Hex`, `ValidFamily` (UTF-16 length, .NET `$` before a final newline), `Rgb` and `SupportsTextOpacity` to `subtitle_appearance.rs` over `bale_core_call` (JSON; C# sends each property as a tagged node). Stays in C#: the record, its enums and wire-name maps, Kiota node typing (a decimal is reduced to its whole value in C#), and building the `ToWire` object. `SubtitleAppearanceTests`, `SubtitleSettingsFeedTests` and `SubtitleSettingsWiringTests` pass unchanged, plus `RustPortSubtitleAppearanceDifferentialTests`. Since 2026-12-27 the wire object and the Appearance rows are Rust altogether; C# keeps what the player draws with | JSON over `bale_core_call` |
| 19 | Catalog sort and grid paging state (done) | ~450 | Browse/CatalogSort.cs, CatalogGrid.cs, LibraryBrowseState.cs | Ported the sort field table, `CatalogSortRelevance.ForLibrary`, `CatalogSortField` (`FromWire`, `Options`, `AppliesTo`, `LabelFor`, `DirectionLabel`) to `catalog_browse.rs` over `bale_core_call` (JSON; C# builds its field objects from Rust's table), and `CatalogGridResults` / `LibraryBrowseState` paging (generations, fencing, ordinal id de-duplication, retry/paused-paging and error flags), `CatalogGridLayout` (`RestingOffset`, `Measure`), `CatalogGridNavigation.Move` and `SectionBrowseSource.MatchesMediaScope` to `catalog_browse.rs` / `abi_catalog_browse.rs` (`SafeHandle` + `#[repr(C)]` snapshots; ids cross as UTF-16, never `MediaCard`s). Stays in C#: public records/enums/`ICatalogGridSource`, `CatalogSortRelevance.IsReading`, the card lists, continuations, Collections shelves and error text (shown while Rust's flags say so), the rating-source set lookup (the caller's comparer decides), exception construction, and `LibraryBrowsePreferences` (depends on `LibrarySortOption`/`LibraryFacets`). `CatalogSortTests`, `CatalogGridTests`, `LibraryBrowseTests`, `LibraryBrowseErrorTests` and `SectionBrowseTests` pass unchanged, plus `RustPortCatalogBrowseDifferentialTests` Removed afterwards (2026-12-19) as unused by app code: `LibraryBrowseState` (`bale_core_library_browse_*`), `CatalogGridLayout` and `CatalogGridNavigation` (`bale_core_catalog_grid_resting_offset`/`measure`/`move`) with their tests; `LibraryBrowsePreferences` now has its own file. Removed 2026-12-23 with the C# grid lists ("Page data", step 3): the paging state (`abi_catalog_browse.rs`, `bale_core_catalog_grid_*`), now `catalog/grid_list.rs`, and the export of `MatchesMediaScope` | JSON |
| 20 | Rail realization (dropped 12-18: Browse/RailRealization.cs left with the XAML rail; the Rust UI's rail model already lives in bale-core) | — | (removed) | — | — |
| 21 | Home sections editor rules (done) | ~395 | Settings/HomeSections/ProfileHomeLayout.cs, HomeSectionsEditor.cs, SectionConfig.cs (removed) | Ported the override rule, the editor's list edits and hidden-row reuse, `NextAppendPosition`, `DisplayTitle` and the configs' canonical JSON (byte-identical to `Utf8JsonWriter`) to `home_sections.rs` and `home_sections/`. Rust answers with row indexes; row facts are computed per list and cached on the record outside its equality. Stays in C#: records, editor state, new ids, Kiota conversion, `CanMove`, `ReorderVisibleSlots`, the presence comparison over cached facts. `ProfileHomeLayoutTests` pass unchanged, plus `RustPortHomeSectionsDifferentialTests`. Since 2026-12-27 Customize Home is Rust (`home_sections_page.rs` in `native/bale-app`, `home_layout.rs` in bale-core): no C# access any more, and the original's answers are fixtures of the Rust tests | — |
| 22 | Request presentation and Request Detail state (done) | ~400 | Requests/RequestPresentation.cs, RequestDetailState.cs | Ported `Progress` (all overloads), `ReasonCopy`, `QualitySummary`, `IsRemovableFailure`, `Supports`/`CanRequest`, `MediaTypeLabel` and `DetailTitle` to `request_presentation.rs`; `Rows` (buckets, newest first, admin order or interleaved shelves) and `Recommendations` to `request_rows.rs` (one call, answered with indexes); and every `RequestDetailState` decision to `request_detail.rs` (one snapshot per instance in a `ConditionalWeakTable`, reused while the mutable server models it read are unchanged). Stays in C#: public records/enums/constants, `Image` (`Uri`), `Day`, culture-dependent upper case (Rust returns the positions), `IsEnabled`. `RequestPresentationTests`, `RequestsFeedTests` and `SkylineRequestsTests` pass unchanged, plus `RustPortRequestsDifferentialTests`. Removed as unused: `Caption`, `StatusText`, both `Facts`, `RowStatus`, `Tint`, `Steps`, `ShowsStatus`, `FollowTitle` | JSON over `bale_core_call` |
| 23 | Calendar day view and locale (done) | ~270 | Browse/CalendarDayViewState.cs, CalendarLocale.cs, CalendarLocale.g.cs (removed) | Ported selection, strip, month windows and picker cells to `calendar_view.rs` over a day-number ABI (`abi_calendar_view.rs`, one call per list), and the labels, date patterns and clocks to `calendar_locale.rs` with the generated `calendar_locale_table.rs` (`abi_calendar_locale.rs`, one UTF-16 call per text, no JSON). Stays in C#: `CultureInfo` and its parent chain, the region's own clock format, the release callback, `CalendarModels.cs`. `CalendarDayViewStateTests` and `CalendarFeedTests` pass unchanged, plus `RustPortCalendarViewDifferentialTests` and `RustPortCalendarLocaleDifferentialTests`. Since 2026-12-26 the page is Rust (`calendar_page.rs` in `native/bale-app`): the day view and the texts have no C# access any more, and the original's answers are fixtures of the Rust tests | `#[repr(C)]` and UTF-16 buffers |
| 24 | Profile form, access limits, avatar presets and device codes (done) | ~300 | Profiles/ProfileForm.cs, ProfileAccessLimits.cs, ProfileAvatarPresets.cs, Auth/DeviceCodeFormat.cs | Ported `Validate`, the PIN keep/set/clear rule, `BuildUpdate`'s limit decisions (ordinal id sort), `WithChild`, `AllowlistChangedFrom`, `NeedsLibrary`, `Ratings`/`RatingOptions`/`RatingCaption` to `profile_form.rs`; styles, word tables, `Batch`, `Parse`, `EffectiveReference`, `PreviewTint` to `avatar_presets.rs`; `Normalize`, `Display`, `ActivateText` to `device_code.rs`. `dotnet.rs` now matches .NET's simple uppercase mapping. Stays in C#: form state, records, Kiota requests and `ProfilePatch`, the PIN (only its length crosses), picture URLs, `ProfilePin`, `ProfileManagementGate`, and members without an app caller (`UnderCeiling`, `SelectQuality`, `SelectSubtitleMode`, `ActivePresetSeed`, `Shuffle`). Existing tests pass unchanged, plus `RustPortProfilesDifferentialTests`. Since 2026-12-27 the three profile pages are pages of `native/bale-app`: the form, the pictures and who may manage the household are Rust (`household.rs`), their C# classes are gone, and the answers they gave are kept as recorded cases for the Rust tests; only the device codes still go over the call, for bale-cli: the app's sign-in is a page of `native/bale-app` too | JSON over `bale_core_call` |
| 25 | Playback stats and Options Info text (done) | ~625 | Playback/PlaybackStats.cs, PlaybackOptionsInfo.cs | Ported `FromPlan`'s decisions, the rows of `OfficialSections`, `ShelfPages` and `HudRows` with their labels and number formats, the plan id check and `PlaybackOptionsInfo.Facts` to `playback_stats.rs` and `playback_stats/` (`labels.rs`, `plan_facts.rs`, `rows.rs`, `options_facts.rs`). One call per view, plan, facts line and plan log line; only the plan fields the rules read cross. `dotnet.rs` gained `round_half_away` (.NET 11 rounds the exact value). Stays in C#: records and enums, `Dimensions`, `CompactValue`, `ResolveFrameRate`, the clock and smoothness texts, `PlaybackOptionsTabs`, `PlaybackOptionsShelf`. Removed as unused: `Badges`, `StreamRows`, `CurrentChapter`, `MoveFromRow`. Existing stats tests pass unchanged; the Options Info tests that used `StreamRows` now check `Facts`. Plus `RustPortPlaybackStatsDifferentialTests`. Since 2026-12-27 the shelf is Rust ("The player's controls" below): the sections, pages and Options facts have no C# access any more, and `PlaybackOptionsInfo`, `PlaybackOptionsTabs` and `PlaybackOptionsShelf` are gone | JSON over `bale_core_call` |
| 26 | Detail page playback labels (done) | ~690 | Detail/PlaybackFormatting.cs, .Options.cs, .Subtitles.cs, .Tracks.cs, PlaybackSummary.cs, DetailsLine.cs, LayoutV2Editorial.cs | Ported the version, audio and subtitle labels, the Auto subtitle preview and launch index, `SubtitleIndexAfterVersionPick`, the selector menus and `PlaybackSummary` to `formatting/` (`version_labels.rs`, `track_labels.rs`, `auto_subtitle.rs`, `options.rs`, `summary.rs`). One call per summary, menu, "…" menu (new `SelectorStates`) and launch index. Rust names the cultures it needs (`language.culture_codes`) and C# answers with `CultureInfo` names, cached per language tag. `dotnet.rs` gained whole-string upper case and `OrdinalIgnoreCase` order (by code point, not UTF-16 unit). Stays in C#: public signatures and records, `CultureInfo`, `DetailsLine.Format` and `LayoutV2Editorial.Join` (shared with the hero metadata), `PlaybackSelection.cs`, `PlaybackAudioSelection.cs`, and members without an app caller (`DetailsLine.Audio`, `IsUnplayableSubtitle`). Existing tests pass unchanged, plus `RustPortDetailLabelsDifferentialTests` | JSON over `bale_core_call` |
| 27 | Log masking, playback problem log and device name (done) | ~220 | Text/LogRedaction.cs, Playback/PlaybackProblemLog.cs, Connection/DeviceNaming.cs | Ported `MaskCredentials` and `ForProduction` to `log_redaction.rs` (one linear scanner per former regex, exact .NET semantics) over a UTF-16 ABI (`abi_log_redaction.rs`); a line that can't be masked is withheld with the failure's type and HRESULT. Ported the problem tables and `Describe` to `problem_log.rs`, and `Choose`/`Fitted` to `device_naming.rs` (since 2026-12-28 asked by `client_identity.rs` alone). Since 2026-12-28 Rust writes the log itself ("The app's log"), so the UTF-16 calls, the "contains" checks before them and `RustPortLogRedactionDifferentialTests` are gone: what .NET made of 1,096 lines and of every UTF-16 unit is recorded for the tests of `log_redaction.rs`. Stays in C#: `LogRedaction.Describe` and `PlaybackSessionLoss` (exception types). The search for servers on the network came later, on 2026-12-27 (`lan_search.rs`, with Windows' watcher). Removed as unused: `PlaybackSessionLoss.DecideMedia`. Existing tests pass unchanged except the asserts for `DecideMedia`, plus `RustPortLogRedactionDifferentialTests`, `RustPortProblemLogDifferentialTests` and `RustPortDeviceNamingDifferentialTests` | UTF-16 buffers; JSON over `bale_core_call` |

Tidy-ups while nearby: share `counting_allocator.rs` between the two crates; add `FrameRecord` layout assertions on the
bale-core side and in C#; prune matured `tests/Bale.Core.Tests/Reference/` originals.

### API calls, sign-in and pictures (2026-12-22)

.NET's own network code is no longer used for requests. The API's calls (`api.rs`, "Page data" below), the questions a
server answers everyone (`server_probe.rs`) and the speed test send theirs through `http_request.rs`: the same agent as
the video, so the same address race, certificate check and connections. Until 2026-12-24 C# classes sat in between, one
to hand each request over and others for the login, its renewal and redirects. The tests keep the latter in
`tests/Bale.Core.Tests/Reference`, on .NET's network code (`DotNetTransport`), as the old side of their comparisons.

- One thread per call. An answer is complete when it arrives, at most 64 MiB decoded, and is read in Rust: large managed
  arrays make the menus stutter.
- A cancelled call ends at once for its caller. The native request notices at its next bytes and stops.
- Only these requests ask for compressed answers (gzip, br). A GET, HEAD, PUT or DELETE whose connection closed before
  the answer is sent once more; a POST never is, nor what its caller sends once (`Rules::ONCE`).
- The speed test (`speed_test.rs`) counts its bytes natively and answers with the reading.
- Host names with letters outside ASCII go to native code in their punycode form (`NativeAddress`).
- Pictures (`pictures.rs`): one download per picture however many cards ask for it, at most 16 per
  host including redirects. The store retries dropped connections, HTTP 429 and 5xx, and reports a failure's status to
  the app log. It remembers a 404 or 410 for one minute, and for that address only: Silo also answers 404 for an
  expired address, and it fetches a missing picture again once a client has asked for it. The app's `art` cache trims
  from 512 MiB to 400 MiB, oldest use first.
- Home's live events socket (`events_socket.rs`, `RustHomeEventsConnection`) uses tungstenite with the shared Rust
  address race and TLS certificate checks. Each socket dials directly through the connector, keeps the ticket in the
  offered subprotocols, and delivers events through the existing Home subscription interface.

Measured against .NET 11 on a simulated 130 ms line (medians): the first call 458 and 463 ms, twelve at once 404 and
786 ms, twelve more 146 and 328 ms; the same order with 1 % of the packets lost.

### Page data (owner 2026-12-22: "move the page data to Rust next, starting with Home")

Before the move a page's answer arrived in Rust (`http_request.rs`), was read by an API client generated in C# (Kiota)
into C# objects, turned into `MediaCard`s (each called Rust again for its badge values) and written as JSON, which
`bale-ui` read. Now it stays in Rust: the feed sends its requests, reads the answers, builds the rows and hands the
page over. C# keeps the page frame, navigation and playback, and asks for one card's facts when a press needs them.

**Shape.**

- `native/bale-core/src/catalog/`: what Bale reads of the server's answers (serde structs with only the fields in use),
  the card, the rows, the badges and the JSON `bale-ui` takes. Every page of cards uses it, so it comes first.
- A page's data is a native object behind a handle (`abi_page.rs`). One export opens it, one answers named questions
  about it (`rows`, `card`, `landing`), one frees it. Later pages add names, not exports. An object never changes: an
  edit (watched, favorite, removed from Home) answers with a new one that shares the untouched cards, so C#'s
  before/after logic keeps working.
- API calls that run in Rust (`api.rs`, started through `abi_api.rs` and `BaleCoreApi`) carry the session's login. Rust has it
  (`sign_in.rs`) and renews it: ahead of its end, and once after a 401, before the call is sent again. C# (`SiloClient`)
  says who signs in and which profile acts, and hears of a renewal and of the end of the session. Failures reach the pages as the exceptions they handled before, with one difference: when a
  busy server (429, 503, 504) stays busy through every retry, its own words arrive instead of Kiota's "too many
  retries".

**Reading the server's JSON.** As the generated client does: an unknown field is ignored; a field that is missing, null
or of another type counts as absent. One odd field must never cost the whole page.

**Not ported, because nothing reads it any more** (it fed the XAML cards): a card's `Subtitle`, `Meta`, `MarqueeMeta`,
`MarqueeFacts`, `RemainingMinutes`, `Badges`, `SpecBadges`, `Rating`, `Genre`, `RuntimeText`, `EpisodeCode`,
`ContentRating`, `PosterAspectRatio`, and a row's `CountText` and `OffersSeeAll`.

| Step | What | State |
|---|---|---|
| 1 | Cards, rows, badges and the landing page's JSON in `catalog/`, behind `abi_page.rs`; compared with C# on random and hand-written answers. The app doesn't use it yet | done: `wire.rs` reads the answers, `card.rs` and `rows.rs` build the rows, `landing_json.rs` writes them with badges and heroes, `edits.rs` has the card menu's edits; C# reaches them through `BaleCorePage` |
| 2 | API calls in Rust; Home, For You and a library's Recommended load through them; `RustLandingPage` shows a native page; the C# landing feed is deleted | done: the request layer (`api.rs`) and the three reads (`landing_calls.rs`, reached through `LandingFeed`) give the page its `LandingRows`, whose questions and edits also serve the card menu, the rav1g prewarm and the CLI; see below. Since 2026-12-26 the three are a page of `native/bale-app` (`landing_page.rs`), which reads, edits and follows Home's events by itself (`home_follow.rs`); `LandingFeed` only serves the CLI, and `landing_json.rs` is gone |
| 3 | Grids (Explore all, Browse, History, Watchlist, Favorites, Collections), Search and Person | done: the reads (`grid_calls.rs`, reached through `GridFeed`) give the grid pages, Search and Person their `GridCards`, a list keeps its cards, pages and card-menu edits in `catalog/grid_list.rs`, and the C# loaders are deleted; see below |
| 4 | Detail | done: a title and what its answer means, its seasons and episodes, the viewer's flags and track choices, and the rows of similar titles and of collections, go through Rust (`title_calls.rs`, reached through `DetailFeed`), and the page itself is one object (`title_page.rs`), which takes what happens and answers with what to read, write and draw; since 2026-12-26 a page of `native/bale-app` carries that out (`title_page.rs` there: its reads and writes, its menus, what the cards and buttons open and what the player leaves). Which file, audio and subtitles Play starts, and what the page says of them, is that object's too (`title_choice.rs`, `title_page/picks.rs`), and a title's files stay in Rust altogether: whoever needs something of them asks the title (`TitleFiles`, `catalog/title/questions.rs`). `RustAppPage` keeps only what is the Xbox's (the view, keys, pictures, panels, starting the player). `DetailFeed` stays for the player, Play on a card and bale-cli, and what they read of a title is still compared with the C# of before (`TitleLoaderReference`, `TitleFilesReference`, `TitleChoiceReference`); the page's own cases are Rust tests |
| 5 | Calendar, Requests, Settings, profiles and sign-in; then the generated client goes | done: the playback and subtitle settings, the profile's Home rows and what Add row offers are read and changed through Rust (`settings_calls.rs`, `viewer_settings.rs`, `home_layout.rs`); since 2026-12-27 Settings and Customize Home are pages of `native/bale-app` (`settings_page.rs`, `home_sections_page.rs`), which change them there; the two settings feeds show the player and Auto what Rust knows, and store the player's Next episode choice; the household's profiles belong to the pages of `native/bale-app` (`household.rs`); so are the login's renewal, the account, its profiles and signing in (`account_calls.rs`), and what a server tells everyone (`server_probe.rs`), and since 2026-12-27 who is signed in and when a login is over (`sign_in.rs`, `app_session.rs`); the Calendar's months with the art of their cards (`calendar_calls.rs`, reached through `CalendarFeed`), the rating sources and the ticket of Home's events come from Rust too; so do the player's calls and the types of their answers (`playback_calls.rs`, reached through `PlaybackClient`, which still decides what a start or a replan asks for), the badges on cards (`settings_calls/card_overlays.rs`), the library tabs and a dismissal from Home (`landing_calls.rs`); both pages of Requests are read, sent and worded by Rust (`request_calls.rs`), which sends each press once: both are pages of `native/bale-app` since 2026-12-26 (`requests_page.rs`, `request_title_page.rs`), and C# only asks whether the server has requests (`RequestsFeed`); the generated client left the app, see below |

**Step 2, what stayed and what changed.** Since 2026-12-26 Home, a library's Recommended and For You are Rust altogether:
`native/bale-app` (`landing_page.rs`) has their states, card menu, quiet reads and the hero's details, `home_follow.rs` in
bale-core holds the events socket, and `PagesWindow` in C# passes keys and answers on (docs/rust-app-plan.md). `LandingFeed`
remains for the .NET tests. The C# loaders, cards, rows and wide-card art live on in
`tests/Bale.Core.Tests/Reference` (`LandingLoaderReference`, `BrowseFeedReference`, `LandingRowsReference`), where the
differential tests read them. What was compared through questions only the C# page asked (the drawn rows, badges, focus,
edits and a library's refills) is kept as samples that Rust's tests read (`native/bale-core/tests/fixtures/landing-questions.json`
and `library-landings.json`, `native/bale-app/tests/data/landing-*.json`): C# and Rust agreed on every one when they were written. Two
differences: a progress card no longer borrows a logo Calendar had loaded, and a rollback gives every card of the title its
own row's art back.

**Step 3, what stayed and what changed.** Since 2026-12-26 the grid pages, a person's page, Search and the Calendar are Rust altogether:
`native/bale-app` (`grid_page.rs`, `person_page.rs`, `search_page.rs`, `calendar_page.rs`, `title_page.rs`) has their queries, states, menus and texts, and
`PagesWindow` in C# only passes keys and answers on (docs/rust-app-plan.md). `GridFeed`
remains for the .NET tests. The C# loaders and the grid's JSON live on in the tests (`GridLoaderReference`,
`RustGridItemsReference`), like that of a library's collections (`LibraryLoaderReference`). Two differences: coming back to History, Watchlist or Favorites reads the list again behind the cards on screen and redraws it
only if something changed, and a person's later pages are asked for with the audiobook setting of the first.

**Step 5, how it ended (2026-12-24).** The generated client, its package (`Microsoft.Kiota.Bundle`) and the C# classes
that sent its requests are the tests' now: `tests/Bale.Core.Tests/Reference/Api` with `SiloConnection` around it, on
.NET's own network code, is the old side of the comparisons. `scripts/generate-api.sh` writes it from the server's
contract at a pinned commit. C# keeps the errors the pages handle under their old names (`ServerErrors.cs`:
`ApiException`, `Problem`) and the headers that name the app and the device (`SiloRequestHeaders`). A new endpoint is written in
Rust against silo-server's `contracts/api/v2/openapi.json`: a function beside its likes (`settings_calls.rs`,
`account_calls.rs`, ...), its name in `abi_api.rs`, and the feed that starts it through `BaleCoreApi`.

Each step ends with the app working, measured on the console against the step before (time from the answer to the drawn
rows, UI-thread time, managed bytes allocated).

### The player's subtitles (docs/rust-app-plan.md, part 7b)

`native/bale-core/src/player_subtitles/` has them since 2026-12-27: what a plan has the player draw (`drawn.rs`) and where its
files may come from (`address.rs`), the text with its fonts (`text.rs`), the windows of picture subtitles (`windows.rs`), the
pictures in the film itself (`in_file.rs`), the closed captions (`captions.rs`), the clock and the layout. Fetching, reading a text and
decoding pictures are workers' jobs; everything else happens on the UI thread. The layer that draws is bale_gpu.dll, whose functions
`native/bale-native/src/gpu_layer.rs` finds when the first film opens: without the library a film plays without subtitles.
The player's owner (`native/bale-native/src/player/subtitles.rs`) says when a film opens, plays and closes and makes the text's style;
the flows ask the server for another track. What C# made of a set of files and places before it went is kept as
samples (`native/bale-core/tests/fixtures/subtitle-files.json`, `picture-windows.json`): C# and Rust agreed on every one when they
were written.

### The player's controls (docs/rust-app-plan.md, part 7c)

`native/bale-app/src/player_face/` has what the viewer sees over the film and presses since 2026-12-27: the controls with the
scrubber (`controls.rs`), the Options shelf (`shelf.rs`), the skip pill (`skip_pill.rs`), Up Next (`up_next.rs`), the notices, the
buffering pill and the start screen. There is one object per visit to the player. It has no clock of its own: the page's tick, a key and
an answer of the server each go in with the facts of that moment (`facts.rs`), and what the face wants done to the film comes back as
requests (`request.rs`) that the player's flows carry out. The whole face is drawn once at the end of each call.

`native/bale-native/src/player/` (`controls.rs`, `layer.rs`) holds the object and its layer; the page in C# passes on its keys, its size
and the text size. A key needs its answer at once, so it is a direct call and not a message. A panic in the face puts it to sleep without a picture until the next key, and the film goes on.

The tracks picked in the player belong to the play (`native/bale-core/src/player_session/track_picks.rs`).

### The film itself (docs/rust-app-plan.md, part 7d)

Since 2026-12-27 a film is opened, played and closed by Rust. The player asks two things of it: with what it opens, and to open it.

- `native/bale-core/src/film_opening/` answers with what a film opens: the route, the engine's output, FFmpegInteropX's settings and
  options, the guard on the decoded frames, the start, the refusals and the lines for the log. It is one function without side effects,
  recorded against the C# it replaces for every kind of film (`tests/fixtures/film-openings.json`, `film-settings.json`).
- `film_media/` has the film's bytes: the address, the login that is renewed while the film runs, and the reader.
- `film_order/` has the order in which the parts open and close, what ends an opening (`cancel.rs`), and what the page hears of an
  open film (`watch.rs`). Films close one after another (`turns.rs`), because a new film may only take memory once the last one's is
  free. All three are tested on Linux with pretended parts.
- `film_streams.rs` holds the decoders, the Dolby Vision base layer and the audio track against the plan.
- `native/bale-native/src/film/` has the real parts: FFmpegInteropX's source, the device, the engine in bale_gpu.dll, the picture and
  the system's media controls. Each film has a worker thread that does everything that takes time and looks at the engine ten times a
  second, and a helper thread for calls that take FFmpegInteropX's source lock.

The picture is a composition surface made from the engine's swap chain, in a visual under the subtitles and the controls. There is no
`SwapChainPanel` any more.

The player makes every call on the UI thread and never waits; what becomes of the film comes back as news on that thread, in order. Who
may open, replace or stop a film, and when, is "The player's flows" below. HDMI's HDR switch is still C#'s.

The debug server's probes that build a player of their own (`playtest*`, the subtitle, DTS and audio-tap probes) still use the C#
projection of FFmpegInteropX, and `NativeFrameDelivery` to count their pictures. Both go with them.

### What the console can do (docs/rust-app-plan.md, part 9a)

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

The rules are bale-core's: the claims are one function (`evidence/console.rs`), tested against what the C# code answered
(`evidence/console/tests.rs`), and the headers a server gets are `client_identity.rs`. What touches Windows is `console/system/`; the
rest runs in the Linux tests against a made-up console. Pages, the start and the player ask the `Console` itself. The debug server
still asks from C#: `ConsoleFacts` and the thin classes over it, held to the same JSON samples
(`native/bale-native/tests/data/console.json`). Switching the HDMI mode stays C# (`DisplayHdrOutput`).

### What the pages need of Windows (docs/rust-app-plan.md, part 9b)

The same `Console` answers it, and `native/bale-native/src/app_abi/window/` uses the answers. The rules are bale-core's and
bale-app's, which know nothing of Windows.

| Subject | Asked of Windows | Rules |
| --- | --- | --- |
| numbers, times, days, the time zone | `console/region.rs` | `region_formats/`, `time_zone/` |
| settings kept on this Xbox, the accent | (the settings store) | bale-app's `in_session/kept*.rs`, `viewer_accent.rs` |
| high contrast | `console/look.rs` | `app_abi/window/colours.rs` |
| the network | `console/network.rs` | `connection_speed.rs` |
| the console's captions | `console/captions.rs` | `system_captions.rs` |
| the pictures' folder | `console/pictures.rs` | `pictures.rs` |
| links, "Leave Bale?", "Sign out?" | `app_abi/window/questions.rs` | bale-app's `overlays/`, `navigation/` |
| QR codes | | bale-app's `qr_code.rs`, drawn by bale-ui's `qr.rs` |

Texts are what .NET wrote: `tests/fixtures/region-formats.json` and `time-zones.json` in bale-core come from .NET's own answers for
every culture and every Windows time zone. The one known difference is the Hebrew calendar chosen by hand: Bale then uses the
language's usual calendar.

What the player goes by too, the audio language, the buffering quality and whether subtitles look as the console's captions, is in
`in_session/player_settings.rs`. A film never waits for the server's settings: until they are read, the buffering quality of the last time
counts. The .NET tests keep C#'s `PlaybackSettingsFeed` and `SubtitleSettingsFeed`, which remember nothing on the device.

### The player's flows (docs/rust-app-plan.md, part 7e)

Who may do what when in the player is Rust since 2026-12-28: starting, mounting, recovering, seeking, changing tracks and quality, the
watchdogs, reconnecting, renewing a lost session, the end of a film, leaving, suspending. docs/player-flows.md describes each flow.

- `native/bale-app/src/player_flow/` is the state (`PlayerFlow`), one per visit to the player. An event goes in (a key's request, news of the
  film, an answer of the server, a tick, a time that has come), and it calls what it wants done on a `World` (`world.rs`), at once and in order. It has no lock, no
  thread and no clock of its own. The *pipeline* (`pipeline.rs`) is the right to open, replace or stop a film: one flow has it, the others wait
  their turn, are refused or are dropped, each as docs/player-flows.md says.
- Every order that has an answer has a number. An answer whose number nobody waits for any more is dropped, in one place. That rule replaced
  the checks after each `await`.
- A step that panics ends the visit, not the app (`guarded.rs`): the film closes, the server gets its stop, and the viewer is back on the page
  before with "This couldn't open".
- The tests (`player_flow/tests/`) play with a pretended film, server and clock. `random.rs` throws thousands of random events at the state
  and checks what must always hold: one film at a time, everything opened is closed, nothing waits for ever.
- `native/bale-native/src/player/` is the owner. A `Visit` holds the film, the subtitles, the controls and the play, carries out what the state
  asks (`world.rs`, `orders.rs`, `films.rs`, `questions.rs`) and has the timer that ticks ten times a second. A thread or a timer knows a
  visit by its number only, so an answer for one that is over reaches nobody.

The page in C# (`PlayerPage*.cs`) has what only XAML and .NET have: the elements with their sizes, the keys, the switch of HDMI, the leases
on .NET's memory and the release of what rests in it. `player_host.rs` has what is asked of it. Both sides are held to the same samples
(`native/bale-app/tests/data/player.json`, `PlayerHostTests`). The debug commands go straight to the owner (`debug.rs`, `debug_abi.rs`).

What the C# player's tests proved is proven in Rust: the flows in `player_flow/tests/`, the rules in bale-core. A thousand questions that the old
.NET tests asked of the rules, with their answers, are kept in `native/bale-core/tests/fixtures/film-rule-questions.txt`.

### Stays in C#

Only until docs/rust-app-plan.md is done (owner 2026-12-26: all of it moves, .NET leaves Bale):

- The app shell (`src/Bale.Xbox`): page frames, navigation, the player's page around the Rust player, and the C# that feeds the Rust UI.
- What the debug server is asked of C# objects ("The debug server", below).
- Logic that is only glue between C# objects.

## The app's log (2026-12-28)

`bale.log` is Rust's in every build: `native/bale-core/src/app_log.rs` has the form of a line, the redaction, the limit of 1 MiB and
what becomes of a full file; `native/bale-native/src/app_log.rs` adds LocalState's folder and Windows' clock. Rust's callers write
to it directly, C#'s `Services/Log.cs` through `bale_app_log_write`. A debug build keeps the newest 2,000 lines in memory for
`bale-debug.sh log`.

The lines of `ui::log::write` stay in their own ring of 500 (`rust-player`, `"log"`): a page writes 40 to 60 of them each time it opens,
one for each card and row, most of them on the UI thread while it draws.

## The debug server (2026-12-28)

Debug builds only (the feature `debug-probes`). `native/bale-app/src/debug_server` has every request and answer, tested on Linux
against a made-up window (`Around`); `native/bale-native/src/debug_server` has the socket, the window's thread and the pressed keys.
It answers what is about the window, the pages, the player and what is stored by itself, and starts with
`bale_debug_server_start`, for a host in C# or in Rust alike.

What is about C# objects goes on to the host through a callback, as JSON (`HOSTS` in `routes.rs` is the list): the probes with a player of their own.
`Services/DebugServer.cs` answers those. Without a host they say so.

What is measured of the film that plays is read on the player's own look, once a second: `native/bale-app/src/film_measures` makes the
rows of what `native/bale-native/src/film` and bale_gpu.dll say, and keeps what one film's rows need from look to look.

## Rules

- A slice that changes behaviour is a bug, not a port. Behaviour changes go in their own commits.
- The software-decode allowlist and every other owner-set policy keep their comments in Rust.
- Never log tokens, URLs, headers or media titles from Rust either.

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
