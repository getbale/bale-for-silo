<!-- Moved verbatim from AGENTS.md on 2026-12-19. -->

# Deliberate deviations from the official Silo apps

Layout and look are not listed here: `docs/ui/ui-spec.md` is their source.

**Deliberate deviations.** These differ from the official apps on purpose. Keep them; don't
"fix" them back.

- **Hardware Decoding (owner, 2026-11-30; renamed 2026-12-01):** Settings › Playback › Video has a device-local On / 4K Only picker (stored value remains `above_1080p`).
  On keeps the existing decoder policy. 4K Only prefers FFmpeg software for supported H.264/HEVC/VP9 streams at
  1080p and below, including HDR and Dolby Vision base layers, inside the software envelopes; larger, unknown or
  unsupported streams keep the existing hardware/fallback route. AV1 and software-only codecs are unchanged. The
  official Android TV and tvOS Settings have no decoder preference (checked 2026-11-30); this avoids the shared Xbox
  hardware-decoder corruption described in docs/hardware-decoder-corruption.md. Details: docs/software-decode.md.
- **GPU film grain (owner, 2026-11-27):** AV1 on the dav1d path always applies grain on the GPU (D3D11, bale_gpu), with no
  setting: the Settings › Playback › EXPERIMENTAL toggle (2026-11-19) is gone. It needs no zero-copy or D3D12; CPU grain is only
  the fork's fallback when its open-time probe fails.
- **SDR Brightness:** Settings › Playback › HDR on SDR TVs offers a device-wide, persisted SDR white for the console
  tone map of HDR video on an SDR TV: Default (100 nits) or 80/120/150/200/250/300 nits, sent as the fork's
  `bale_tonemap_white_nits` to Bale's stage and rav1g's display pass (owner, 2026-11-24; `SdrBrightness`,
  docs/gpu-tone-map.md). The official apps never tone-map on the device, so they have no such row.
- **Calendar focus** follows the selection: the selected pill/day, then the first card, with
  per-row memory.
- **Player controller map** (owner's design, 2026-11-16; media remote keys stay official):
  - D-pad on clean playback brings up the controls; further presses move between buttons.
  - A with the controls hidden (playing or paused) brings up the controls with Play/Pause focused and
    changes nothing else; with the controls up, A presses the focused button, so pausing takes a second A
    (owner 2026-12-08; before, A paused at once and resumed a paused player without the controls).
  - Triggers: a tap skips 10 s back / 30 s forward (on release); held past ~250 ms they rewind /
    fast-forward steadily from the current position with no skip first (owner 2026-11-17; no speed ladder).
  - Bumpers jump to the previous / next chapter.
  - The controls hide after a while without input.
- **Display resolution matching.** Auto version choice picks the file that best matches the
  connected display, not always the highest resolution (bandwidth and resources on 1080p TVs). It
  ranks only inside the current edition (the official Edition rule: Edition is the cut, history
  picks only the edition); an explicit pick still wins; unreadable display modes give the official
  server order. On by default; the toggle comes with the 0.2.x Settings menu. Decode claims stay
  decoder-based: the display only affects version choice. See `docs/player-plan.md`, "Display
  resolution matching".
- **Episode codes** are `S01E01` everywhere (`E01` without a season), as under the official season
  row; the official apps also use `S1:E2`, `S1·E2`, `S1 · E2` and `S1E2` elsewhere (owner, 2026-11-17;
  `EpisodeCode.Format`; reported upstream).
- **Detail hero row memory** follows Apple TV (owner, 2026-11-18; Apple `067e6cee`, `TVDetailActions.swift`):
  entering the action row lands on the action last focused there, else Play; Play stands in for one that can't
  take focus, Watchlist for Play; reset per page (`DetailHeroFocus`). Android TV now does the same (`cb588a39f`,
  2026-11-30), so this is parity, except that a briefly hidden Edition falls back to Version on Android and to
  Play in Bale and Apple TV.
- **Series years on cards** followed Apple TV, not Android's single year (owner, 2026-11-18; Apple `9718f17b`,
  `CardYears.swift`): "2019 – 2023" once ended or cancelled, "2021 – Present" while returning, else one year. No page
  draws them since the Rust pages, whose cards show only the title. Detail and the hero keep one year, as on Apple TV.
- **Track picks across a Version or Edition change** follow Apple TV, not Android's onVersionSelected, which
  clears both (owner, 2026-11-18; Apple `417508d9`, `TVItemDetailView.swift`, `DetailPlaybackFormatting.swift`):
  a subtitle pick moves to the new file's track with the same language, forced and SDH flags (same full tag
  first, then the same title, then the same format), else Auto; Auto and Off carry. Apple ignores the format and
  a blank title hides the embedded one there; Bale keeps a PGS pick PGS, as the server's track resolver does, and
  reads "Forced" or "SDH" from the embedded title when the title is blank (owner, 2026-12-19). A Version pick
  keeps an audio ordinal the new file has; an Edition pick that changes the file drops it.
- **A proxy's block doesn't sign out** (2026-12-23): when the login's renewal is answered with 403, both official apps end the
  session, whoever said it. Silo itself never answers a renewal with 403; a proxy in front of it that blocks a request does. Bale
  ends the session only on the server's own refusal: 400 or 401 from the server, or a 403 with a problem document
  (`session.refresh`, native/bale-core/src/account_calls/session.rs).
- **Closed caption channels:** the subtitle menus offer every CEA-608 channel the stream carries, a row each (CC1 to
  CC4; a stream with CC1 alone keeps one "CC" row), where Android TV and AetherEngine show one CC1 track (owner,
  2026-11-26; `playback_closed_captions.rs`, docs/closed-captions.md).
- **Closed caption flash:** 608 flashing characters blink, half a second shown and half a second gone with their row's
  background steady (47 CFR 15.119 (h)(2)), where Android TV (Media3) and AetherEngine draw flash steady (owner,
  2026-11-26: captions as authored; `subs::cc::ass`, docs/closed-captions.md).
