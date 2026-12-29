<!-- Moved verbatim from AGENTS.md on 2026-12-19. -->

# Windows on the Xbox: what surprised us, and Microsoft's docs

## What compiles and then fails on the console

- **Composition mask brushes can't be nested**: combine the masks into one image or one brush.
- **Windows can only partly draw SVG**: Silo's DiceBear preset avatars load as PNG.
- **Injected gamepad buttons** are `Windows.Gaming.Input.GamepadButtons`.
- **`CurrentVideoStream` and other members of FFmpegInteropX's source take its lock**: the thread of the interface never
  calls them while a film plays (docs/player-plan.md, "UI thread (all routes, after the 2026-11-18 deadlock)").

When the app dies with nothing logged, look for a crash dump (`scripts/bale-debug.sh alive`), or add lines to the log,
redeploy, and read `scripts/xbox-logs.sh` to see the last step reached.

## Platform docs (check before guessing)

Look up UWP media and Xbox app behavior in Microsoft's docs before guessing:

- [UWP audio, video and camera](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/)
  (most useful): MediaPlayer, MediaSource/AdaptiveMediaSource, codecs, HDR, audio, timed text,
  custom media sources.
- [Xbox HEVC/4K guidance](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/hevc-xbox):
  `hevcPlayback`, ProtectionCapabilities checks, extended memory, display modes (60 Hz with
  3:2 pulldown; no 120 Hz media modes), `MF_MT_DECODER_USE_MAX_RESOLUTION` and DPB count.
- [UWP on Xbox](https://learn.microsoft.com/en-us/windows/uwp/xbox-apps/) and the general
  [UWP docs](https://learn.microsoft.com/en-us/windows/uwp/): app model, suspend/resume,
  capabilities, system resources (Series apps get D3D11/D3D12 at FL 11.0; see docs/player-plan.md
  for what was measured).
