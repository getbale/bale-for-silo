<!-- Moved verbatim from AGENTS.md on 2026-12-03. Its rules are binding for anyone changing playback code. -->

### Playback decoder policy

- **Never let MF scale 4K SDR to a smaller display (2026-11-17):** on Xbox its video processor leaks
  driver state per open and Bale crashes at ~23 opens. The tone-map route passes the display size
  (`bale_tonemap_output_width/height`) and plain SDR larger than the display takes the
  `console_downscale` route (d3d11va + bale_gpu scale-only), both through bale_gpu's linear-light area
  downscale. Since wrapper bale.80 the same stage runs on FFmpeg software frames (phase B of
  docs/software-decode.md): a software H.264/HEVC/VP9 route takes both, and a software frame above 1080p plays only
  through it or on a display known to fit it. Details, evidence and gates: docs/player-plan.md "4K SDR downscale on
  smaller displays".
- **Bit-depth rule (owner, revised 2026-11-18):** work at source depth, deliver at display depth, AV1
  included (owner, 2026-11-26: its temporary 10-bit exception ended with rav1g as the default). Every stage that
  processes video (tone map, film grain, scaling, colour or format conversion, repack, FFmpeg sws/filters,
  bale_gpu shaders, the fork, rav1g) keeps the source's depth: 8-bit in, 8-bit out (NV12); more than 8 bits
  in, 10-bit out (P010; 12-bit is capped to 10). Never reduce processing depth. Don't raise 8-bit to
  10-bit either, with one exception where it makes sense: bale_gpu's SDR area downscale (the 4K-on-smaller-
  display route) writes P010 for 8-bit sources too, because averaging in linear light yields values between
  8-bit codes. AetherEngine does the same per stage (software decode, deinterlace, tone mapper and upscaler
  output the input's depth; AV1 grain at the stream's depth). The console tone map's inputs are all 10-bit,
  so it writes P010, and the native video output guard rejects NV12 stage output unless bale_gpu lacks P010 or
  Bale requested 8-bit for that mount. **Phase 2 (2026-11-19):** on an 8-bit SDR display (current HDMI mode
  below 30 bpp or unknown, not HDR passthrough, not debug `output-depth source`) the console stage (tone map
  or SDR downscale) writes **dithered 8-bit NV12** in the same pass instead of P010, rounding once at full
  precision (rav1g's R2 threshold since 2026-11-26, owner: no cost on the console bench; bale_gpu's debug word
  `bayerdither` selects the static 8x8 Bayer it replaced; bale_gpu bit `BALE_TONEMAP_OUTPUT_NV12_DITHERED`). On the
  rav1g route the fork hands the same key to rav1g's display pass (tone map, or SDR scaled to the display:
  `Rav1gRouteDecision.DownscaleStage`), which writes ordered-dithered NV12 itself after grain and tone map (rav1g
  0.7.0-alpha.1+) with the same R2 threshold, so both routes write the same 8-bit codes for the same value. The
  decision is Rust (`engine_output.rs`, `stage_output_depth`), sets the fork key `bale_tonemap_output_depth=8`, and
  the guard (`video_output_guard.rs`) then accepts NV12 only with the tone-map mark, and marked
  P010 still (HDR passthrough, a 30+ bpp display, a wrapper that ignores the key). Needs a fork wrapper that reads
  the key; older ones keep P010.
  FFmpeg software decode outputs P010 for every source above 8 bits (fork bale.41+) and NV12 for 8-bit sources, also 4:2:2, 4:4:4, full range, RGB and grey (bale.42+).
  dav1d now hands MF CPU NV12 for 8-bit AV1 and P010 for 10-bit on D3D11 (owner, 2026-11-19);
  rav1g takes NV12 textures for 8-bit and P010 for 10-bit. The dav1d D3D12 zero-copy route is gone (owner,
  2026-11-27), with bale_gpu's `bale_zc_*` exports and D3D12 repack: nothing in Bale registers D3D12 or keeps a
  P010 pool with shifted 8-bit samples.
  The engine's output is capped at the display's depth, per mount (Rust
  `engine_output.rs`, passed to `bale_gpu_engine_session_open_target` as `MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT`,
  logged once per open with current HDMI bpp): P010 → R10G10B10A2 for HDR passthrough (not console tone-mapped),
  or SDR output on a current HDMI mode of at least 30 bpp; otherwise B8G8R8A8. Unknown display depth treats SDR
  as 8-bit, AV1 included. NV12 (8-bit sources, 8-bit AV1 included, server transcodes, a stage on a bale_gpu without
  P010) and unknown frames always keep B8G8R8A8. Frame depth, decoders, tone map and scaling are unchanged.
  See docs/player-plan.md, "First 10-bit video after a boot slows the console GPU". Debug `bale-debug.sh output-depth display|source` selects the display ceiling (default, as in
  release) or the old P010 → R10G10B10A2 behaviour; `bale-debug.sh engine-target auto|bgra|rgb10|fp16` still
  overrides everything for the next engine open. Both are memory only; `auto` (alias `default`) follows the policy.
