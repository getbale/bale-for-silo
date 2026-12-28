<!-- Moved verbatim from AGENTS.md on 2026-12-03. Its rules are binding for anyone changing playback code. -->

### Player skip transport

- While the player is showing, **LT / keyboard J skips back 10 s**, **RT / keyboard L skips forward
  30 s**. Test with `scripts/bale-debug.sh key j`, `key l`, `press lt` and `press rt`. Both real analog
  trigger injection and keyboards go through the root preview-key path. Only the first DOWN acts;
  repeats and key UP are consumed, with no hold-to-scrub (`silo-android androidTvApp/.../player/TvPlayerRemoteKeyAction.kt`).
- Intervals are `TvPlayerScreen.kt`'s `LEGACY_TV_VIDEO_SEEK_INTERVALS`, also the defaults in
  `shared/.../model/settings/SeekIntervals.kt`: 10 back / 30 forward. Clamp to 0 / known movie
  duration. Rapid presses accumulate from the last requested source target, not a stale player clock.
- Skips and `bale-debug.sh seek` share one absolute-source path (`player_flow/seeking.rs`). A local seek waits
  for `SeekCompleted`; a target outside a produced/reanchored HLS window, and every progressive-remux
  seek, uses negotiated protocol-v3 `seek_reanchor`, retaining the same route, plan, session and tracks. This does not spend failure
  recovery budget. Seek completion flushes the actual landed source position through the sequenced
  progress reporter/journal, including short clamped seeks; pause state is preserved. A seek made while a quality or track
  change replan holds the player waits for it instead of being refused: the replacement mounts at the newest target when
  it can, else the seek follows it (silo-server `4a73f48`, `d22e55f`; `player_flow/skips.rs`).
- **Seek watchdog (AetherEngine seek budgets, 2026-11-18):** a local seek (native or FFmpeg, never a reanchor) is watched
  until `SeekCompleted` or the clock near the target, past the skip's 10 s wait. After 15 s (`seek_watchdog.rs`,
  `player_flow/seek_watch.rs`) the attempt's first stuck seek remounts the same plan at the target
  (its own start budget bounds it); a later one fails through the single replan as `softwarePipelineFailed` /
  `nativeItemFailed`, keeping every claim. A newer seek restarts it; Back, suspension and replacement mounts drop it; the
  check never calls a locking FFmpegInteropX member. Debug: `bale-debug.sh seek-watchdog hang=once`. docs/player-plan.md,
  "Seek watchdog".
- Passive feedback copies `TvSkipSeekIndicator.kt`, `TvPlayerScrubber.kt` and `TvPlayerChrome.kt`:
  a signed skip/landing-time chip, resting 4dp track (white at 22% / Paper fill), elapsed and
  minus-remaining / wall-clock end time. Inter uses the TV 0.86 text scale; Android dp is 1:1 with
  Xbox effective pixels. No puck or focusable scrubbing, no transport buttons yet (the official
  44dp button metrics live in `TvPlayerTransportVisualPolicy.kt`). Every press restarts the official
  `SKIP_FEEDBACK_HIDE_MS = 1200` timer. Feedback never moves focus or changes Back / I / View.
