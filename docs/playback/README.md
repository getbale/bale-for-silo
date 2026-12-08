# Playback

Playback rules and notes, kept together so they can move with the playback engine when it becomes its own repo
(planned after the first Store release, built on AetherEngine's approach).

- `decoder-policy.md`: decoder routes, capability claims, HDR and Dolby Vision, bit depth, FFmpeg, AV1 (rav1g and
  dav1d), software decode, subtitles, audio, start budget and seek watchdog.
- `skip-transport.md`: LT/RT and J/L skips in the player.
- `diagnostics.md`: console throttling, debug probes and memory readings.
- `audio-switch.md`: how a direct play switches audio tracks, and the routes that failed (read before changing it).

These are binding for anyone changing playback code; `AGENTS.md` at the repo root lists the code paths and the
headline rules.