- FFmpegInteropX, the activation of its classes and the license texts ship in **all** builds. Keep the
  package checker: Windows only finds the classes that the manifest names.
- Native FFmpeg is **9.1.0-bale.dav1d.1.5.5.p2** (FFmpeg n9.1 with patch set p2, which only adds
  `av_bale_heap_bytes` to avutil; dav1d 1.5.5; release tag `native-ffmpeg-9.1-dav1d-1.5.5-p2`), built by Bale: upstream's NuGet packages stop at 8.1.2 / 9.0.2-pre01.
  Keep wrapper `FFmpegInteropX.UWP.Lib` on the pinned **2.1.0-bale.N** fork (currently **2.1.0-bale.91**),
  consumed from [getbale/bale-ffmpeginteropx releases](https://github.com/getbale/bale-ffmpeginteropx/releases).
  `scripts/ffmpeg-native.json` and `scripts/ffmpeginteropx-wrapper.json` pin their release tags
  and SHA256s; `native/bale-xbox/package/build.sh` fetches and verifies them. Its package check reads dav1d's version
  from the actual MSIX and compares the wrapper DLL and provenance hashes with the pinned wrapper package.
  Rebuild with the manual `ffmpeg-native.yml` workflow (repository/ref/dav1d-tag inputs), preserving
  all other upstream submodule pins and FFmpeg flags: GPL/version3/encoders remain disabled;
  never enable x264/x265. FFmpeg source changes go only through reviewed patches in
  `scripts/ffmpeg-native-patches/` (named by the `patch_revision` input/pin, e.g. `p1`); the
  build script allows them to touch only `libavcodec/libdav1d.c`. Releases are immutable. See `docs/player-plan.md` for provenance and
  rebuild steps; do not overwrite assets or update a pinned hash without reviewing the new build.
- Wrapper changes go to [getbale/bale-ffmpeginteropx](https://github.com/getbale/bale-ffmpeginteropx)
  as commits; see its [`bale/README.md`](https://github.com/getbale/bale-ffmpeginteropx/blob/main/bale/README.md)
  for build/release steps. The fork's CI forbids IDL/project changes and checks the built winmd's public
  type names against the retained upstream package. Bale no longer carries the wrapper patch series
  or builds wrapper packages; native FFmpeg builds remain here.
- **AV1 chain (owner, 2026-11-26: rav1g is the default AV1 decoder in release builds too, since the commit that
  wrote this; debug default since da3e045):** rav1g (D3D12 compute, the fork's GPU provider, `bale_av1_decoder=1`) →
  the fork's in-open dav1d fallback (at most 1080 lines) → one same-plan dav1d remount after a rav1g failure at a known
  source height of at most 1080 (`av1_decoder.rs`) → the ordinary replan or server transcode. rav1g takes a
  software AV1 mount only where Bale's once-per-process check finds rav1g.dll usable (`native/bale-native/src/console/rav1g.rs`,
  `av1_decoder::library_status`: packaged, loads, has the 14 exports the fork resolves and interface 4, as the fork's
  loader judges it); otherwise AV1 stays on dav1d at 1080p60 exactly as before. **Claim:** with a usable library every
  build claims AV1 Main 8/10-bit up to **2160p60** at a **40 Mbps soft ceiling** (`max_bitrate_kbps` 40 000, which
  silo-server's `videoDecodeTakesSourceV3` holds the source's bitrate to; owner: tested to 4K60, reliable to about
  40–60 Mbps, real content stays under 40) beside dav1d's measured 1080p60 entry (no bitrate bound), plus the HDR AV1
  tone-map promise of rav1g's display pass (`Av1DynamicRangeMappingSupported`); Auto's display matching counts the
  same entries. dav1d (D3D11, CPU NV12/P010 buffers, GPU film grain, **max 1080p**) stays for older consoles and
  as the fallback; the measured Series/AVX2 software-device claim gate covers both entries.
  dav1d must not require D3D12: neither claims nor its default configuration register zero-copy.
  `bale_film_grain_mode=3` is the dav1d path's grain (owner, 2026-11-27: the only setting; private D3D11 staged upload +
  bale_gpu grain, CPU grain on probe failure); `0` means dav1d applies grain (debug `grain=dav1d`). Bale no longer sends
  mode 2 (the fork's zero-copy GPU grain) nor `bale_d3d11_upload`.
  `bale_dav1d_export_film_grain=1` (`ffmpeg-tune grain=off`) wins over every mode: export only, no grain applied.
  The debug `dav1d-path zerocopy` switch and `ZeroCopyRuntime` were removed on 2026-11-27 (owner: no dav1d zero-copy
  route). bale_gpu's `bale_zc_*` exports and its zero-copy modules were removed the same day: the fork resolves those
  exports only on its own zero-copy route, which Bale never takes. The memory ledger's category 5 stays reserved.
  rav1g always sets `bale_av1_fallback_max_height=1080` (wrapper bale.59): a taller stream whose GPU
  open declines fails with MF_E_UNSUPPORTED_FORMAT and takes the normal failure replan. A failed active
  rav1g mount remounts once on dav1d only with a known source height of at most 1080 (never the scaled
  output height); taller/unknown sources replan directly, withdrawing software claims including 2160.
  rav1g keeps its 250 ms buffer, 8 decode-ahead frames, frame-rate-based texture cap and display pass
  (`bale_rav1g_display=1`). Every build packages the `scripts/rav1g.json` DLL (an empty pin packages none), and
  `native/bale-xbox/package/check_package.py` requires it, hash-checked with its licences, in debug-server and production
  packages alike. `build.sh`'s `RAV1G_TEST_*` variables, which are a manual CI run's `rav1g_test_*` inputs, package another
  release in the debug-server package alone, never production, without editing the pin (docs/player-plan.md, "rav1g",
  "Test build"). **Prewarm (every build):** a resting Home with an AV1 title on it (owner 2026-12-22;
  `av1_decoder::prewarm_home`) starts rav1g's device and pipeline compiles
  (`bale_rav1g_prewarm`, ~6.5 s on a Series X), else the Detail page when its selected or
  Auto version will play on rav1g (owner 2026-11-26; `av1_decoder::prewarm_candidate`): once per process, on the thread pool, never at app start, never while a playback
  runs (`native/bale-native/src/console/rav1g.rs`). Debug-only:
  `av1-decoder dav1d|rav1g` (rav1g also prewarms at once) and `av1-claim 1080|2160|2160-dav1d` (defaults rav1g and
  2160, the release behaviour; 1080 forces 1080p60), `rav1g-tune` and the rav1g perf logs. See docs/player-plan.md, "rav1g".
- All builds tune dav1d's software AV1 with `bale_decode_ahead_frames=16` and a 1000 ms
  MSS BufferTime (the rav1g route sets its own 8 frames and 250 ms, `av1_decoder.rs`). Above 1080p
  `SoftwareDecodeTuning` trims decode-ahead to 8 and BufferTime to 500 ms
  (~460 MiB less at 4K, console-measured) and sets `bale_dav1d_max_frame_delay=6` (width > 1920 or
  height > 1080), using route dimensions from the source for original delivery or the effective
  recipe with source fallback otherwise. Unknown size leaves delay unset; hardware/system video
  gets none of these keys. This tuning does not expand the measured software-video capability bounds.
- **Software video (owner, 2026-11-17, as AetherEngine; narrowed 2026-11-24):** Bale declares the software-only
  codecs its FFmpeg build decodes (`SoftwareDecodePolicy.VideoCodecs`): a software `video_decode` entry each,
  bounded only at 60 fps (owner: app-mode output is at most 60 Hz), except AV1, which keeps its own bounds
  (dav1d's measured 1080p60, and rav1g's 2160p60 at 40 Mbps where its library is usable). The route (`route::hardware_admits`) plays a file on the console's hardware decoder when a probed
  hardware entry takes its bit depth and size and the profile is 4:2:0 H.264 up to High / HEVC Main(10) / VP9 profile
  0/2; otherwise the route is software. Packages (progressive, HLS) still carry only the codecs verified there
  (`PackagedVideoCodecs`). Auto's display matching counts a version only where the console plays it (hardware entries for profiles the hardware decodes,
  bounded software entries, the fallback via `fallback_admits`), so it never prefers a software 4K decode.
  `SoftwareDecodePolicy.VideoCodecs` now means the software-only codecs (no hardware decoder). Video
  outside the FFmpeg list goes to server transcode. Measured AV1 evidence: 8/10-bit, **1080p60** (0.1.230 at 24 fps,
  0.1.439 at 59.94 fps), dav1d's entry; since 2026-11-26 every build adds rav1g's **2160p60** entry at 40 Mbps where
  rav1g.dll is usable (owner: tested to 4K60 on the console).
  MPEG-4 Part 2 and every other non-AV1 software codec use FFmpegInteropX's ordinary software output,
  never AV1-specific grain options or D3D11VA. MPEG-4 measurements (owner's Series X, 30 s each, 0 late frames):
  512×384 (0.06 cores), 720×480 (0.08), 1920×1080 (0.30); its claim is unbounded since 2026-11-17. Software video remains limited to the measured Series/AVX2
  devices; software AV1 and MPEG-4 need no zero-copy registration. AVI is an FFmpeg-only original
  container; neither AVI nor MPEG-4 is offered over progressive/HLS. `WithoutFallbacks` withdraws
  both; a failed FFmpeg software mount withdraws software codecs and AVI on the single replan.
- **Software fallback of the hardware codecs (phases A and B, owner 2026-11-24, docs/software-decode.md):** H.264, HEVC
  and VP9 the console's decoder can't take decode in FFmpeg software inside console-measured envelopes, claimed as
  bounded software entries (`software_decode::FALLBACK_ENVELOPES`: at 1920x1080 H.264 `high 10` 8/10-bit and HEVC `rext`
  12-bit up to 60 fps, H.264 `high 4:2:2`/`high 4:4:4 predictive` 8/10-bit, HEVC `rext` 8/10/12-bit and VP9 `profile
  1`/`profile 3` up to 30 fps, no bitrate bound; and 8-bit H.264 `constrained baseline`/`baseline`/`main`/`high` up to
  3840x2160, 30 fps and 50 000 kbps; ffprobe's lower-cased profile names). The server can't hold files to them where the
  profile-blind hardware entry admits the file anyway (8/10-bit HEVC RExt and VP9 profile 1/3 up to the probed size at
  60 fps, 8-bit H.264 4:2:2/4:4:4 up to 1080p60), nor see chroma (`rext` 12-bit is 4:2:0 and 4:2:2), so the route
  decides each mount (`route.software_fallback` → `film_opening`): one of the attempt's current software entries must
  admit the delivered file's catalog version (`software_decode::fallback_admits` over `formatting::decodes`), a file not
  known to be 4:2:0 stays at or under 30 fps, DV base layers require the explicit Hardware Decoding preference above,
  and a stage the route needs runs on software
  frames (phase B, wrapper bale.80+, `software_stage`: the tone map for HDR on an SDR display; the downscale for a
  larger frame, required above 1080p unless the display is known to fit it, since Media Foundation must never scale
  those down); everything else is refused ("The video codec cannot use the local fallback"). On a software route
  the film's settings keep FFmpeg software forced with the stage's keys. The decoder check and the native output guard
  expect the software decoder's stream. The 4K entry is claimed only where the stage takes software frames
  (`SoftwareDecodePolicy.ForSoftwareStage`), and display matching never counts it. HDR files inside a software envelope
  (10/12-bit, any chroma, PQ/HLG, never DV) are promised the console tone map
  (`DeviceCapabilities.SoftwareDynamicRangeMappingSupported`, `tone_map::can_manage`). VC-1/MPEG-2 have no fallback. A
  failed software route withdraws every software entry on the single replan, and for a hardware codec the codec itself
  (a remux of the same stream would fail the same way), so the server transcodes; a failed tone-map route withdraws only
  the promise. AV1 and the software-only codecs never take this stage: AV1's tone map and downscale are the rav1g route's
  own (rav1g's display pass, or the fork's stage on rav1g's frames; the fork's in-open dav1d fallback runs the stage when
  rav1g's stage keys are set), and dav1d's AV1 route sends no stage key. Debug `ffmpeg-tune
  swfallback=on` decodes past the envelope for measurements, through the route's stage.
- Hardware video claims (H.264, HEVC, VP9, VC-1, MPEG-2) follow the console's own decoder report, not hand-set
  bounds. `native/bale-native/src/console/decoders.rs` asks the D3D11 video device once per process, off the UI thread,
  and `evidence::for_hardware` claims the largest of 1080p/4K/8K each profile accepts at
  60 fps with no bitrate bound. A failed or empty probe keeps the fixed H.264/HEVC 1080p baseline
  with no VP9. Never run D3D12 video queries in production: they removed the device. Display fit
  belongs to Auto's version choice, never to a smaller claim. VP9/VC-1/MPEG-2 direct play always takes the
  FFmpeg demuxer with the system decoder and is never offered over HLS.
- **Player:** IMFMediaEngine (`native/bale-native/src/film/`, docs/rust-port.md, "The film itself") is the only player (default since 2026-11-17; Windows
  MediaPlayer, the way out when the engine could not open a stream, went on 2026-12-27, owner). A source the engine
  refuses is a failed mount like any other, neither the decoder's nor the network's fault, with its HRESULT in the log:
  the same-plan remounts (dav1d for rav1g, without the console stage) and the one replan follow. An open that takes long
  is not refused: it waits as long as the start budget lets it, and then fails as the budget's.
- `route::decide` (bale-core `route.rs`) decides each mount. HLS always plays through the Rust HLS reader and FFmpeg; Windows'
  AdaptiveMediaSource was removed 2026-11-17 (owner: it cannot feed IMFMediaEngine). A mount whose segments to the
  playlist's end hold no media (Silo's answer past a transcode's real end, server `4bee8f8`) ends playback as `MediaEnded`
  does (`EndAtEmptyTail`), never a replan. Through a server outage FFmpeg plays the reader's queued buffer while the
  reader retries a failed request, or a body cut mid-way, with the web's reconnect backoff (server `40c093c`,
  `outage_budget.rs`); the stream faults only once that budget is spent. Direct AV1/MPEG-4 Part 2
  forces FFmpeg software video; audio-only fallback forces the system video decoder and validates
  reported engines before playback. Direct MKV/WebM/AVI uses the FFmpeg demuxer (HuitzilAV's for MKV
  and MP4 with H.264 or HEVC, docs/rust-port.md slice 7) with system
  video (Windows' MKV source over-reads ~2.2x and stalls on sparse subtitle tracks); MP4 stays on
  Windows' source (measured equal on both). AAC/MP3 use the pinned winmd's system audio switches;
  Dolby follows the [per-file and endpoint policy](audio-switch.md#dolby-is-decoded-by-ffmpeg-unless-the-output-does-more-2026-12-22).
  Windows preserves E-AC-3 JOC/Atmos on outputs with a spatial format and handles outputs with Dolby passthrough
  or unknown capabilities; FFmpeg decodes the rest.
  Passthrough remains unclaimed.
- `server_remux_progressive` (enabled since 2026-11-14) is one forward-only fMP4 response: always
  FFmpeg's non-seekable input (`RustProgressiveStream` → its Rust `IInputStream`, `winrt_stream.rs` →
  `CreateFromInputStreamAsync`), never Windows' sources, which need a length and ranges. Never send a
  Range on it. Its reads must never throw (the wrapper's `InputStreamRead` has no exception
  handling): failures end the data and set `Faulted`. It mounts at player 0 (its keyframe origin),
  and every seek, reconnect and 60 s idle resume is a `seek_reanchor`; a progressive mount failure
  replans without progressive. Claims: `mp4`, no VP9/VC-1/MPEG-2, MP4-muxable audio only,
  `progressive_range_refusal_v1`. See docs/player-plan.md, "Progressive remux".
- Subtitles are drawn by Bale's own overlay (`bale_gpu.dll`), never by FFmpegInteropX cues. Text
  tracks are fetched sidecars (`native/bale-core/src/player_subtitles`, `drawn.rs`). SubRip/WebVTT are drawn in the profile's
  `playback.subtitle_appearance` (Settings › Subtitles; Core `SubtitleTextStyle` → `bale_sub_overlay_load_text_styled`,
  subtitle ABI 5); ASS keeps its authored styles and image subtitles their pixels, as on Android TV. PGS on HLS/progressive uses
  lossless `.sup` windows (`windowed=1`, source PTS), decoded in Rust into the same bitmap overlay.
  Claim `embedded_bitmap` only on these packaged deliveries; the server gates it to embedded PGS.
  Do not claim `sidecar_bitmap`: external bitmaps, DVD/DVB sidecars have no server representation.
  Image tracks (PGS/DVD/DVB) on original_http still come from direct MKV: `drawn.rs` gives
  the stream index, the player binds
  the overlay to a sink token and passes `bale_subtitle_stream` / `bale_subtitle_sink` to the FFmpeg
  source (wrapper patch 0022). With `bale_sub_packets=1` (every build since 2026-12-30) FFmpegInteropX hands their packets to
  bale_gpu undecoded, and HuitzilAV's `huitzil-subtitles` reads and draws them (`subs/packets.rs`); FFmpeg decodes them only if
  bale_gpu can't, or with `ffmpeg-tune subpackets=off`. The claim is `native_embedded` on `original_http` alone; `Clear` does
  not unbind, so every new mount binds token 0 first. A native selection the mount cannot
  draw (invalid plan, non-FFmpeg route, no overlay, failed bind, stream missing from FFmpeg's
  `SubtitleStreams`) sends `subtitle_embedded_failed` on the single recovery replan before Play,
  keeping session, position, tracks and every claim (`in_file.rs`, `PlaybackEmbeddedSubtitleFailure`). Never for a
  sidecar, packaged artifact, burn-in or a `.sup` window fetch; with the budget spent, play on without subtitles.
  In-band CEA-608 closed captions (A/53 `cc_data` in H.264/HEVC SEI and MPEG-2 user data) are decoded by bale_gpu
  `subs::cc` from the fork's packet tap (`bale_cc_sink`, caption ABI `bale_cc_*`) into a live track on the same overlay
  (`player_subtitles/captions.rs`). Every FFmpeg mount of those codecs gets its own decoder and
  token; the subtitle menus list a row for each channel seen, CC1 to CC4 (a lone CC1 stays one "CC" row), and picking
  one is client-only (the mount's decoder switches to that channel; no replan, nothing remembered, a server subtitle
  turned Off first) and survives remounts on its channel (`playback_closed_captions.rs`, `player_flow/tracks.rs`,
  docs/closed-captions.md "In the player"); console check pending.
- FFmpeg audio selection must honor the server's ordinal, not FFmpeg's reordered default:
  map `AudioStreams[].StreamIndex` back to demux order, then set the item's AudioTracks.SelectedIndex
  before Play. Fail closed if the selected stream is missing.
- Display HDR is detected from HDMI modes on the UI thread at player start, including debug
  FFmpeg overrides. The bare baseline is unknown, not a hardcoded SDR display. Claim only HDR10
  from non-stereo PQ modes; native HDR10+/HLG/DV output remains unverified. Owner (2026-11-17):
  HLG must play natively when the TV supports it (as on Apple TV); today only HLG→SDR is done. On a known SDR
  display, eligible selected HEVC/VP9 10-bit PQ/HLG originals use the wrapper's d3d11va + bale_gpu
  BT.2390 stage by default (`client_managed_dynamic_range_v1` on original_http only). Require
  runtime ABI availability and explicit supported colour facts (BT.2020 NCL, or BT.709 for PQ);
  DV 8.1/8.4 and profile 7 use their compatible base layer. DV5, AV1 and unknown facts/displays
  stay server tone-mapped. Never send the claim without selected-version facts or allow alternate
  versions under it. A declined stage, decoder fallback or apply failure uses the single recovery
  replan with the range claim withdrawn, keeping working codecs. Native container sources must
  never present an HDR original on SDR. HDR displays keep native output: direct HDR10 switches
  HDMI to PQ before mounting; restore the default on stop/error, recovery, unload/navigation and suspend.
  A failed switch uses the single replan with all HDR claims withdrawn, not a codec withdrawal.
  Keep the manifest's `hevcPlayback` capability (required for Xbox HDR10/4K, with media memory
  and app/game concurrency implications). Never select 120 Hz for media; use at most 60 Hz.
- An FFmpeg create/open/MediaFailed failure gets the existing single replan with its triggering
  codec claims removed and an explicit server-transcode reason; never retry the same capability.
- **No locking FFmpegInteropX calls on the UI thread during playback (every route, 2026-11-18).** These
  `FFmpegMediaSource` members take the source lock, which the sample thread can hold while it waits on a
  decoder: `CurrentVideoStream`, `CurrentAudioStream`, `MetadataTags`, `PlaybackItem`, `PlaybackSession`
  (setter), `GetMediaStreamSource`, `CreateMediaPlaybackItem`, `StartBuffering`, `ExtractThumbnail`, the
  filter setters and `Close`/`Dispose` (the fork's bale/README.md, "rav1g prewarm and threading notes"; with
  rav1g the UI thread froze in `CurrentVideoStream` and the start budget and debug server stopped with it).
  Call them at open, before the engine has the source (no sample thread yet), on the sample thread (`SampleRequested`
  observers), or on the film's helper thread (`film/helper.rs`). The HUD, stats, `where` and the row Video media type read
  the film's last figures (`film/figures.rs`: read at open, refreshed by the helper, one read at a time, never awaited
  by the UI tick); the film's worker closes the native sources in `film_order`'s order, and the next mount and the
  page's idle trim await that close (bounded, never blocking).
  See docs/player-plan.md, "rav1g".
- **Start budget (silo-apple `b9446d5d`, owner 2026-11-18):** every mount, first plan and each replacement, on every
  route (FFmpeg and Windows' reader, HLS through the Rust reader, progressive), shows its first
  frame within 45 s (`start_budget.rs`), held while the device is offline and deferred while
  a seek, track change or replan owns the mount. When it runs out, ask `BufferingQualityController.StartDeadlinePassed`
  first (its lowering owns the recovery; a refused or failed lowering hands the held failure back); otherwise stop the
  open (cancel the mount, close its transports, end the engine's wait) and send the single failure replan as
  `noPlayableTrackWithinBudget`, keeping every claim (only progressive is withdrawn). Never fire it twice, after a first
  frame, a queued failure, Back or suspension. Debug: `bale-debug.sh start-budget`. docs/player-plan.md, "Start budget".
- DV7 originals declare only `client_dv7_to_hdr10` on `original_http`, with
  `client_video_transformations_v1`. They require FFmpeg HEVC/d3d11va BL-only decoding, never
  the native container source or system decoder. Select the first playable video in demux order;
  reject an incomplete inventory or an EL default before mounting. The Rust `SampleRequested` handler
  checks the live stream after the wrapper assigns its sample and must verify that BL stream plus P010 PQ BT.2020 on HDR, or tone-mapped (marked) P010 BT.709 on SDR. A failure
  withdraws the recipe and client-managed range claim on the existing single replan, keeping
  codec evidence. Never declare DV7→DV8.1 or Dolby Vision output. See docs/player-plan.md.
- **Owner's Dolby Vision rule (2026-11-17).** The Dolby Vision layer is proprietary: it is passed
  through untouched or dropped, never processed or tone-mapped by Bale (like Atmos/TrueHD audio).
  Dolby Vision display: pass Dolby Vision through (Windows' own source and DV path, not the FFmpeg
  base-layer route). On Xbox that is player-led/low-latency DV: the console runs Dolby's licensed
  processing and needs a TV whose HDMI mode reports `IsDolbyVisionLowLatencySupported`, requested
  with `HdmiDisplayHdrOption.DolbyVisionLowLatency`; Xbox does not map DV for non-DV TVs. HDR-only display: play only the HDR base layer / fallback. SDR display: tone-map
  from the HDR base layer, never the Dolby Vision layer. No usable base layer (profile 5) on a non-DV
  display: server. Dolby Vision output is declared only once passthrough is implemented and verified
  on a Dolby Vision display; until then the line above stands.
- Debug switches change how the next film opens (`ffmpeg-tune`, `av1-decoder`, `delivery`; docs/debug-tools.md). None of them
  turns FFmpeg off.
- Never print media URLs, stream grants, headers or media/session exception messages. Log only safe
  HRESULTs, IDs/codecs and fixed diagnostics; keep FFmpeg's native log provider disabled. The app's log
  (native/bale-core/src/app_log.rs) runs every line through `log_redaction.rs` as a safety net, not a licence: credentials are masked in every build, and
  production builds also drop URLs (scheme kept), query strings, IPv4 and host:port addresses and the server's
  problem detail (the tests of `app_log.rs` and `log_redaction.rs`, and `LogRedactionTests`).
