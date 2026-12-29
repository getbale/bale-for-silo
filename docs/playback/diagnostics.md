<!-- Moved verbatim from AGENTS.md on 2026-12-03. Its rules are binding for anyone changing playback code. -->

### Player diagnostics

- **The console throttles the app about 10–15 s after the last controller or keyboard input**, on
  any page and for the whole console. CPU work and DRAM copies get several times slower; GPU memory
  access does not. A film is watched in that state, so measure in it: no input after starting
  playback, and take every reading (CPU, stalls, memory, timings) at the same offset from the last
  key, well past 15 s. A reading right after a key press is not comparable to an idle one.
  Debug-server calls (`seek`, `stats`, `mem`, `threads`) are not input. Never inject F24 to keep the
  console awake: the shell opens the Guide's Capture panel on it. No app-level API tried so far holds
  the fast state. Measurements and what was ruled out: `docs/player-plan.md`, "no input" A/B.
- `ffmpeg-tune` also accepts `ahead=N|default`, `delay=N|default` and `prio=N|default`
  with the same ranges. These memory-only real-player overrides are captured per attempt; omitted keys
  keep their values, `default` clears only that override and restores the release setting (prio unset),
  and invalid updates change nothing. Explicit values win, including zero for ahead/delay/prio. These
  three overrides apply only to software video; they do not affect an open player or HLS
  routes. Production uses the release defaults without debug overrides. `threads=0..16|default`
  sets FFmpeg's software decoder threads (`MaxDecoderThreads`, software video only; 0/default = the logical CPU
  count). `swfallback=on|off|default` decodes H.264/HEVC/VP9 the console's decoder can't take (the route's own
  software decision) in FFmpeg software even outside the release envelope (4K60, 4:2:2 at 60 fps), which release
  refuses, through the route's console stage (wrapper bale.80+); `decoder=software` takes them too but drops the stage.
  See docs/software-decode.md.

- Debug `bale-debug.sh frame-log on` (next attempt, memory only) writes one bale.log line per video sample
  (`frame: t= pts= dur= pos= lead= kind= flags=`) and per engine event (`frame-event: t= kind= pos=`): `t` is
  QueryPerformanceCounter ms, pts/dur/pos 100 ns ticks, so they join with the fork's `Bale rav1g stage` lines on pts
  and time. Debug bale.log moves to bale.1.log at 1 MiB (`xbox-logs.sh N bale.1.log`). docs/player-plan.md, "Frame log".

- `scripts/bale-debug.sh stats` prints all current player rows as `Label: value`, marking overlay-hidden
  rows `[hidden]`; no active player exits non-zero. `stats-rows [list|hide <labels>|show <labels>|only
  <labels>|reset]` filters only the overlay using one comma-separated argument of exact, case-insensitive
  labels (for example, `stats-rows hide "Read-ahead,Stream reads,Dropped (engine)"`). Labels outside the
  known overlay rows are accepted and reported as unknown; `only` also hides future unlisted rows.
  Changes re-render a visible panel immediately, also work before a player opens, and reset on app
  restart; `where` keeps every row. All rows are visible by default; `reset` restores that default.
- **Memory limit (measured 2026-11-20, replaces the 2026-11-18 "~1.2 GB" note):** on the Xbox Series X a Bale-type
  app with the `hevcPlayback` capability gets one 3328 MiB pool for CPU and GPU (`AppMemoryUsageLimit`, the `mem`
  "of 3328.0 MiB"), with a 2857 MiB DXGI budget; textures reached 2828 MiB before `E_OUTOFMEMORY`, with no paging
  slowdown first. Without `hevcPlayback` the limit is 1024 MiB. The old "apps never get past ~1.2 GB" belief was
  wrong. Xbox One and Series S were not measured: Microsoft's documented app limits, written for Xbox One, are 1 GB
  of foreground memory, so design for less headroom there until they are measured. Source and the other console
  limits (CPU and GPU share, copy speeds, throttling): the profiler's results, `Zorro92/xbox-console-profiler`,
  `docs/results.md`.
- `mem` reports `MemoryManager.AppMemoryUsage`, `AppMemoryUsageLevel` and the platform's memory-level events, and
  `Memory split`: the counted video ledger, live requested
  Rust heap bytes (core/gpu; rav1g `n/a` until its DLL exposes them), approximate registered decoded
  artwork and the uncounted residual (native decoders, Media Foundation, WinRT, Composition). Its lines about .NET are from
  the app in C#: scripts read them, and they say nothing any more. Artwork sizes are cached UI-thread snapshots, not measured compositor bytes.
  The Rust System-allocator counters run in every build; their read-out exports are `debug-probes` only, checked by
  CI/package export guards. Details/limits: docs/ui-memory.md, "Memory split". `mem pressure <MiB>|gpu <MiB>|release` holds extra native memory or D3D11 textures (up
  to AppMemoryUsageLimit − 200 MiB) to see whether the platform gives memory back under pressure (docs/ui-memory.md,
  "Memory pressure").
- `I` / gamepad View toggles the read-only stats panel; `scripts/bale-debug.sh where` includes the
  same rows even when hidden. Process CPU is the kernel+user `GetProcessTimes` delta divided by
  wall time: **cores**, then cores / the logical CPUs as a percentage, and that logical
  CPU count. This is app-process load, not system-wide CPU or a single decoder thread's load.
- **Late frames** is available only for FFmpeg software video with `frame-log on`. The pinned FFmpegInteropX
  `Source/FFmpegMediaSource.cpp` `OnSampleRequested` assigns decoded video samples synchronously;
  a later observer compares each sample's PTS with the player clock at delivery (IMFMediaEngine's
  current time, attached once its session is open).
  The count is per mount, with a rolling last-10-wall-second count/rate. Preroll, paused/buffering
  delivery, discontinuities and seeks are excluded. **Delivered ahead** is the last decoded sample
  end minus the current player clock, floored at zero; it is not a renderer queue depth.
- **Judge playback smoothness from stalls + drops, never dropped frames alone.** IMFMediaEngine pauses its clock
  while waiting for data and can report zero drops throughout visibly stuttering playback. All builds show
  **Missed frames** = engine drops + stalled seconds × stream fps, as a percentage of frames expected over
  playing + stalled time. The timestamped native engine-event feed counts waiting/buffering after Playing;
  initial/resume/seek preroll, user pauses and seeking do not count. Totals survive replacement mounts in the
  same playback and reset for the next playback. Network rebuffering counts too.
- Debug stats / `stats` add **Stalls** (count, total/longest ms, last-10-s count/ms, network/decoder breakdown),
  **Dropped (engine)** (cumulative despite MF counter resets), **Decode rate** (rav1g delivery fps / stream fps;
  dav1d unavailable), **Decoder discarded** (rav1g close report), **Starved** (decode-ahead timing), and
  **Playback time** (elapsed wall seconds / media advanced since first Playing, excluding seek jumps). Each completed
  stall logs its heuristic cause; source teardown logs a summary after the decoder's final counters arrive.
  Network evidence is an empty unfinished progressive/HLS reader or range demand waits/time growing between
  state samples; otherwise the tag is decoder. It is a heuristic, not proof of the bottleneck. Details:
  `docs/player-plan.md`, “Playback smoothness”. No frame textures, per-frame callbacks or frame histories.
- Do not infer renderer drops from buffering, clock polling, expected fps or the 23.976-on-59.94 display cadence. Missed frames
  explicitly includes stall equivalents and is separate from the measured engine drops.
