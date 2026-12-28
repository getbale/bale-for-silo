# Video player plan

Bale has a bare player with session recovery and debug stats. This is its phased plan. It copies the
official Android TV player (`silo-android/androidTvApp/.../tv/ui/screens/player/`, protocol in
`shared/.../model/playback/PlaybackProtocolV3.kt`, `network/apiv2/PlaybackV2Api.kt`,
`repository/SequencedPlayback.kt`). The tvOS docs under `silo-apple/docs/tvos-player/` are marked
historical; use them only for intent.

## Engine

The renderer is Windows' `MediaPlayer` + `MediaPlayerElement`. Ordinary direct playback uses
`MediaSource.CreateFromStream` and registered system decoders. Production FFmpegInteropX is the
fallback for allowlisted AV1 video or selected audio that needs bundled decoding; HLS always uses
`AdaptiveMediaSource`. Passthrough is still unclaimed until verified with a receiver.

Server behavior: any video transcode re-encodes audio to AAC (max 6 ch); silo-server's
`planVideoTranscodeV3` always adds `audio_to_aac`. Audio is only copied when the video is copied
(direct play or remux). With the production AV1 fallback, a supported AV1 + EAC3 5.1 file can
stay direct. When that fallback is disabled, fails, or exceeds the measured bounds, server video
transcode produces HEVC + AAC 5.1 instead.

Evidence so far (console, `bale-debug.sh caps`, build 0.1.200):

| | |
|---|---|
| Video decoders | H.264, HEVC, VP8/VP9, MPEG-2, VC-1. **AV1: none.** No Dolby Vision decoder. |
| Audio decoders | AAC, AC3, EAC3, FLAC, ALAC, Opus, MP3 (PCM needs none) |
| Passthrough only | TrueHD, DTS, DTS-HD (IEC-61937 converters, no decoder) |
| Output | Digital Output, 8 ch / 48 kHz float mix |
| Developer's display | 720p/1080p at 50/59.94 Hz, SDR only (no HDR10/DV modes reported); not a hardcoded client assumption |

`bale-debug.sh playtest suite` (0.1.201, Chromium's `bear-*` clips, muted `MediaPlayer`):

| Clip | Result |
|---|---|
| MP4 H.264 + AAC, MP4 HEVC (2 clips), MP4 AC3, MP4 EAC3 | **plays** |
| MP4 HEVC Main10 1280x720 (SDR and HDR10-tagged), MP4 HEVC 3840x2160 8-bit | **plays** (0.1.215). Bale claims HEVC 8 and 10-bit. |
| MP4 / WebM AV1 (8-bit and 10-bit) | **fails**: `UnsupportedSubtype`, MediaFailed 0xC00D5212 (no decoder). Definitive: MediaPlayer can't play AV1 here. |
| WebM VP8+Vorbis, VP9, VP9+Opus | opens, decoders report FullySupported, but never leaves Paused at 0 s. Unexplained. This is Windows' own WebM source, so Bale never uses it: VP9 goes through the FFmpeg demuxer (see the claims below). |
| MP4 FLAC, MP4 Opus | `UnsupportedSubtype`: MP4's `fLaC`/`Opus` sample entries aren't mapped, though the FLAC/Opus decoders exist. Retest inside MKV with real files. |

### GPU decode (`caps gpu`, D3D11 video device, build 0.1.223)

Series X: feature level 11_0 (0xB000), 11 profiles. H.264 (VLD_NOFGT, multiview), MPEG-2,
VC-1 and MPEG-4 Part 2 simple at 1080p; HEVC Main and Main10 (P010) up to 8K; VP9 profile 0
and profile 2 10-bit (P010) up to 4K. **No AV1 profile**: the GPU path doesn't help AV1 on this
console. AV1 needs software decode (dav1d).

`caps gpu` also reports expanded-resource (game-mode) status, console model, DXGI adapter memory
and software flags, and D3D12 app-mode availability: default-adapter LUID matching, maximum feature
level/shader model, compute-queue creation, and explicit non-software adapter device creation.
This probes hardware access, not video decode support or a new playback route.
Results (Series X, Bale 0.1.257.0, app mode, 2026-11-07): `HasExpandedResources` = no (not game
mode). DXGI lists the hardware adapter `SraKmd_arden` (VendorId 0x1414, 512 MiB dedicated, ~2.6 GiB
shared) and the software Basic Render Driver. Default `D3D12CreateDevice` at FL 11_0 succeeds on
the **hardware** adapter (LUID matches DXGI 0, not WARP): max feature level 11_0, shader model 6.4,
compute queue created. Explicit creation on DXGI 0 while the default device is alive returns
0x887A0006 (`DXGI_ERROR_DEVICE_HUNG`); use the default adapter. So D3D12 compute is available to
Bale without game mode, which is the prerequisite for a GPU AV1 path (e.g. av1-xbox-one's compute
decoder). D3D11 still exposes no AV1 decoder profile.

D3D12 video decode (Bale 0.1.340.0, app mode, 2026-11-08): `ID3D12VideoDevice` is available on the
default device and reports 11 decode profiles. They are the same 11 profiles D3D11 lists (VC-1,
H.264 incl. multiview, MPEG-2, MPEG-4 Part 2, HEVC Main/Main10, VP9 profile 0/2). **No AV1 under
D3D12 either**, so fixed-function AV1 decode isn't hidden behind the newer API. Every per-size
`DECODE_SUPPORT` query reported no supported NV12/P010 size, even for HEVC, which D3D11 decodes up
to 8K. Bale 0.1.343.0 prints why: the first `DECODE_SUPPORT` query returns 0x887A0005
(`DXGI_ERROR_DEVICE_REMOVED`, SupportFlags 0), and every later query fails the same way. The video
query removes the D3D12 device, so D3D12 video decode is unusable in app mode, not merely missing AV1.
Keep that query out of anything that shares a device with playback. It doesn't change the AV1
conclusion, which rests on the profile list.

Still to test with real library files: TrueHD/DTS passthrough to a receiver.

The capability claims Bale sends the server must come from this kind of evidence, never from
guesses. For hardware video, the hardware decoder's own report is that evidence: at launch Bale
asks the D3D11 video device (`HardwareDecodeProbe`, the same walk `caps gpu` prints) for the
largest of 1080p, 4K and 8K each decoder profile accepts, and claims exactly that. Software
decode and audio still need measured playback. `playtest` (debug only) checks actual playback,
not just installed decoders.

**Decision: ship FFmpegInteropX as the production fallback.** By the project owner's rule,
software **video** decode is **AV1 and MPEG-4 Part 2**. `SoftwareDecodePolicy.VideoCodecs` is an explicit,
owner-maintained allowlist; nothing else may be added without them. Other unsupported video
goes to the server to transcode, never FFmpeg software or D3D11 video. The measured AV1 evidence is
8/10-bit, max 1920×1080, max 60 fps: 0.1.230 Fight Club (1080p23.976 10-bit, ~1.3 cores) and 0.1.439
SmackDown (1080p59.94 10-bit, 6.4 Mbps, zero-copy, 0 late frames over ~4.5 min, ~3 of 8 cores).
**4K AV1 is claimed through rav1g (owner, 2026-11-26).** With a usable rav1g.dll every build adds a separate
rav1g entry, Main 8/10-bit up to 3840×2160 at 60 fps and 40 000 kbps (the owner's soft ceiling: rav1g was tested to
4K60 on the console and plays reliably to about 40–60 Mbps; real content stays under 40), beside dav1d's measured
1080p60 entry; the server's platform-attested rates are absolute and it accepts a source that any one entry admits.
Without a usable library only dav1d's 1080p60 entry is claimed. See "rav1g" below. Audio may use FFmpeg software whenever the system path cannot handle it.

Current production capability claims (`ConsoleEvidence.ForHardware` over the decoder probe, plus runtime display detection, max audio channels **8**):

| Stream | Claims / engine | Bounds / limitations |
|---|---|---|
| H.264 / HEVC / VP9 video | Media Foundation, hardware | The largest size the console's decoder reports per codec, 60 fps, no bitrate limit. H.264 is 8-bit; HEVC is 8-bit if Main is present and 10-bit if Main10 is; VP9 is 8-bit for profile 0 and 10-bit for profile 2. Series X: H.264 1920×1080, HEVC 7680×4320 8/10-bit, VP9 3840×2160 8/10-bit. VP9 is claimed only when the decoder reports it. If the probe fails or finds nothing: H.264 and HEVC at 1920×1080, 60 fps, no bitrate limit, no VP9; a partial probe keeps its measured profiles and gives only the unmeasured H.264/HEVC depths that baseline |
| H.264 / HEVC / VP9 past the hardware decoder (phases A and B, 2026-11-24, owner) | FFmpeg ordinary software output, **non-hardware**, through the console stage where one applies (wrapper bale.80+); `software_video_decode_v1` opt-in | Bounded entries (`software_decode::FALLBACK_ENVELOPES`). At **1920×1080**, no bitrate bound: H.264 `high 10` 8/10-bit and HEVC `rext` 12-bit at **60 fps**; H.264 `high 4:2:2` / `high 4:4:4 predictive` 8/10-bit, HEVC `rext` 8/10/12-bit and VP9 `profile 1` / `profile 3` at **30 fps**. Phase B: 8-bit H.264 `constrained baseline`–`high` up to **3840×2160, 30 fps, 50 000 kbps**, claimed only where the stage takes software frames. The route takes a mount only when one of the attempt's software entries admits the delivered file, a file not known to be 4:2:0 stays at or under 30 fps, a needed stage takes software frames, and a frame above 1080p goes through the downscale unless the display fits it (`route.software_fallback`); otherwise `FfmpegSource` refuses and the replan withdraws the codec, so the server transcodes. HDR (PQ/HLG, 10/12-bit, any chroma) inside the envelopes is promised the console tone map. Console-measured at 1080p: 0.8–2.1 cores, 0 missed frames; 4K30 H.264 1.97–2.87 cores (before the stage). Phase B console checks pending (docs/software-decode.md) |
| VC-1 / MPEG-2 video | FFmpeg demuxer, Media Foundation system decoder | Only when the matching NV12 VLD profile reports a supported size; 8-bit, probed bounds. Series X: both report 1920×1080. Original files only; HLS and `ffmpeg off` withdraw these codecs. Software video decoding remains forbidden |
| AV1 video | rav1g (D3D12 compute, the fork's GPU provider) where rav1g.dll is usable, else dav1d CPU buffers/grain on D3D11; both **non-hardware**; `software_video_decode_v1` opt-in | Main 8/10-bit: dav1d **1920×1080, 60 fps**, no bitrate bound; with rav1g also **3840×2160, 60 fps, 40 000 kbps** (owner, 2026-11-26) |
| MPEG-4 Part 2 video | FFmpeg ordinary software output, **non-hardware**; `software_video_decode_v1` opt-in | Simple / Advanced Simple Profile, 8-bit, **1920×1080, 30 fps**; original_http, and since 2026-11-16 the progressive remux and HLS (FFmpeg reads both); no AV1 zero-copy/GPU-grain options |
| Everything else FFmpeg decodes (2026-11-17, owner, as AetherEngine; narrowed 2026-11-24) | FFmpeg ordinary software output | Software entry per codec bounded only at 60 fps (VP8, MPEG-1, MS-MPEG4 v1–3, WMV1–3, H.263, Theora, QuickTime RLE, MJPEG, ProRes, DNxHD); the hardware codecs have their hardware entries and, for H.264/HEVC/VP9, the bounded fallback above (VC-1/MPEG-2 none); original_http only for the new ones (packages keep their verified codecs); containers MOV/M4V/TS/M2TS/MTS/3GP/MPEG/VOB/OGG/WebM/FLV/ASF via FFmpeg's demuxer. Console verification pending |
| AVI container | FFmpeg demuxer on original_http | Never progressive/HLS; system video for hardware codecs, software for MPEG-4 Part 2 |
| System audio | `aac`, `ac3`, `eac3`, `mp3` | Uses system audio decoders, including on FFmpeg demux/software-video routes |
| FFmpeg fallback audio | `dts`, `dts_hd`, `truehd`, `flac`, `opus`, `vorbis`, `alac`, `mp2`, LPCM (`pcm` and each ffprobe spelling: `pcm_s16le/be`, `pcm_s24le/be`, `pcm_s32le/be`, `pcm_f32le/be`, `pcm_f64le/be`, `pcm_u8`, `pcm_bluray`, `pcm_dvd`) | Decode to PCM, not passthrough. silo-server matches audio claims to the stored ffprobe name exactly, so LPCM needs each spelling. LPCM/MP2 in MP4 take the FFmpeg route too (Windows' MP4 source is unverified with them); HLS never claims them (the server converts HLS audio outside AAC/AC-3/E-AC-3/MP3). Real-library console verification pending |
| Audio passthrough | None | Receiver verification pending |
| Display HDR | Runtime HDMI detection, HDR10 only | Exact evidence after a successful read; unknown/empty HDR on failure |
| HLS | Through FFmpeg (default since 2026-11-16): the original's video codecs except AV1 (H.264, HEVC, VP9, VC-1, MPEG-2, MPEG-4 Part 2); system audio | The Rust HLS reader feeds FFmpeg, like the progressive remux. Silo copies any other codec into fMP4 segments (Bale never asks for MPEG-TS). AV1 waits for the owner's GPU decoder. Windows' HLS (`hls-engine native`, a refused playlist, `ffmpeg off`) narrows the claim to H.264/HEVC. Console-verified on 0.1.554 (VP9 4K, MPEG-2 480p and MPEG-4 480p HLS remuxes; VC-1 HLS was transcoded by the server's bandwidth rule, so its HLS remux is unverified) |
| Progressive remux | `mp4` only; the original's video codecs (since 2026-11-16: also VP9, VC-1, MPEG-2, MPEG-4 Part 2, each console-verified on 0.1.554); AAC, AC-3, E-AC-3, MP3, FLAC, Opus, ALAC; `progressive_range_refusal_v1` | Forward-only fMP4 through FFmpeg's non-seekable input; every seek reanchors. TrueHD/DTS/PCM are converted to AAC by the server. Verified on the console (0.1.518), subtitles included |
| Subtitles | Own overlay: text sidecars (ASS/SSA, SubRip, WebVTT); PGS/DVD/DVB images from direct MKV; lossless PGS `.sup` windows on HLS/progressive | Original keeps `native_embedded` (`embedded_subtitles_v1`). Packaged deliveries claim `embedded_bitmap` for server-extracted PGS; DVD/DVB still require burn-in there. Since 9d58e0f (0.1.555) direct MKV PGS also draws from the track's `.sup` windows, not the demuxer: after a seek the demuxer starts at a video keyframe and missed a cue that began earlier (blank up to ~4 s, reproduced and fixed on the console). DVD/DVB stay on the demuxer |

`PlaybackRoutePolicy.Decide` selects the pipeline separately for every mount. `original_http`
uses FFmpeg for Matroska/AVI, AV1, MPEG-4 Part 2, VP9/VC-1/MPEG-2, or the **selected** fallback audio codec;
`server_remux_progressive` always uses FFmpeg's non-seekable input (see "Progressive remux"). AV1 and MPEG-4 set
`Video.VideoDecoderMode = ForceFFmpegSoftwareDecoder`; the other FFmpeg routes set
`ForceSystemDecoder`, except eligible HDR-to-SDR originals and DV7 base-layer playback: those
require `Automatic` and verify d3d11va, never a software fallback. The pinned
2.1.0 implementation can fall back even in ForceSystemDecoder for unsupported formats, so Bale
also validates all reported video decoder engines before mounting/reading frames.

**MPEG-4 Part 2 / AVI.** Enabled in production by owner approval. Series X FFmpeg software
measurements were 30 seconds each with 0 late frames: 512×384 at 0.06 cores, 720×480 at 0.08,
and 1920×1080 at 0.30. The claim stays at 30 fps because these measurements do not establish
60 fps playback. The measured Series/AVX2 software-device gate remains; neither AV1 nor MPEG-4 needs
D3D12 zero-copy registration. MPEG-4 uses FFmpegInteropX's ordinary software output, with no
`bale_zero_copy`, `bale_d3d11_upload` or AV1 grain keys. The Video decoder stats row reports
`FFmpeg software`. MP3 keeps the system audio switch and the same catalog-ordinal selection
and verification as MKV. This is client decoding of the unchanged original, so Silo calls it
direct play; it requires no server transcode. No debug switch is needed.
Console check (0.1.521, 2026-11-14): a library Xvid episode (AVI, 512×384 Advanced Simple
Profile, MP3 stereo) plays `original_http` on `FFmpeg Direct` with `FFmpeg software` video,
0 late frames and 0.06–0.08 cores. Seeks to 900, 100 and 1100 s landed within a second, as did
±skips, with no late frames and nothing in the error log; the picture is clean at 4:3.

The server's `capabilities_v3.go` retains full profile matching on software decode entries even
with `platform_attested` evidence: claim `simple profile` and `advanced simple profile`, matching
lowercased ffprobe names, not `asp`/`xvid`/`divx`. Its scanner preserves `avi` as the container.
`candidate_video_v3.go` prefers an original with eligible video/audio, selected-audio support and
both global/delivery container claims; AVI + MPEG-4 ASP + MP3 fits those gates. Missing or other
profiles, incomplete probe metadata, dimensions/bit depth/frame rate outside the claim, a quality
or bitrate cap requiring adaptation, or subtitles requiring burn-in can still prevent direct play.
Neither MPEG-4 nor AVI is claimed on progressive or HLS. `ffmpeg off` withdraws both; an FFmpeg
software failure withdraws the software codec claims and AVI on the existing single recovery
replan, requesting server transcode. Seeks retain the original claims.

**VC-1 / MPEG-2 verification (2026-11-11).** The Series X reports NV12 1080p for
`D3D11_DECODER_PROFILE_VC1_VLD` and `D3D11_DECODER_PROFILE_MPEG2_VLD`. Before enabling
the normal-player claims, three original MKVs were tested through FFmpegInteropX's forced system
decoder for 30 seconds each: A Charlie Brown Christmas (1080p23.976 VC-1 Advanced),
It's Christmastime Again, Charlie Brown (1080p23.976 VC-1 Advanced), and Bratz: Genie Magic
(720×480 MPEG-2 Main, catalog frame rate 30.303). Every probe reported `DecoderEngine=system`,
Playing, no buffering or decoder failures, and a media/wall-clock ratio of 0.997–0.998.
These probes validate the compressed WVC1/MPEG2 providers; they do not validate Windows' own
container sources or HLS. The installed build previously transcoded all three as unsupported
video.

On **0.1.462**, full-player playback of A Charlie Brown Christmas is `original_http`, VC-1 system
video and MP3 system audio; forward/back skips and a five-minute seek retain direct play. Bratz is
also `original_http`, MPEG-2 system video and AC3 system audio. Its English DVD subtitles reach
Bale's bitmap overlay at source stream 2, with a visible cue confirmed on the console and no
burn-in. Seeks to 240/300 seconds and back/forward skips retain this route; a paused seek to 60
seconds clears the old cue and leaves no stale image. The standalone probe's software MP3/AC3
audio choices therefore do not describe the production player, which enables the system switches.
It's Christmastime Again, Charlie Brown also direct plays its VC-1 through the system decoder,
with local FFmpeg FLAC audio decode. Forward/back skips and a five-minute seek retain direct play;
both VC-1 five-minute seeks landed within half a second of the target. All three films were
visually checked on the console, with no playback failures or recovery replans. These are bounded
playback/seek checks, not whole-film runs; system-decoder renderer-drop counts remain unavailable.

All builds, including production (`BaleDebugServer=false`), apply the wrapper-fork defaults from
`SoftwareDecodeTuning` to software AV1: `bale_decode_ahead_frames=16` and
`bale_film_grain_mode=3` (GPU grain on D3D11, owner 2026-11-27), without `bale_d3d11_upload` or `bale_zero_copy`.
Above 1080p, decode-ahead drops to 8 and BufferTime to 500 ms (see docs/gpu-film-grain.md section 8).
`bale_dav1d_max_frame_delay=6` is set only above 1080p (width > 1920 or height > 1080). Route
width/height follow the video codec's plan selection: original delivery uses `plan.Source`; other
deliveries use `plan.EffectiveRecipe`, falling back to `plan.Source` for each missing dimension.
Unknown size leaves delay unset. Hardware/system video routes set none of the three keys.
`bale_decode_thread_priority` remains unset in production; only the debug `prio` overrides below
can emit it. This is decode tuning, not new 4K capability evidence or a verified performance improvement.
All builds also set `MediaStreamSource.BufferTime` to **1000 ms for software video** (500 ms above
1080p, `Above1080pBufferMs`), using `SoftwareDecodeTuning.DefaultBufferMs`; FFmpeg system-video routes retain the wrapper's zero default.
A 3×3 interleaved console A/B on BvS 1080p AV1 found comparable CPU at 1000/2000 ms: averages
of 1.415/1.434 cores within a 1.31–1.56 run-to-run spread, with zero late frames for both.
Delivered-ahead was ~1.3/~2.3 s, not a renderer queue-depth measurement; start/seek buffering
was ~0.2–0.3/~0.5–0.7 s. The user prefers the 1 s default for less start/seek buffering;
these results do not establish a CPU improvement.

**Software AV1 path (owner decisions, 2026-11-19 and 2026-11-26; wrapper `2.1.0-bale.59`).**
The chain is **rav1g (D3D12; debug default since da3e045, release default since 2026-11-26) → the fork's in-open dav1d
fallback (max 1080p) → one dav1d remount after a rav1g failure at max 1080p → server transcode**.
Keep dav1d for older consoles; the existing measured Series/AVX2 software-device claim gate remains, for both decoders.
dav1d must work without D3D12: decode and grain run on the CPU by default, with MF CPU NV12 (8-bit) or P010 (10-bit) buffers.
Claims and the default dav1d configuration never call `ZeroCopyRuntime.Register()`. The claim is dav1d's 1080p60, plus
rav1g's 2160p60 at 40 Mbps where rav1g.dll is usable (see "rav1g"); debug `av1-decoder dav1d` and `av1-claim 1080` keep
1080p60 and log why once per attempt.

**GPU film grain: owner decision, 2026-11-27 (GPU grain only).** The dav1d path always applies AV1 film grain on the GPU.
`FfmpegSource.ApplySoftwareVideo` requests `bale_film_grain_mode=3` from wrapper `2.1.0-bale.60`: dav1d CPU output passes
through a private D3D11 staged upload and bale_gpu's D3D11 grain pass, without `bale_zero_copy`, `bale_d3d11_upload` or
D3D12. The EXPERIMENTAL row (*GPU film grain (AV1 fallback)*, device-wide, off by default, 2026-11-19) is removed: no
setting, no per-attempt capture, and the stored LocalSettings value is never read. This may help slower older consoles.
Console check (2026-11-26, Series X, 0.1.791, wrapper bale.84, 1080p60 10-bit SVT-AV1 film-grain clips, on the dav1d
path): 0 missed frames either way. Bale's Device Portal CPU was ≈12–14% and steady with GPU grain, against ≈30–53% and
bursty with CPU grain. The same paused frame differs GPU vs CPU by RMSE 0.73%, less than either differs from grain off
(1.24–1.32%), and the two look the same. A failed open-time probe keeps CPU grain for that stream
and logs `Bale film grain: mode=dav1d (reason, hr=..)`, while success logs
`Bale film grain: mode=gpu-d3d11`. Bale logs the final `player: dav1d grain request=...`
once per AV1 open, after debug overrides; that request does not establish which path the fork used.
Debug `grain=dav1d` still forces CPU grain and `grain=off` still exports only. The standalone probe's
software default is the same GPU grain.

`FfmpegSource.ApplySoftwareVideo` sends `bale_film_grain_mode=3` (`SoftwareDecodeTuning.FilmGrainMode`, owner
2026-11-27). The fork's mode 0 (dav1d CPU grain) is a debug override only (`grain=dav1d`). Bale no longer sends mode 2 or
`bale_d3d11_upload`: the debug `dav1d-path zerocopy` switch, `ZeroCopyRuntime` and `grain=gpu` were removed on
2026-11-27 (owner: no dav1d zero-copy route). bale_gpu's `bale_zc_*` exports and the D3D12 repack behind them were
removed the same day: the fork resolves those exports only on its zero-copy route, which Bale never takes. The
debug memprobe keeps the D3D12 helpers it needs (api 12).
On D3D11, `ffmpeg-tune grain=dav1d` selects mode 0 and `grain=off` sends
`bale_dav1d_export_film_grain=1`, which takes precedence: export only, no grain applied. CPU grain cost
can therefore be compared as dav1d minus off, on the console later. The standalone software probe
also uses D3D11 CPU output with GPU grain.

rav1g sets `bale_av1_fallback_max_height=1080` for every open.
When the GPU decoder declines a taller source at open, the fork logs
`Bale AV1: refusing video stream (GPU decoder declined, height N above the fallback limit M)` and
fails with `MF_E_UNSUPPORTED_FORMAT`. The create exception reaches `StartAttemptAsync`'s open catch
and `RecoverCoreAsync`, then the normal recovery (`PlaybackAttempt.AskForRecoveryAsync`). A failed active rav1g mount
remounts the same plan once on dav1d only at a known source height of at most 1080; taller or unknown
sources take the replan directly. Recovery filters the original start request (no debug capability
rebuild), withdrawing all software-video entries and delivery claims, including AV1 2160, so a failed
4K rav1g route asks for server transcode. HDMI, subtitle, start-budget and seek-watchdog failures keep
their existing recovery rules because they do not establish a decoder failure.

Earlier zero-copy/staging measurements below are history, not the default dav1d route.

`Audio.SystemDecoderAAC` and `Audio.SystemDecoderMP3` are enabled. Upstream FFmpegInteropX
**2.1.0 and master only have `SystemDecoderAAC` / `SystemDecoderMP3`**; there are no system
AC3/EAC3/PCM or encoded-passthrough switches. Wrapper patch 0021 (`2.1.0-bale.21`) adds
`bale_system_decoder_dolby`, which Bale sets on every FFmpeg mount. Bale follows the
[Dolby routing policy](playback/audio-switch.md#dolby-is-decoded-by-ffmpeg-unless-the-output-does-more-2026-12-22):
FFmpeg decodes AC-3/E-AC-3 on a plain output, Atmos files included. Windows handles Atmos files on an output
with a spatial format, and all Dolby for passthrough or unknown endpoints. Atmos output itself is unverified. TrueHD uses its separate decoder
and loses its objects.

**Direct MKV/WebM always uses the FFmpeg demuxer** with system video and audio decoders. Windows'
MKV source over-read the 1080p H.264 Shrek MKV (~385 MB burst at start, then ~2.2x the bitrate)
and blocked on the network: 60 s A/B at the same point, native 211 waits / 33.7 s / 359 MB versus
FFmpeg 5 waits / 1.15 s / 110 MB, and visibly smoother on the console. The likely trigger is sparse
SRT subtitle tracks. MP4 (faststart, no subtitles) measured the same on both routes (10 vs 6
startup-only waits, 80 vs 76 MB in 60 s), so MP4 first stayed on Windows' source.

**Every original reads through FFmpeg since 2026-11-16 (owner), MP4 included**, when FfmpegSource
can decode its video (system codecs, the software allowlist, or no video); anything else stays with
Windows' source, and debug `ffmpeg off` brings Windows' sources back. The same day **fast seek
went off** (`General.FastSeek = false`): upstream's fast seek jumps to the nearest keyframe, which
landed 4.5–10 s off and often late (resume at 900 started at 904.5 on the MP4 and 910.1 on an HEVC
MKV). (Since 2026-12-23 a resume may open on a keyframe again, but only on one 4 to 12 s before the place
where the viewer stopped: "How a play starts".) Console A/B on 0.1.557, same targets:

| | Windows' MP4 source | FFmpeg, fast seek | FFmpeg, normal seek (now) |
|---|---|---|---|
| 1080p H.264 MP4: seek to playing | 0.76–1.61 s | 0.55–0.76 s | 0.80–1.28 s |
| Landing | within 0.6 s | 4.5–8.3 s off | within 0.6 s |
| 1080p HEVC MKV: seek to playing | — | 0.57–0.64 s | 0.76–1.24 s |
| Landing | — | 2.9–10.1 s off | within 0.6 s |

Paused seeks with the normal seek show the same frame as Windows' MP4 source at the same target, and
on the 4K HEVC d3d11va + tone-map route the paused-seek frame matched the played-through frame, so
Media Foundation and d3d11va start presenting at the target. Stream waits on the MP4 were 10–31
through FFmpeg against 37–38 through Windows' source.

**Software video keeps fast seek.** dav1d's zero-copy path uploads every decoded frame, and with the
normal seek a forced 4K AV1 seek (debug `av1-claim 2160`) decoded from the keyframe into new 4K
textures until GPU memory ran out (`CreateTexture2D` 0x8007000E, MediaFailed, replan to the 1080p
H.264 version; twice on 0.1.558). 1080p AV1 seeked fine either way (normal 1.54–1.78 s, exact; fast
0.94–1.09 s, up to 6.8 s off), but the risk grows with GOP length, so AV1 and MPEG-4 Part 2 stay
on fast seek until the GPU decoder (rav1g) replaces dav1d or the wrapper drops pre-target frames
before upload.

**VP9 always uses the FFmpeg demuxer**, in any container, with the system (hardware) VP9 decoder.
FFmpegInteropX hands VP9 packets to Media Foundation undecoded, as it does H.264 and HEVC
(`ForceSystemDecoder`; never FFmpeg's D3D11 or software VP9). The server files `.webm` as `mkv`,
so there is no separate WebM container claim, and VP9 is never offered over HLS. Evidence so far:
the decoder probe lists VP9 profile 0 and profile 2 up to 4K, and the IMFMediaEngine suite played
a VP9 clip through the system decoder. Direct play of a real VP9 library file on this route is
still to be verified on the console. A failed open or decode replans to a server transcode with
the VP9 claim withdrawn.

**Original-file audio selection:** only `original_http` advertises
`client_selected_audio_track_v1`, matching Android's `PlaybackCapabilityDetector.kt` and Apple's
`ApplePlaybackV3Capabilities.swift`. `selected_tracks.audio.index` is an ordinal in the selected
file's catalog audio list, not a global stream index. FFmpegInteropX moves its preferred audio
stream first; Bale restores catalog order by sorting `AudioStreams[].StreamIndex`, requiring the
complete catalog and mounted inventories to agree. The native MP4 path requires a unique match
by language, codec, channels and embedded name; Windows track IDs are opaque. Ambiguous native
identities are refused rather than selected by a guessed position.

`SelectOriginalAudioTrack` uses the shared Core selector to set and read back
`MediaPlaybackItem.AudioTracks.SelectedIndex` after MediaOpened, **before Play** (AutoPlay stays
off). Missing, ambiguous, unsupported or unconfirmed audio uses the existing single
`failure_recovery` replan with `audio_track_selection_failed`, the source position and the same
selected track identity. Recovery disables original delivery for this attempt; an unsupported
decoder also withdraws that audio decode codec so the server can convert it. A second failure
shows the normal playback error. Selected-track `OpenFailed` is handled the same way. The claim
does not expand decode, channel or passthrough capabilities. A server progressive remux has only
its selected audio stream, so its local ordinal is zero. There is no in-player audio picker yet;
the selector can be reused when the planned transport overlay adds one.

**Debug override:** `bale-debug.sh ffmpeg policy` is the default production rule.
`bale-debug.sh ffmpeg off` never uses FFmpeg and withdraws AV1 software/audio fallback claims
before planning (including the software-video opt-in). Only `policy` and `off` are accepted; the
memory-only setting is captured at attempt creation so toggling during a request cannot mismatch
claims and engine. Backend, actual per-stream decoder engines, codecs and CPU cores remain in
Stats / `where`. The CLI's old `--claim-av1` is a compatibility no-op; its normal baseline now
contains only the measured, bounded AV1 claim. FFmpeg packages, activation and licenses ship
with or without `BaleDebugServer`; the CI package checker remains required.

**Debug FFmpeg input A/B experiment (`DEBUG_SERVER` only):**

```sh
scripts/bale-debug.sh ffmpeg-tune
scripts/bale-debug.sh ffmpeg-tune [readahead=on|off|default] [readsize=N|default] [prefetch=N|default] \
  [buffer=ms|default] [ahead=N|default] [delay=N|default] [prio=N|default] \
  [maxres=0|1|default] [dpb=N|default] [grain=dav1d|d3d11|off|on|default]
```

No arguments reads the current process-wide overrides (`GET /ffmpeg-tune`); arguments update them
atomically (`POST /ffmpeg-tune` with the same query keys). Keys may be supplied in any order, once
each. Omitted keys keep their previous overrides; `default` clears only that key, restoring its
release setting. Restarting the process clears all overrides. Settings are captured at playback-attempt
creation, retained through recovery/remounts, and applied only to the next real FFmpeg Direct player
attempt, not an already open player, Native Direct, HLS or the standalone probe. `ffmpeg policy|off`
remains independent.

- `grain=dav1d|d3d11` (software AV1 only) sends `bale_film_grain_mode=0|3`; `on` aliases dav1d. `grain=gpu` (mode 2,
  zero-copy only) was removed on 2026-11-27. `default` clears the override, keeping the dav1d path's GPU grain (mode 3)
  on D3D11. `grain=off` sends `bale_dav1d_export_film_grain=1`, independently overriding every mode:
  export only, no grain applied. The D3D11 CPU-grain A/B is `grain=dav1d` versus `grain=off` on the same
  authenticated library file. `grain=cpu` was removed with Bale's former CPU grain implementation;
  dav1d's own CPU grain is mode 0.
- Software AV1 defaults to D3D11 CPU output without upload/zero-copy keys. The debug `dav1d-path zerocopy` switch
  (`bale_d3d11_upload=6`, `bale_zero_copy=1`, D3D12 registration) was removed on 2026-11-27. The former `ffmpeg-tune
  upload=`, `uploadfault=`, `repack=` and `zerocopy=` knobs and upload variants 1–5 remain removed.
  To verify delivery, select `scripts/bale-debug.sh frame-delivery managed` before opening the player,
  then read **Sample memory** in the stats overlay, `where` or `scripts/bale-debug.sh stats`. It reports
  `GPU texture (42/42 checked)`, `CPU buffer (42/42 checked)` or `mixed: texture 10 · buffer 32` from
  the first video sample and every 24th sample, resetting on each MSS Starting event (including seeks).
  Native/off observers and no successful checks show `unavailable (use frame-delivery managed)`; these
  are checked samples, not all delivered frames or proof of hardware decoding.
- `readahead=on` enables FFmpegInteropX's native demux/packet read-ahead queue with **64 MiB /
  30 s** caps, rather than its larger 100 MB / 60 s defaults, to bound the extra Xbox memory use.
  These are the wrapper's queue thresholds, not a total-process memory ceiling. `off` explicitly
  disables it; `default` does not set any read-ahead property (native default: disabled).
- `readsize=N` sets `General.FileStreamReadSize`, in **bytes**, inclusively 16384–1048576.
  `default` leaves the native 16384-byte default alone.
- `prefetch=N` gives the film to Bale's older reader (`range_stream.rs`) with that depth, inclusively **2–16** aligned 1 MiB
  blocks, on every route of an original and for the stream opened early; that reader's own default was **2**. `default` is the
  release's reader: HuitzilAV's (`film_reader.rs`, docs/rust-port.md slice 7). The older one stays for one version, to
  compare the two.
- `buffer=ms` sets `MediaStreamSource.BufferTime`, inclusively **0–5000 ms**, with explicit overrides
  (including zero) winning on any FFmpeg route; `default` restores **1000 ms for software video** and
  leaves system-video routes untouched (wrapper default: zero). This is the release setting chosen
  from the console A/B results above; it can retain substantial decoded-frame memory and is independent
  of demux read-ahead.
- `ahead=N` writes decimal-string `FFmpegOptions["bale_decode_ahead_frames"]`, inclusively **0–64**
  decoded frames; **0 = off**. This is native decoded-frame lookahead, not the packet read-ahead queue.
- `delay=N` writes `FFmpegOptions["bale_dav1d_max_frame_delay"]`, inclusively **0–64** frames;
  **0 = dav1d default**. It applies only to the libdav1d decoder.
- `prio=N` writes `FFmpegOptions["bale_decode_thread_priority"]`, inclusively **0–2**:
  **0 = off**, **1 = THREAD_PRIORITY_ABOVE_NORMAL**, **2 = THREAD_PRIORITY_HIGHEST**. It boosts
  the decode-ahead worker and newly created libdav1d workers. The release default
  is **unset** (no key emitted, no boost); this is a debug-only experiment, not production tuning.
- The fork consumes these three options itself, never forwarding them to FFmpeg. Numeric values use
  strict invariant decimal parsing (no signs, spaces, fractions or exponents); invalid native values
  return `E_INVALIDARG`. On software video, explicit overrides win over release defaults, including
  `ahead=0` / `delay=0` / `prio=0`. `default` removes only that override, restoring ahead=16,
  the size-dependent delay setting or an unset priority key. Description text appends
  `ahead=N delay=N prio=N` only for explicit overrides. Hardware/system video ignores these
  three overrides; the input/read-ahead options remain available on all real FFmpeg routes.
- Production (`BaleDebugServer=false`) applies the release software-video defaults, never the
  memory-only debug overrides. The A/B facility does not change the production decoder allowlist
  or establish a verified performance improvement.

For an isolated comparison, close the current player, set the baseline, then open the same title:

```sh
scripts/bale-debug.sh ffmpeg-tune readahead=default readsize=default prefetch=default \
  buffer=default ahead=default delay=default prio=default
# After closing the baseline player, change only native read-ahead and reopen:
scripts/bale-debug.sh ffmpeg-tune readahead=on
# Optional, separate experiments (close/reopen after each change):
scripts/bale-debug.sh ffmpeg-tune readsize=65536
scripts/bale-debug.sh ffmpeg-tune prefetch=8
scripts/bale-debug.sh ffmpeg-tune ahead=8
scripts/bale-debug.sh ffmpeg-tune delay=1
scripts/bale-debug.sh ffmpeg-tune prio=1
```

The player logs the actual native read-ahead enable/size/duration, read size and stream prefetch
once per attempt, without media request details. The read-only stats panel (`I` / View) and `where`
share **Read-ahead**, **Stream reads** (bytes / which reader), **Film reader** (what lies ahead in memory, how much came over
HTTP/3, retries, reconnects) and **Stream waits** rows. Stream
waits count reads that find an unfinished demand or speculative block fetch and await it; they
exclude ready-cache hits, empty/EOF reads, the serialized-read lock and speculative work that no
read waits for. Total/max wall-clock milliseconds cover completed waits, including failed/canceled
reads and any fetch retries, counted once per read. Counts include an in-progress wait before its
duration is added, include opening/seeking (unlike late-frame counts), and reset with each mounted
stream. Non-range HTTP, HLS and absent streams show waits as unavailable, not measured zero.
The effective FFmpeg rows show unavailable on non-FFmpeg routes. Compare wait bursts with late
delivery; neither counter is evidence of renderer drops or decoder CPU saturation.

- Debug-only `bale-debug.sh frame-trace` prints totals and the last 300 software-video late deliveries,
  with previous-sample gap, delivered-ahead, stream-wait and GC deltas. Classes, in precedence order:
  `stream` (wait time increased), `gc` (pause delta ≥4 ms), `gap` (delivery gap >2× sample duration),
  `other`. These are correlations, not proven causes or renderer drops. `frame-trace reset` clears
  the trace/totals; starting and seeking also reset it, and seek samples are skipped.
- All builds hold `SustainedLowLatency` GC mode from playback start until page shutdown (including
  suspend/navigation); overlapping pages share leases, and the last release restores the pre-playback mode.
  Debug-only `bale-debug.sh gc` reports mode, `playback-lease=0|1`, pauses and the last collections,
  plus process-lifetime managed allocations (`allocated=... MiB`, approximate; compare deltas over equal intervals).
  `gc latency batch|interactive|sustained|default` changes the app-wide mode immediately, in memory only;
  `default` restores the helper's saved pre-playback mode even if the first `/gc` request is during playback.
- Debug-only `bale-debug.sh frame-delivery [native|managed|off]` (`GET /frame-delivery`,
  `POST /frame-delivery?mode=native|managed|off`) selects the regular player's software-video observer for
  the next playback attempt (native on both backends since 2026-11-23, managed on MediaPlayer only; see "Frame log"); no argument prints `frame-delivery=native|managed|off`. Native is the restart
  default (`on` is an alias): Rust observes/releases samples without managed wrappers or forced GC;
  a background C# thread samples GC/stream counters every 25 ms and drains ordered records every 250 ms
  into the existing delivery meter/trace. Counter lookup allows a 50 ms post-delivery sampling race;
  classifications remain concurrent evidence, not proven causes. The bounded native ring drops oldest
  on overflow; diagnostics then fail closed rather than silently lose seek markers or samples.
  Managed retains the old per-sample WinRT observer and forced gen-0 collections for A/B comparison.
  Off leaves late-frame, delivered-ahead and frame-trace diagnostics unavailable. The attempt logs
  `player: frame delivery observer=native|managed|off`; reopen the same title to change backends.
  The standalone FFmpeg probe remains managed. Console performance remains to be verified.
- Every route reads media through the Rust streams' own WinRT objects (`winrt_stream.rs`, slice 7 of
  docs/rust-port.md), which copy into the reader's native `IBuffer` without managed code. The C#
  streams, their adapters and the `stream-adapter` debug switch that selected them were removed
  2026-12-19.

The standalone `playtest-ffmpeg` URI probe is for public or independently fetchable media. A private
`play-plan --url-file` file protects the URL on disk, but does not convey Bale's profile/authentication
headers to FFmpeg. Use the real-player toggle for library files, under **Bale Test**.

Standalone syntax (independent of process-wide `ffmpeg-tune`):

```sh
scripts/bale-debug.sh playtest-ffmpeg <url|@file|suite> [seconds] [auto|software|system] \
  [threads=N] [10bit=on|off] [rate=R] [ahead=N] [delay=N] [prio=N] \
  [maxres=0|1|default] [dpb=N|default] [hdr=on|off|default] [grain=dav1d|d3d11|off|on|default]
```

Supply seconds/mode before tuning, then keys in any order, at most once each. Seconds are 1–60
(default 3), threads are 0–16 (0 = logical CPU count), 10bit is on/off, and rate is an invariant
0.5–2.0 (default 1). The fork keys have the same ranges as above; software-mode probes use the release
ahead=16 default and D3D11 CPU buffers with GPU grain (mode 3) when omitted. URI probes have no playback plan/dimensions before creation,
so delay remains unset unless explicitly overridden (use `delay=6` for a known above-1080p comparison).
Priority remains unset unless `prio=0..2` is supplied, with the same levels as above. These three
fork options affect only software video, including an auto-mode probe that selects software decoding;
hardware/system video ignores them. Auto/system modes retain wrapper defaults for omitted keys.
`hdr=on|off` forces the wrapper's `Video.HdrSupport` to Enabled/Disabled (omitted or `default` keeps
Automatic, which applies HDR colour info only when the HDMI mode is already BT.2020); the report adds
`HDR support:` and the video stream's `HasHdrMetadata` / `IsHdrActive`. Production never sets it.
`grain=off` sends `bale_dav1d_export_film_grain=1` (wrapper patch 0005, `2.1.0-bale.5`+; older wrappers
reject the key and the open fails): libdav1d skips film-grain synthesis and exports the parameters as
frame side data, so a grain-carrying AV1 clip can be timed with and without grain (`Film grain:` in the
report). `dav1d`/`on` explicitly send `bale_film_grain_mode=0` and `gpu` sends 2; `default`/omitted send no
grain override, so a software-mode probe keeps the release mode 3 (GPU grain) on D3D11. (Before wrapper 0020, `cpu` sent 1 and
the probe kept dav1d and CPU buffers unless `grain=gpu` opted it into upload variant 1.)
Console check on 0.1.291.0 (bale.5, 20 s `software`): the key is accepted and reported as exported.
The public Jellyfin AV1 clips carry no grain (`film_grain_params_present = 0` in the 1080p and 4K
sequence headers), so the 1080p 10 Mbps run is unchanged (ratio 0.992 / 1.87 cores with synthesis,
0.998 / 1.90 exported).

**GPU grain, stage 1 (wrapper patch 0006, `2.1.0-bale.6`; staging upload removed by 0020).** D3D11 texture delivery supports software
NV12/P010 output on the real-player route. **Upload variant 1 was then the default for software video
in all builds (variant 6 since 2026-11-09, see zero-copy direct write); `upload=off` is the debug escape hatch.** The existing
copy/sws output step writes directly into a three-texture STAGING ring, then CopyResource + Flush
uploads to pooled DEFAULT textures on the MSS renderer's multithread-protected device. Samples use
`CreateFromDirect3D11Surface`; Processed returns textures, and seek/size changes discard the old pool
without reusing MF-held surfaces. A device/texture/map/surface failure permanently falls back to CPU
buffers for the stream, including the failing frame. With `grain=default` this remains an upload-only
CPU/visual A/B using dav1d grain; patch 0009's Rust grain is opt-in. `grain=off` still removes grain,
independently. The owner's console
verification found all GPU textures, zero late frames, lower CPU and pixel-identical output;
CI only builds/checks this path.

**Early upload failure / patch 0007 (`2.1.0-bale.7`).** The owner's bale.6 console test of 1080p AV1
10-bit → P010 fails about **0.1 s** after open with **0x80070057 (`E_INVALIDARG`)** when upload is on;
upload off plays. Native and managed frame observers both reproduce it, and the wrapper's synchronous
CPU fallback does not trigger. This suggests asynchronous MF rejection of the delivered texture sample,
not a proven cause at that point. Patch 0007 exposed five DEFAULT texture flag variants (the hardware
path preserves DECODER bind flags; bale.6 used SHADER_RESOURCE only). Unsupported variants fall back
to CPU on allocation failure.

**Console findings / Processed lifetime fix (`2.1.0-bale.8`, patch 0008).** The owner's subsequent
bale.7 tests (patches 0006 + 0007, 1080p AV1 → P010) established:

- SHADER_RESOURCE only (bale.7 **1**, now **4**) and SHADER_RESOURCE + RESOURCE_MISC_SHARED (**5**)
  fail playback in MF with `E_INVALIDARG` after the first couple of samples.
- DECODER | SHADER_RESOURCE (**2**, bind `0x208`), DECODER (**3**, `0x200`) and
  RENDER_TARGET | SHADER_RESOURCE (bale.7 **4**, now **1**, `0x28`) are accepted as texture samples;
  playback stays **Direct play with zero late frames**.
- In every variant the uploader nevertheless disables itself after **1–2 samples**, logging
  `Bale D3D11 upload OnProcessed failed (hr=0x80000013)` followed by
  `upload disabled (hr=0x80000013); using CPU buffers`. `0x80000013` is **RO_E_CLOSED**:
  MF has already closed the sample's surface when Processed tries to read `sender.Direct3D11Surface()`.
  Continued Direct play is therefore not proof of sustained GPU delivery or recycling.

Patch 0008 stores the pooled texture, Processed event token and diagnostic timestamp with each sample
when the uploader issues it. OnProcessed looks up that record, removes tracking, detaches the handler
and returns the stored texture; it never reads the closed surface or timestamp. Unknown callbacks
(already flushed) are no-ops. Flush detaches handlers and drops stored/pool textures, never recycling
across seek/size generations; returns also drop textures whose full descriptor no longer matches.
Callback/detach exceptions are logged **once** without setting a failure flag or disabling upload;
real synchronous D3D/MF failures (including Map, CreateTexture2D, device removal and
CreateFromDirect3D11Surface) retain permanent CPU fallback. No decoder, staging or grain change.
Variant **1** is now RT|SRV, ready for patch 0009's opt-in GPU grain rendering into the uploaded texture.

The first-three diagnostics below remain. Additionally, once the uploader has issued **240 texture
samples** (including decoded lookahead, not just actual MSS handoffs), it logs one snapshot:
`Bale D3D11 upload steady: issued=N processed=M pooled=P`. N/M are uploader-lifetime totals, retained
across Flush; P is the current free pool size. Use that together with **Sample memory** to check sustained
texture delivery/recycling and bounded in-flight textures. Seek/size changes still need the owner's
console verification; no console or server was accessed for this default change.

Debug builds now forward **only** native messages starting exactly `Bale ` to Bale's log as `ffmpeg: …`
(trailing newlines trimmed), with Info enabled. Everything else is dropped before logging because
FFmpeg may include media URLs; production retains `SetLogProvider(null)`. Patch 0007 prefixes every
new diagnostic `Bale D3D11 upload`: acquired device flags/feature level/multithread protection,
declared output W×H/subtype, recreated pool W×H/DXGI format/bind/misc flags, first three actual MSS
sample handoffs (index/position/texture size), first three Processed callbacks, and failure HRESULTs.
CopyResource/Flush return void, so their failure diagnostic uses GetDeviceRemovedReason.

The upload device-manager handle is independent of hardware decoding: partial initialization failure,
device reset and source teardown close it; normal teardown first stops the decode-ahead worker.
No AVHWDeviceContext is created and the decoder remains FFmpeg software. `ID3D10Multithread`
protection is enabled and verified on the shared device/context, not restored on teardown because
MF shares that context. Only a tracked sample's Processed event returns its texture; seek/format
changes detach old handlers and discard pool references, leaving MF's surface references alive.
These are the implemented lifetime rules, not runtime proof: device reset, seek/format changes,
Processed timing, NV12/P010 presentation/colour parity and CPU cost still need console validation.

**Grain cost, measured (0.1.293.0, Series X, app mode).** A 1080p23.976 AV1 10-bit SDR library movie
(mkv, 6.6 Mbps average, Opus 5.1) whose sequence header has `film_grain_params_present = 1` and
`apply_grain = 1` on every frame, played in the real player (FFmpeg Direct, software AV1) as Bale Test
with `ffmpeg-tune grain=default|off`, alternating runs, CPU sampled every 2 s. Scenes were chosen from
a bitrate map built from the file's Matroska Cues (`bale-cli play-plan --save-range`): median 6.2 Mbps
per minute, heaviest minute 18.6 Mbps, peak 10 s window 75 Mbps.

| Scene (bitrate) | Grain applied | Grain exported | Difference |
|---|---|---|---|
| Opening 0:15–0:45 (12.1 Mbps), 3 pairs | 1.53 cores | 1.16 cores | −0.37 |
| Heaviest minute (18.6 Mbps), 3 pairs, 60 s each | 1.81 cores | 1.56 cores | −0.25 |
| 75 Mbps 10 s burst, 1 pair, 24 s | 1.56 cores | 1.28 cores | −0.28 |

Grain synthesis costs about **0.25–0.4 cores at 1080p** (roughly 15–25 % of decode CPU), and every run
played in real time either way. Late frames in the heaviest minute were the same with and without grain
(13–23 per 60 s), so grain does not cause the 1080p late-frame bursts. Synthesis cost scales with pixel
count, so at 4K it would be about 1–1.6 cores, worth moving to a GPU shader only once 4K AV1 decode
itself keeps up (it does not today; see the MediaEngine section).
The system-video hints below accept `default` as omitted; other one-shot probe keys do not. The response
reports threads/10-bit output, logical CPUs, requested/applied rate, applied fork-option values with
default/override labels, and decoded output subtype plus software frame-delivery
measurements when available. Ratio/verdict use wall time multiplied by applied rate. Probe and override
code is absent with `BaleDebugServer=false`; release software-video defaults remain.

Results (0.1.229–0.1.230, Series X, Bale Test):

| Test | Result |
|---|---|
| Native AOT | FFmpegInteropX activates and plays; no AOT warnings. |
| Headless probe without a render target | FFmpeg-decoded video stalls at 0 s; it needs a surface (composition or MediaPlayerElement). |
| Chromium AV1 clips (8 and 10-bit), `auto` | dav1d software decode, real time. H.264/HEVC/VP9 go to FFmpeg's D3D11 decoder. |
| Fight Club, AV1 Main 10-bit 1080p + EAC3 5.1 MKV, `software` | **Direct play**, real time (30.1 s per 30 s), about **1.3 CPU cores**, picture correct. |
| Avatar: Fire and Ash, HEVC Main10 1080p + EAC3 7.1 MKV, `auto` | Direct play, real time, FFmpeg D3D11 video, 0.1–0.2 cores. |

These results used the earlier debug-only forced modes; they are evidence, not production route
choices. The standalone `playtest-ffmpeg` probe may still use `auto|software|system` for experiments;
those modes are not available to the real player.

The server only accepts a software `video_decode` entry when the client sends
`software_video_decode_v1` (silo-server `capabilities_v3.go` `videoEligibleV3`); Bale sends it
when the bounded AV1 entry exists. Both FFmpeg Create/open failures and MediaFailed use the
existing **single** failure-recovery replan. The request withdraws the triggering AV1 codec/decode
entry and software-video opt-in, and/or the failed selected fallback audio codec, from global and
per-delivery claims. It classifies the failure as `decoder_failure` with an explicit
`FFmpegInteropX failed; server transcode required` reason and only a safe HRESULT diagnostic.
The server then transcodes video and/or converts audio instead of retrying the failing local decoder.
The source clock, selected tracks and attempt identities are preserved; a failed recovery still
shows the normal error notice/Retry. Core tests cover policy, bounded claims, track mapping,
withdrawal and serialization. The production integration still needs the owner's console checks.

### Native FFmpeg / dav1d build

Bale uses `FFmpegInteropX.UWP.Lib` **2.1.0-bale.9** with the custom x64 native package
`FFmpegInteropX.UWP.FFmpeg` **8.1.2-bale.dav1d.1.5.4** (now **.p1**, which adds the
`scripts/ffmpeg-native-patches` set; see "Zero-copy design"). The public 8.1.2 x64 `avcodec-62.dll`
embeds dav1d **1.0.0-0-g99172b1** (March 2022); upgrading the wrapper cannot update that static
library. This rebuild is an A/B candidate for occasional AV1 stutter/2–4-core CPU spikes, **not a
confirmed stutter fix**. The reported stutter has no supplied title or timestamp; the earlier
Fight Club validation above must not be mistaken for that scene. HUD CPU measures the whole
process, not dav1d alone. `Video.MaxDecoderThreads` remains upstream's default zero (available
logical CPUs); this change does not tune threads, broaden the software-video allowlist or raise bounds.
Console performance verification remains the owner's task.

[Native build 42001326165](https://github.com/getbale/bale-for-silo/actions/runs/42001326165)
published the release below. Its actual x64 `avcodec-62.dll` embeds **1.5.4-0-g54706fc6**;
`scripts/ffmpeg-native.json` records the independently verified package SHA256 and NuGet content
hash (obtained with NuGet's hash API, not inferred from a signed package's archive SHA512).

**Provenance:** the immutable baseline is upstream `v2.1.0`, commit
`88428c66e106852338b48554a4a00c9e48da588f`. Its FFmpeg gitlink is
`38b88335f99e76ed89ff3c93f877fdefce736c13`, matching the public native 8.1.2 nuspec. All its
submodule pins also match the wrapper package's recorded source commit
`841fc8e79346a235906f1dbd45be53034b2e2f52`; the two later release-tag changes fix parallel wrapper
builds and clean the FFmpeg intermediate directory, not dependency pins/configure flags. The
native nuspec records FFmpeg's commit, **not the outer build-repository commit**, so this establishes
the release source baseline, not the original packaging machine or a byte-identical rebuild.

Only `Libs/dav1d` moves: `99172b11470776177939c3d2bc366fe8d904eab7` → tag **1.5.4**, commit
`54706fc6bc0cdecab7e9593974a4039cc038fca7`. The workflow checks every other submodule against the
selected ref and leaves upstream `Build-FFmpeg.ps1`, dependency build scripts, compiler/SDK defaults
and `FFmpegConfig.sh` unchanged. Explicit defaults are UWP/x64/Release/shared, GPL/version3 off,
encoders/devices/programs off. **No x264/x265 or GPL/nonfree components are built or linked.**
Transport uses official GitHub mirrors for FFmpeg/dav1d/x264 without changing their pins. Packaging
alone removes x86/ARM64 globs from a copy of the upstream nuspec and adds `SOURCES.txt`; the wrapper
and its native activation registration are unchanged.

**Current pin (2026-11-25): FFmpeg 9.1.** Upstream's NuGet stops at 8.1.2 (stable) and 9.0.2-pre01, so Bale builds
`9.1.0-bale.dav1d.1.5.5` itself: release `native-ffmpeg-9.1-dav1d-1.5.5` (run 45617806207; NuGet normalizes 9.1 to 9.1.0,
the tag keeps 9.1), FFmpegInteropX `a660038`, stock FFmpeg n9.1 `74e43935` (`ffmpeg_version=9.1`, `patch_revision=none`:
no source patches, so patch p1's caller-supplied picture memory and with it the debug dav1d zero-copy key are gone),
dav1d 1.5.5 `6c7bee68` (1.5.4 no longer compiles with current MSVC, C7780). DLL majors: avcodec/avformat/avdevice-63,
avfilter-12, avutil-61, swresample-7, swscale-10. FFmpeg detects and builds its D3D12 decoders (d3d12va) by itself; the
wrapper decodes through d3d11va, and bale.82's opt-in `bale_d3d12va_probe` (debug `ffmpeg-tune d3d12probe=on`) only logs
whether D3D12 video decode supports each stream. The workflow caches NASM and Perl (`upstream/Tools`) between runs. A
build takes about 25–35 minutes, which is why it ships as a pinned package.

**Rebuild / integrate:**

1. Run `gh workflow run ffmpeg-native.yml --ref main` (and watch its run with
   `gh run watch <run-id> --exit-status`). Optional `-f upstream_repository=owner/repository`,
   `-f upstream_ref=<ref>` and `-f dav1d_tag=1.5.4` inputs permit a later Bale fork without editing
   the workflow. Defaults are upstream plus the immutable release commit above and dav1d 1.5.4.
2. The workflow uses the upstream build entrypoint, asserts disabled GPL/version3/nonfree/x264/x265
   in generated configuration and checks the built DLLs. Its release includes the x64 NuGet,
   `.sha256`, exact `SOURCES.txt`, configure log and corresponding `ffmpeg-native-sources.tar.gz`.
   The source archive retains all built dependencies but excludes downloaded tools/build outputs,
   Git credentials and unused GPL encoder sources.
3. Release `native-ffmpeg-8.1.2-dav1d-1.5.4` and its assets are **immutable**. A rebuild retains
   Actions artifacts but refuses to replace an existing release. A genuinely new published build
   needs a new package version/release tag before its reviewed hash can replace the pin.
4. `scripts/ffmpeg-native.json` pins the asset's SHA256. Windows CI downloads it into an isolated
   staging directory, verifies the hash, then populates `.cache/ffmpeg-native` before restore.
   The same script verifies/restores the wrapper fork using its separate pin (below). `NuGet.Config`
   maps both fork IDs only to that feed; the project requires exact versions. The downloader clears
   both cached extractions so restore uses the verified assets, including after a broad CI cache hit.
   For a local Windows build, run `pwsh -File scripts/restore-ffmpeg-native.ps1` first.
5. Update the project reference and both native entries in `src/Bale.Xbox/packages.lock.json`
   together with a reviewed package/hash change. Keep the wrapper on its pinned `2.1.0-bale.N`
   fork without changing the upstream 2.1.0 ABI. Run Core tests and watch debug **and** production
   MSIX CI. The package checker
   reads the actual MSIX `avcodec-63.dll` and rejects anything without dav1d **1.5.5**; update its
   expected version/tests deliberately for a later dav1d upgrade. Licenses and provenance ship in
   both configurations.

### Native FFmpegInteropX wrapper fork

Bale requires exactly `[2.1.0-bale.29]` of `FFmpegInteropX.UWP.Lib`, from the fork's immutable
release [`wrapper-ffmpeginteropx-2.1.0-bale.29`](https://github.com/getbale/bale-ffmpeginteropx/releases/tag/wrapper-ffmpeginteropx-2.1.0-bale.29).
The reviewed source commit, package SHA256 and NuGet content hash are in
`scripts/ffmpeginteropx-wrapper.json`; the package and lock file already pin this release.
The release archive's `Source/bale_tonemap.h` matches Bale's ABI 1 header apart from line endings.
Version .25 adds the GPU tone-map stage for d3d11va 10-bit PQ streams (`bale_tonemap=0/1/2`),
retaining .24's HDR side-data fixes. Self-test mismatch stops the stream with `0x8004BA01`.
Version .26 adds opt-in compressed system-decoder colour/HDR metadata propagation
(`bale_compressed_color_info=0/1`); .28/.29 extend tone-map eligibility to BT.2020 SDR and HLG.
Production now sets `bale_tonemap=1` for eligible HDR originals on SDR; see "Console tone mapping
by default" below. Debug `tonemap=off|hable` and decoder overrides still win.
Bale no longer carries or applies wrapper patches or builds/releases wrapper packages. Changes go
as commits to [getbale/bale-ffmpeginteropx](https://github.com/getbale/bale-ffmpeginteropx); its
[`bale/README.md`](https://github.com/getbale/bale-ffmpeginteropx/blob/main/bale/README.md) is the
build/release procedure. The fork's CI forbids IDL/project changes and compares built/original winmd
public type names. Native FFmpeg and its build/release workflow remain in Bale unchanged.

The release repository, source commit, tag, SHA256 and NuGet content hash are pinned in
`scripts/ffmpeginteropx-wrapper.json`; both framework/RID lock entries agree. `restore-ffmpeg-native.ps1` downloads it into isolated staging, verifies before moving
it to `.cache/ffmpeg-native`, and clears its cached extraction. Source mapping allows the wrapper
only from that verified feed, never nuget.org. `Licenses/FFmpegInteropX/SOURCES.txt` ships in debug
and production MSIX files next to the license texts. The package checker compares the actual MSIX
`FFmpegInteropX.dll` with `runtimes/win-x64/native/FFmpegInteropX.dll` in the hash-pinned nupkg, and
checks that the shipped wrapper provenance is identical too. Activation/factory and dav1d/license
checks remain enabled in both configurations.

**Historical patch-series era (through `2.1.0-bale.22`).** The following build and playback
notes describe the former Bale-owned wrapper pipeline; the patch numbers now refer to commits
in the fork. Release `2.1.0-bale.9` was built from Bale commit `0b9a460220dfc35c7097f5c632b5cd97b51532b0`
by successful [wrapper run 42513374008](https://github.com/getbale/bale-for-silo/actions/runs/42513374008).
Independent verification matched all six release assets' GitHub SHA256 digests, all nine ordered patch
hashes in `SOURCES.txt`, the original/native package pins, all 130 tracked `Source/` and `Build/` files
in the corresponding-source archive, and the nine unchanged original-package entries (including the
original winmd, managed projection and x86/ARM64 binaries). The 1,344 additional archive source files
are confined to C++/WinRT's `Source/Generated Files/` output. The built/original public type-name check
reports 29 identical types. The NuGet content hash in the pin/lock entries was obtained with NuGet's
`PackageArchiveReader.GetContentHash` API, not inferred from the archive SHA512.
The corresponding-source archive SHA256 is
`9b4682596c14c33bdcee78b6ded2a0ebb2283581f898f4f7622ea80ab4a06cf0`.

The former manual `ffmpeginteropx-wrapper.yml` workflow built only the **Release_UWP x64** native
wrapper. That workflow and its patch series have been removed from Bale. The fork now owns the
build; producing a release there does not automatically update Bale's app pin.

**Step 4 (`2.1.0-bale.9`, patch 0009; CPU grain removed by 0020):** this release adds opt-in Rust CPU/GPU grain
without changing the default from dav1d. Selection precedes `avcodec_open2`; compatible software
libdav1d NV12/P010 output and the complete grain ABI are required, and GPU additionally needs upload
variant 1. The 0005 export-only switch retains precedence. Grain modifies only Bale-owned output,
with permanent CPU fallback after GPU failure, and scaled output is shown ungrained. App CI now
checks all six grain exports in the actual packaged `bale_gpu.dll`. See `docs/gpu-film-grain.md`,
section 6, for the mapper, output paths, failure handling and serialized-owner teardown contract.
Console playback parity, CPU/late-frame A/B and memory checks remain pending; include CPU mode with
upload on, whose grain reads mapped CPU_ACCESS_WRITE staging that may be write-combined.

The former build pin in `scripts/ffmpeginteropx-wrapper.json` recorded upstream commit
`88428c66e106852338b48554a4a00c9e48da588f` and the original nuget.org 2.1.0 package SHA256
`927f23e66688b6c86659121fd20c12c44507581b3b00de5437274741bb506881`. The source checkout omitted
submodules. Native FFmpeg came only from the hash-pinned `restore-ffmpeg-native.ps1 -NativeOnly`;
upstream's `8.1.2-pre01` packages were never restored. Only the vcxproj's three build-tool packages
were restored from nuget.org. Native MSBuild used `Release_UWP`, `x64`, toolset `v145`, SDK
`10.0.26100.0`, minimum `10.0.17763.0` and `LibraryVersionNumber=2.1.0.0`. The pipeline bypassed
upstream's full build/restore entrypoint, retaining the managed projection and overriding the
native FFmpeg package version. These build pins and responsibilities now live in the fork.

The former `0001-decode-ahead-threaded-sws.patch` introduced opt-in decoded-frame lookahead,
threaded swscale and libdav1d max-frame-delay. `0002-decode-thread-priority.patch` added optional
priority boosts for decode-ahead, libdav1d and swscale workers. Patch 0020 removed threaded swscale
and now rejects `bale_sws_threads`; the three remaining decimal-string `bale_*` keys are documented
above, and production never sets the priority key. The old pipeline applied patches with
`git apply --index` in ordinal order, allowing only `Source/` `.cpp`/`.h` changes. The fork builds
those changes directly as commits, with its source guard protecting IDL/project files. The built
winmd's public type-name set must still match the original. This is a minimum metadata guard,
not a complete member/ABI comparison.

`0003-decoder-max-resolution.patch` prepares opt-in system/passthrough-video hints
`bale_decoder_use_max_resolution` (0/1) and `bale_decoder_max_dpb_count` (0–16; 0 leaves attributes
unset), never applied to FFmpeg-decoded output. Debug-only `maxres=0|1|default` / `dpb=N|default`
controls in `ffmpeg-tune` and `playtest-ffmpeg` both default to unset, leaving production unchanged.
It first shipped in `2.1.0-bale.3`.
Microsoft's Xbox recommendation (`maxres=1 dpb=3`) was A/B'd on 0.1.269.0 (Series X, app mode) with
20 s `playtest-ffmpeg ... system` probes of the public Jellyfin HEVC 10-bit clips. 1080p 10 Mbps:
every run played at real time (ratio 0.994–0.998) either way, and the hints raised peak commit by
~450 MiB. 4K 60 Mbps: ratios were 0.735/0.785/0.79/0.733 unset and 0.781/0.996/0.994/0.78 with the
hints, which is within network/start-up noise; peak commit was again higher with them. No measured
benefit, so the keys stay unset (not a release default). Revisit only for mid-stream resolution
changes, which these clips do not exercise.

`0004-mf-video-color-attributes.patch` backports upstream PR #482 (fix for upstream issue #481)
unchanged; the resulting `CreateStreamDescriptor` is identical to upstream `master`. It changes only
the media type of **FFmpeg-decoded** video (`UncompressedVideoSampleProvider`, including the FFmpeg
D3D11 path that inherits it); compressed/passthrough streams decoded by the system decoder are
untouched, since that decoder reports colour from the bitstream itself. Changes: `MF_MT_YUV_MATRIX`
is now set from `color_space` (BT.709, BT.601, SMPTE 240M, FCC, YCgCo, SMPTE 2085, BT.2020 NCL
10/12-bit, BT.2020 CL/chroma-derived, ICtCp); before, it was never set, leaving Media Foundation to
pick a default (typically from resolution), which is wrong for BT.2020 software-decoded AV1.
`MF_MT_TRANSFER_FUNCTION` maps BT.709/SMPTE 170M to `MFVideoTransFunc_709` (was gamma 2.2) and adds
sRGB, BT.1361 ECG, SMPTE 428 and BT.2020 constant luminance. `MF_MT_VIDEO_PRIMARIES` adds EBU 3213,
SMPTE 428 (XYZ) and SMPTE 431/432 (DCI-P3) and no longer maps reserved values. The existing HDR gate
is kept (HDR primaries/transfer and mastering/CLL metadata still need `applyHdrColorInfo`); the matrix
is set unconditionally. Nominal range and per-sample chroma siting are unchanged. The patch is
always on (no `bale_*` key) and first shipped in `2.1.0-bale.4`. Console check on 0.1.278.0 (`playtest-ffmpeg ... software`,
`Output colour:` line): the Jellyfin 1080p AV1 10-bit SDR clip (tagged bt709 matrix/primaries, transfer
unknown) reports `matrix=1(BT709) transfer=unset primaries=2(BT709) range=2(limited)`; the 1080p AV1
HDR10 clip (bt2020nc, smpte2084, bt2020) reports `matrix=4(BT2020_10)` with transfer/primaries unset,
because Bale leaves `Video.HdrSupport` at Automatic and the wrapper only applies HDR colour info when
the HDMI mode is already BT.2020 at creation (`UwpCheckUseHdr`). On an HDR TV the player switches HDMI
before mounting, so PQ/BT.2020 should then be set; that path is unverified (no HDR display here).
On 0.1.280.0 the same HDR10 clip with `hdr=on` reports `matrix=4(BT2020_10) transfer=15(2084/PQ)
primaries=9(BT2020)` and `IsHdrActive=True`; `hdr=off` and the default report transfer/primaries unset
and `IsHdrActive=False`. So the PQ/BT.2020 tags depend only on HdrSupport resolving to on, not on 0004.

**Software AV1 tuning A/B (0.1.274.0, 20 s `playtest-ffmpeg ... software`, two interleaved reps).**
1080p AV1 10-bit 10 Mbps 60 fps plays at real time (0.997–0.998) in every configuration: release
defaults (ahead=16, sws=4, priority unset) 1.91–1.98 cores, `ahead=0` 1.81–1.84, `prio=1` 1.91–1.96,
`prio=2` 1.98–2.01. `sws=1` vs `sws=4`: 1.72/1.85 vs 1.91/1.97 cores. 4K AV1 10-bit 40 Mbps stays
decode-bound at 0.53–0.58 (5.8–6.8 cores) whatever the setting; `sws=4` vs `sws=1` was 0.55–0.59 vs
0.48–0.54 in a separate run. Thread priority shows no benefit and stays unset. Decode-ahead costs
~0.1 core on these steady clips, which cannot show its jitter-absorbing purpose; it stays at 16 pending
real-library checks. A burst of ~150–170 late frames appeared in about half the 1080p runs regardless
of setting (also with sws=1).

**1080p late-frame bursts are a probe startup artifact (0.1.350.0, 2026-11-09).** 5 s probes show the
same ~146–149 late frames in 3 of 8 runs, so the whole burst falls in the first ~2.5 s. Burst runs
reach a minimum delivered-ahead of 0 s; clean runs keep ≥0.04–0.09 s. `ahead=48` still burst (1 of 5
vs 3 of 5 at 16) and left the median delivered-ahead unchanged (~0.096 s): MF's own pull sets that
horizon, not the decode-ahead queue. The probe leaves `MediaStreamSource.BufferTime` at the wrapper's
0, while the player sets 1000 ms at 1080p. Seven real-player starts of a 1080p AV1 library movie as
Bale Test had 0 late frames (`frame-trace` late=0) with ~1.3 s delivered ahead. Decode-ahead stays 16.

**In-loop filter cost on a real 4K title (desktop, 2026-11-09).** dav1d 1.5.4 with asm,
`--inloopfilters`, 90 s heavy stretch of a 3840x2076 10-bit library movie (~16 Mbps, film grain
applied by the CLI), i7-10610U, interleaved:

| Threads | all | no CDEF | no restoration | deblock only | none |
|---|---|---|---|---|---|
| 4 (2 reps) | 24.2 fps | 25.9 | 25.6 | 27.1 | 28.7 |
| 1 | 12.0 fps | 13.1 | 13.4 | — | — |

CDEF is ~6–9 % and loop restoration ~5–11 % of decode time here (the Jellyfin/SVT clips: CDEF 12–32 %,
restoration ~0). Moving CDEF/LR to the GPU would therefore gain at most ~11–20 % on real content, and
CDEF output is a reference for later frames, which conflicts with dav1d's frame threading.

**Per-thread CPU at 4K on the console (0.1.354.0, 2026-11-09).** Real player, same title resumed at
~10 min, software AV1 (`av1-claim 2160`), app mode, `bale-debug.sh threads 20` three times:

| Group (thread start module) | Threads | Cores |
|---|---|---|
| `ucrtbase.dll` (dav1d workers; the names don't reach `GetThreadDescription`) | 9 | 6.22–6.35 |
| `avutil-60.dll` (FFmpeg slice thread pool, likely swscale) | 3 | 0.56–0.64 |
| `ntdll.dll` (thread pool: MF, audio, I/O) | ~60 | 0.23–0.27 |
| UI thread (`ApplicationView ASTA`) | 1 | 0.11–0.15 |
| process total | ~85 | 7.26–7.37 of 8 |

dav1d is ~86 % of the process. Everything else is ~1 core, and ~0.6 of it is the avutil pool.
The process nearly fills all 8 logical CPUs. The session buffered 30 times (2.7 s) with 0 late frames.

The avutil pool is swscale: production runs `sws=4` (caller plus 3 workers). With `ffmpeg-tune repack=on`
(resumed at ~11 min, 2 × 20 s) it disappears. dav1d's group then rises to 6.4–6.9 cores, and the process
stays at 6.9–7.3, so dav1d absorbs the freed CPU. Buffering was 41 times (4.8 s) in a different scene,
so the two runs aren't comparable. The earlier controlled A/B (gpu-film-grain.md section 8) showed the GPU
repack stalls more. Freeing this ~0.6 core needs the repack's GPU work off the decode thread's
immediate-context lock first.

**Repack A/B, interleaved (0.1.354.0, 2026-11-09; debug repack removed by 0020).** Start Over, 120 s, 3 runs each, alternating:

| Path | Buffering at 120 s | Position reached | Process CPU (80–100 s) | dav1d + decode-ahead group |
|---|---|---|---|---|
| swscale (production) | 32–35 times, 4.6–5.5 s | ~113 s | 6.98–7.05 cores | 6.00–6.06 |
| GPU repack | 68–75 times, 10.3–11.0 s | ~107 s | 6.64–6.82 cores | 6.20–6.39 |

The repack doubles the stalls again and the process uses ~0.25 cores *less*, so something waits
instead of working. Single-threaded swscale (`sws=1`) did not hurt earlier, so the single-threaded
planar copy alone is an unlikely cause. The suspects are the extra GPU work (staging copy, two
repack draws, grain from a scratch copy) submitted under the multithread lock, and `Map` waits on the
three-texture staging ring. The `ucrtbase.dll` group includes the decode-ahead thread (std::thread),
so the per-thread tool cannot separate it from dav1d.

**Stage timing (wrapper `2.1.0-bale.13`, patch 0013, log-only).** Averages per 240 frames on the
decode-ahead thread at 4K: GPU repack and grain ~1 ms (~0.35 ms without grain), `Map` ~1–2 ms, `Flush`
~1 ms, sample creation ~0.2 ms. The lock and the GPU are not the cause. The repack's single-threaded
copy of dav1d's planes into the staging texture took **23–40 ms per frame**, against 9–17 ms for
4-thread swscale, and dav1d sat idle waiting for it.

| Title, wrapper | Repack on | Repack off (swscale) |
|---|---|---|
| Brawl (grain), bale.13 | 71–76 times, ~10.7 s | 31 times, 5.2–5.7 s |
| Shrek 4K AV1 (no grain), bale.13 | 46 / 66 times, 6.7 / 10.1 s | 10 / 8 times, 1.8 / 1.3 s |
| Brawl, bale.14 (sliced copy) | 48 times, 8.0–9.4 s | 30–31 times, 5.2–5.3 s |
| Shrek, bale.14 (sliced copy) | 13 times, 2.2–2.7 s | 8–9 times, 1.5–2.4 s |

**Sliced copy (`2.1.0-bale.14`, patch 0014).** The planar copy is split by rows over `SwsThreads`
(caller plus workers, same priority as swscale). The copy drops to 11–16 ms, the same as swscale, and
stalls fall by a third (Brawl) to three quarters (Shrek). Repack is still slightly behind and saves no
total CPU (process 7.6–7.7 cores on against 7.45–7.5 off on Shrek). The conversion was never the real
cost: writing ~24 MB per 4K frame into the staging texture runs at only ~2 GB/s with 4 threads, either
because staging memory is write-combined or because dav1d competes for memory bandwidth. Repack stays
a debug knob.

**Upload probe (`bale-debug.sh upload-probe`, since removed; 0.1.364.0, Series X ("arden" GPU), 4K R16 frame = 24.9 MB).**
The memory type is not the problem; the console's state while the player is open is.

| ms per 4K frame (4 threads unless noted) | Idle (detail page) | Player open: 1080p H.264 HW, playing or paused | 4K AV1 paused |
|---|---|---|---|
| ALU chain 1T / 4T | 22.7 / 22.9 | 28.6 / 29.2 | 28.8 / 29.5 |
| L2-resident copy 1T | 0.45 (55 GB/s) | 0.57 (44 GB/s) | 0.56 |
| RAM copy 1T / 4T | 3.3 / 2.1 | 18–19.5 / 8.1–8.9 | 14.9 / 7.8 |
| Staging write (production) | 2.05 | 8.3 | — |
| Staging write, streaming stores | 1.44 | 5.6 | — |
| UpdateSubresource / DYNAMIC discard | 1.9 / 2.2 | 9.0 / 9.1 | — |

- Idle, every upload method runs at RAM speed (~12 GB/s, streaming stores ~17 GB/s), and reads from
  staging run at 12–16 GB/s, so staging memory is cached, not write-combined.
- About 10 s after the last controller or keyboard input, the console drops into a slow state: CPU
  work is ~25% slower (clock) and DRAM copies 4–6x slower. Any input restores full speed at once, and
  it falls back 10–12 s later (two runs, 1 s resolution). A key the UI ignores (F24 or Shift through
  `InputInjector`) is enough. The state is console-wide: it shows on any page, after a full app
  restart, with or without playback. An earlier reading tied it to the player page only because
  probes there ran after a quiet stretch and leaving the player meant pressing Back.
- During real playback nobody touches the controller, so a whole film runs in the slow state. The
  ~2 GB/s fill is this bandwidth limit, which also caps dav1d itself. Faster converters (libyuv
  instead of swscale) cannot help; fewer bytes moved can: streaming stores (~1.5x) or not copying.
- A/B on Shrek 4K AV1 (0.1.364.0, Start Over, 120 s, swscale, interleaved 3+3), no input versus an
  injected Shift every 5 s. Shift leaves the screen unchanged. F24 must not be used: the Xbox shell
  opens the Guide's Capture panel on it.

  | | Buffering | CPU |
  | --- | --- | --- |
  | no input | 9 times, 1.4–2.2 s | 6.1–6.8 cores |
  | Shift every 5 s | 1 time (start), 0.1 s | 1.8–2.2 cores |

  So with fresh input, 4K AV1 plays smoothly on about two cores. Every earlier 4K CPU and stall
  figure in this document was measured in the idle state.
- Same result on Brawl 4K AV1 (0.1.441, zero-copy, from 55 s, 12 s window, interleaved runs,
  2026-11-10). Prefetch 8 stops new stream waits but not the stalls, so they are decode-bound, not
  I/O-bound; dav1d's default frame delay (instead of 6) is far worse.

  | | Buffering in window | CPU | Late frames |
  | --- | --- | --- | --- |
  | no input, defaults (2 runs) | +14, +11 | 4.6–5.9 cores | 0 |
  | no input, prefetch 8 (2 runs) | +15, +17 | 4.6–6.0 cores | 0 |
  | no input, frame delay default (2 runs) | +59, +69 | 4.0–4.6 cores | 0 |
  | Shift every 5 s | +0 | 1.2–1.7 cores | 0 |
- Open: whether an app-level API holds the fast state. Ruled out with `bale-debug.sh idle-test` (0.1.368):
  - The player's held `DisplayRequest` does not.
  - A Kodi-style `DisplayRequest` `RequestActive` + `RequestRelease` pulse does not wake the console or reset the timer.
  - Media session (SMTC) `PlaybackStatus = Playing` does not, on the view or on the player. The player's `MediaPlayer` already reports Playing during playback, and the console still slows after ~15 s with no input.
  - A WebView2 (Chromium, the engine Jellyfin's Xbox app runs in) playing a muted 720p H.264 loop does not either (`bale-debug.sh webview-test`, 0.1.370). The probe was slow after 15 s and 20 s idle while the video kept playing, and fast again after one key.
  - `expandedResources` is not an option for a Store app: Microsoft's `ReleaseExclusiveCpuSets` page says an Xbox-targeted UWP with it "will be rejected in certification", and on Xbox it means running with a Game title's resources.

**D3D12 in app mode (same probe).** Hardware device OK, max feature level 11_0, UMA and
cache-coherent UMA true, existing heaps reported supported and row-major cross-adapter textures true,
but `OpenExistingHeapFromAddress` on a 32 MB `VirtualAlloc` region fails with E_INVALIDARG. A
cache-coherent UMA `CUSTOM` heap (write-back CPU pages, L0) is the other zero-copy candidate: D3D12
allows a resource to stay mapped while the GPU reads it, so dav1d could decode straight into it.

**Zero-copy probe (`bale-debug.sh zero-copy-probe`, since removed; 0.1.372, 2026-11-09): every check passes.**
- The CUSTOM write-back L0 buffer creates and stays mapped. The UPLOAD and READBACK heaps are also
  write-back L0 on this console.
- CPU speed on it equals ordinary RAM, for both writes and reads, in both states. Per 24.9 MB frame,
  4 threads: fill 2.0 ms and read 1.2 ms right after input; 7.3 ms and 2.9 ms after 15 s idle (RAM:
  8.1 and 2.9). So dav1d would not slow down by decoding into it.
- The GPU copies it in 0.8 ms (~31 GB/s) and 0.86 ms after 15 s idle. The input-idle slowdown hits
  the CPU only, not GPU memory access.
- The GPU sees plain cached CPU stores without Unmap or flushes (24.9 MB round trip matched).
- A D3D12 shared P010 texture and shared fence open in D3D11 (`OpenSharedResource1`,
  `OpenSharedFence`). The D3D11 context waits on the fence and reads back exactly what D3D12 copied
  (both planes); copy, wait and readback take 2.5–3.3 ms.
- P010 in D3D12 (Support1 0x3A80C320): render target, typed UAV, shader load and decoder output are
  all supported, so a compute or pixel repack shader can write the planes directly.
- What remains unbuilt: an FFmpeg `libdav1d.c` allocator patch (native rebuild), the repack shader
  from dav1d's planar layout into P010, the Media Foundation handoff, and fences guarding buffer reuse.
  Series X|S only; Xbox One app mode has no D3D12 and keeps today's path. Store certification of a
  D3D12 app (not game) is unverified.

**Historical zero-copy design (approved 2026-11-09; its debug `dav1d-path zerocopy` route and bale_gpu's `bale_zc_*` exports, `d3d12_repack`, `zc_frame` and the zero-copy WARP tests were removed on 2026-11-27; the file names below are history).**
The defaults and measurements in this section describe the earlier implementation; current dav1d
uses D3D11 CPU output and grain (see "Software AV1 path" above).
Goal: dav1d decodes straight into GPU-readable memory, and a D3D12 compute shader writes P010, so the
swscale conversion (~0.6 core) and the staging fill disappear. dav1d's own cost is unchanged.
1. **FFmpeg patch** (`libavcodec/libdav1d.c`, native rebuild). FFmpeg's dav1d allocator always uses
   its private `av_buffer_pool`. The patch: if the caller replaced `AVCodecContext.get_buffer2`, ask
   it for a `yuv420p10` frame of the 128-aligned size first. Accept the result only if it is one
   buffer (`buf[0]` only, all planes inside it), 64-byte aligned data and strides, and
   `linesize[1] == linesize[2]`; otherwise, or on any error, use the original pool for that picture.
   Output code stays as it is (`frame->buf[0]` is the picture's buffer reference). libdav1d has no
   DR1 flag, so the wrapper's existing DR1 hook never sets `get_buffer2` for it today.
   `build-ffmpeg-native.ps1` gains a reviewed patch step (only `libavcodec/libdav1d.c` may change),
   a new version suffix and release tag, and the patch is recorded in `SOURCES.txt`; the source
   archive is taken from the patched tree, as the LGPL requires. Done:
   `scripts/ffmpeg-native-patches/0001-libdav1d-user-picture-buffers.patch`, patch set `p1`.
   Checked on Linux against FFmpeg 38b88335 + dav1d 1.5.4 (Brawl 4K 10-bit, 8 threads, grain
   exported and applied; Jellyfin 4K, 1 thread): a valid custom buffer, a misaligned layout and a
   failing callback all give bit-identical frames to the default pool, every buffer is freed, and
   at most 10 pictures are alive at once (~250 MB at 4K, same as the internal pool).
2. **`bale_gpu` zero-copy module** (Rust, separate zero-copy ABI 1; `ABI_VERSION` unchanged then; now 6).
   Done: `native/bale-gpu/src/d3d12_repack.rs` (`bale_zc_*` exports), layout checks and CPU reference
   in `src/zc_frame.rs`, shader `shaders/repack_zc_cs.hlsl`, WARP tests `tests/zero_copy_*.rs`. One
   handle per uploader, created from the MF D3D11 device and immediate context after the caller
   registered its `d3d12.dll`: a D3D12 device on the D3D11 device's adapter, a compute queue, two
   shared fences (D3D12→D3D11 "repacked", D3D11→D3D12 "released") opened in D3D11 once. Create runs
   a readback self-test (both slots, then a size change with an odd chroma width).
   - Buffer pool: CUSTOM write-back L0 buffers, persistently mapped, sizes rounded to 64 KiB, at
     most 16 per handle. `alloc` (any thread) returns a CPU pointer and an opaque odd id; `release`
     (any thread, also after destroy) returns it. A released buffer is reused only once "repacked"
     passed the last dispatch that read it, so the caller may drop the AVFrame right after repack.
     A full pool waits at most 100 ms, then fails; the caller falls back to FFmpeg's own pool.
   - Landing ring (changed from the earlier "target pool"): two P010 textures created in D3D12
     (`HEAP_FLAG_SHARED`, UAV), each opened in D3D11 once. Repack returns a borrowed D3D11 texture
     valid until the next repack; the caller copies (or grains) it into its own pooled texture, so
     MF never holds a shared texture and only the caller's copy has to finish before reuse.
   - Repack: `cs_5_0` compute shader (compiled by fxc like the D3D11 shaders; root signature built
     in code). Raw-buffer SRV on the picture, typed `R16_UINT` / `R16G16_UINT` UAVs on the P010
     planes; each thread converts a 4×2 luma block and its 2 chroma pairs (`value << 6`).
3. **Per frame** (decode-ahead thread, wrapper patch 0015): if the AVFrame's buffer belongs to the
   pool, skip swscale and staging. Repack: the D3D11 context signals "released" for the previous
   landing texture (after the caller's copy from it); the D3D12 queue waits on "released" before
   writing a landing texture again, transitions, dispatches, returns it to COMMON and signals
   "repacked" N; the D3D11 context waits on N. Then the wrapper copies (or grains) the landing
   texture into its pooled texture and continues to `CreateFromDirect3D11Surface` as today. CPU
   waits in the module flush the D3D11 context first, so an unflushed "released" signal cannot
   deadlock. A buffer not from the pool (`S_FALSE`) takes today's path for that frame; any repack
   failure poisons the handle (later allocs fail, so dav1d returns to its own pool) and the wrapper
   takes today's path from then on.
   Built in wrapper 2.1.0-bale.15 (native `p1`): former patch `0015-zero-copy-landing.patch`,
   option `bale_zero_copy` (only with `bale_d3d11_upload`). The hook is installed in
   `SelectOutputFormat` (dav1d asks per picture, so before the first decode is enough) and declines
   until `SetUploadDevice` has created the handle. The repack size is the 4-aligned output texture
   size, read from dav1d's 128-aligned picture rows, so the landing texture matches the pooled
   texture for `CopyResource`. A refused layout (`E_INVALIDARG`) takes today's path for that frame
   only; other repack failures and every upload failure destroy the handle for the stream.
   Landing textures are created by **D3D11** (`SHARED_NTHANDLE | SHARED`, SRV + UAV binds) and
   opened in D3D12 with `OpenSharedHandle`. A CI matrix on both WARP device kinds (2026-11-09)
   showed WARP's D3D11 opens **no** D3D12-created shared texture of any format (P010, NV12,
   R16_UNORM, RGBA8, with or without UAV/simultaneous-access flags: `E_INVALIDARG` from
   `OpenSharedResource1`), while every D3D11-created one opens in D3D12, P010 with UAV included
   (D3D12 sees `ALLOW_UNORDERED_ACCESS | ALLOW_SIMULTANEOUS_ACCESS`). If a device refuses the UAV
   variant, the handle switches to a private UAV landing texture plus a GPU `CopyResource` into a
   D3D11-created SRV-only shared one, for its whole life; `landing_copies` in the stats counts
   those frames, so the console A/B shows which path the hardware takes. WARP tests cover both
   modes (the copy mode through a test-only constructor).
4. **8-bit AV1:** `bale_zc_repack_into_bits(..., bit_depth, grain, texture)` (bit depth 8 or 10;
   `bale_zc_repack_into` stays and is the 10-bit case) reads 8-bit planar yuv420p (strides and
   offsets in bytes) and writes the same P010 texture as `v << 8`, plain or with fused grain, through
   separate 8-bit PSOs (`/D BALE_8BIT=1` builds of the two zero-copy shaders). Create self-tests
   them separately: an 8-bit failure only declines 8-bit frames (S_FALSE, today's path), never
   10-bit. Grain parameters of the other depth are declined. **Not in scope yet:** 12-bit AV1 (keep
   today's path), Xbox One (no D3D12 in app mode).
5. **Test:** `ffmpeg-tune zerocopy=on`, then interleaved A/B against today's path on 4K AV1 in the
   input-idle state (CPU, stalls, late frames), plus a readback check of the first frame against
   swscale output.
   **Result (0.1.384.0 + script fix, Series console, Shrek 4K 10-bit AV1, Start Over, 120 s, no input,
   interleaved on/off/on/off, 2026-11-09):** the console takes the direct landing path
   (`landing_copies=0`, self-test passed, 0 alloc failures or waits, 2831–2860 frames repacked per
   run).

   | | zerocopy=on | today's path |
   |---|---|---|
   | Buffering | 3 / 0.6 s, 3 / 0.3 s | 9 / 0.9 s, 9 / 1.6 s |
   | Stats CPU (whole run) | 5.58, 5.56 cores | 6.09, 6.38 cores |
   | Process CPU at 80–100 s | 6.24, 6.21 cores | 7.52, 7.41 cores |
   | dav1d workers at 80–100 s | 5.88, 5.85 cores | 6.53, 6.46 cores |
   | `avutil-60.dll` (swscale) pool | gone | 0.61, 0.58 cores |

   Late frames were 0 in every run. Zero-copy saves ~1.2 cores: the swscale ~0.6 core, plus ~0.6
   core in dav1d itself, likely because the CPU no longer competes for the throttled memory
   bandwidth with the swscale pass. Paused-frame screenshots at 1503 s (stats pane open, uncovered
   edges compared) and 2406 s (pane hidden, full frame) are **bit-identical** on vs off.
   **Grain A/B (Brawl in Cell Block 99, 4K 10-bit AV1 with film grain, same method, zero-copy+GPU
   grain / zero-copy without grain / today's path, interleaved ×2):** buffering 20/2.1 s and 18/1.7 s,
   17/1.8 s and 15/2.0 s, 36/6.3 s and 40/7.0 s; process CPU at 80–100 s 6.40/6.28, 5.88/5.88,
   6.90/6.91 cores; 0 late frames; `landing_copies=0`. GPU grain works through zero-copy. It still
   costs ~0.45 core, almost all in the dav1d worker group (5.9 vs 5.5), although its per-frame CPU work
   is tiny. Likely cause: the D3D11 grain pass copies the landing texture into an intermediate and
   then reads it again, two extra 4K frame passes of shared memory traffic that slow the CPU in the
   bandwidth-capped idle state.
   **Copy skipped (0.1.388, 7ea29d4):** the grain pass now samples SRV-bound DEFAULT sources (the
   landing texture) in place; the intermediate is only created for staging sources. Same A/B, grain
   on / off interleaved ×2: buffering 16/2.2 s and 17/1.6 s vs 17/1.3 s and 15/1.4 s; process CPU at
   80–100 s 5.90/5.99 vs 5.89/5.99 cores, dav1d workers 5.51/5.59 vs 5.53/5.63; 0 late frames.
   GPU grain now costs no measurable CPU, which confirms the copy was the cost. Fusing grain into
   the D3D12 repack is no longer needed for CPU.
   **Shared pool textures accepted (0.1.391, wrapper bale.16):** debug `ffmpeg-tune upload=6` makes
   the pooled MF textures RENDER_TARGET|SHADER_RESOURCE|UNORDERED_ACCESS with
   `MISC_SHARED_NTHANDLE|MISC_SHARED` (log: `bind=0xA8 misc=0x802`). Brawl 4K with zero-copy and GPU
   grain played normally: no E_INVALIDARG, `landing_copies=0`, 0 late frames, buffering 14/1.6 s
   (one run, idle state), correct picture, and `Sample memory: GPU texture (29/29 checked)` with
   `frame-delivery managed`. So D3D12 can in principle write the pool texture directly and drop the
   landing→pool copy (one 4K read + write per frame, like the grain copy above). Not built.
   **Production default (2026-11-09):** `SoftwareDecodeTuning.ZeroCopy` sets `bale_zero_copy=1` for
   every software video route after `ZeroCopyRuntime.Register()` succeeds; `ffmpeg-tune zerocopy=off`
   keeps the swscale path for A/Bs. 12-bit pictures are still declined by the wrapper and take
   today's path until the old paths are removed; 8-bit (`AV_PIX_FMT_YUV420P`) frames go through
   `bale_zc_repack_into_bits` once the wrapper calls it (item 4).
   **Zero-copy only (wrapper 0020, `2.1.0-bale.20`):** "today's path" is gone. `zerocopy=off` and the
   swscale/staging fallback were removed; 12-bit and any other layout zero-copy refuses are server
   transcoded, and every zero-copy failure fails the stream to a server transcode.
A one-off picture freeze (~2 s at start) seen once by the owner during an earlier repack run did not
reproduce in 5 further starts (2 resumes with screenshots, 3 Start Over).

**Fixed debug-probe leak.** Through 0.1.271.0 each `playtest-ffmpeg` probe left ~25–30 MiB (1080p) to
~100+ MiB (4K) of native memory behind because its `MediaPlayer` was disposed from a worker after the
scope ended. Disposing it on the UI thread right after detaching the source, as `PlayerPage.DisposeMount`
does, holds app memory flat (~110–118 MiB over six probes on 0.1.274.0, `mem gc`). Repeated
real-player sessions never grew monotonically (470–650 MiB over ten plays).

Packaging starts from the hash-verified original nupkg, preserving its **winmd, managed projection,
XML, targets, documentation and x86/ARM64 binaries byte-for-byte**. Only the x64 DLL is replaced.
The built x64 PDB is added (the original nupkg has none), along with `SOURCES.txt`; nuspec and
OPC core-properties versions/content types are updated. The original NuGet repository signature
is removed because modification invalidates it. The fork is unsigned and intended for **x64 only**;
retained other-architecture binaries are not fork builds.

**Release in the fork / integrate in Bale:**

1. Commit wrapper source changes to `getbale/bale-ffmpeginteropx` and follow its
   [`bale/README.md`](https://github.com/getbale/bale-ffmpeginteropx/blob/main/bale/README.md)
   for the `bale-wrapper.yml` build/release procedure. Choose a fresh `2.1.0-bale.N` version.
   The fork builds the checked-out source directly, with no patch application. Its publish guard
   rejects tags already in either repository; never replace an asset or reuse a version.
2. Review the release nupkg, SHA256, `SOURCES.txt`, `winmd-public-types.txt`, build log and corresponding
   source archive. Verify asset hashes, embedded provenance and the source commit, retained original
   package entries, and the built/original public type-name comparison. Obtain the NuGet content hash
   with `PackageArchiveReader.GetContentHash`; do not infer it from the archive SHA512.
3. Update `scripts/ffmpeginteropx-wrapper.json` (`release_repository`, `source_commit`, `version`,
   `release_tag`, `sha256`, `nuget_content_hash`), the exact `FFmpegInteropX.UWP.Lib` reference in
   `src/Bale.Xbox/Bale.Xbox.csproj` and **both** wrapper entries in `src/Bale.Xbox/packages.lock.json`
   together. Update the reviewed assertions in `NativeFfmpegPackageTests.cs` and
   `DebugFfmpegPlaytestTests.cs`, the current release paragraph above, `AGENTS.md` and
   `THIRD_PARTY_NOTICES.md`. Native FFmpeg pins and its build pipeline remain independent in Bale.
4. Run Core tests and the PowerShell fixtures, then commit/push the verified pins and wait for app CI
   to pass, including the Windows MSIX's wrapper/provenance comparisons, activation, dav1d, licenses
   and GPU export checks. The same checks run for production packages when that configuration is
   built. A build alone does not verify console playback behavior.

This is a pinned, repeatable build recipe, not a claim of bit-identical compiler output across
hosted runner revisions. Wrapper patch-application, source-guard, WinMD and repack fixtures belong
to the fork now. Bale's `test-ffmpeginteropx-wrapper.ps1` validates consumer pins and tests release
repository selection, SHA256 rejection, verified-feed population and extraction-cache eviction
with offline restore fixtures. `test-ffmpeg-checks.ps1` retains PowerShell syntax, dav1d binary-version
and MSIX fixture checks, including mismatched wrapper DLL/provenance and unreviewed-package rejection.
Windows CI runs both before downloading the packages; `check-ffmpeg-package.ps1` checks the actual MSIX.

### IMFMediaEngine spike and the Rust GPU layer (debug only)

`scripts/bale-debug.sh playtest-engine <url|@file|suite> [seconds] [cs|rust|rust-ffmpeg]` plays a clip
muted in IMFMediaEngine **frame-server mode**: `OnVideoStreamTick` + `TransferVideoFrame` into our own
BGRA texture on our own hardware D3D11 device (Xbox-ATG-Samples `UWPSamples/Graphics/VideoTextureUWP`,
`MediaEnginePlayer.cpp`), then reports the engine's own statistics (rendered/dropped/corrupted frames,
jitter, frame delay). `cs` is the C# probe (`DebugMediaEngine.cs`, raw vtable slots); `rust` is its typed
windows-rs port in `native/bale-gpu` (`bale_gpu_engine_probe`); `rust-ffmpeg` creates an FFmpegInteropX
source in software-decoder mode and hands it to the Rust engine (`bale_gpu_engine_probe_source`).
`scripts/bale-debug.sh rust` is the DLL loader check. Production playback is unchanged.

The bridge: the FFmpegInteropX MediaStreamSource does not QI to `IMFMediaSource`, but its `IMFGetService`
returns one for `MF_MEDIASOURCE_SERVICE`. An `IMFMediaEngineExtension` (`MF_MEDIA_ENGINE_EXTENSION`)
returns that source for a private URL, as Chromium's MediaFoundationRenderer does
(`media/renderers/win/media_engine_extension.cc`); the engine asks for a byte stream (refused) and then
a media source. `CreateMediaPlaybackItem` must run first: it installs the source's sample handlers.

Results (Series X, app mode, 3 s Chromium clips unless noted):

- 0.1.283.0 C# probe, `bear-1280x720.mp4` (H.264): canplay 990 ms, 82/82 frames, 0 dropped,
  TransferVideoFrame mean 2.7 ms, ratio 0.962, 0.076 cores.
- 0.1.287.0 Rust port, same clip: 82/82, 0 dropped, ratio 0.970, identical statistics to the C# probe.
  The DLL loads with a static CRT; std threads, `#[implement]` COM callbacks and D3D11 all work.
- Rust suite: H.264, HEVC (both fragmented clips) and VP9 play through system decoders; AV1 (mp4, webm,
  10-bit) and Opus fail at open with `0xC00D5212` (MF_E_TOPO_CODEC_NOT_FOUND: no AV1 or Opus MFT);
  AC3, EAC3 and FLAC audio-only clips open.
- 0.1.289.0 `rust-ffmpeg`, `bear-av1.mp4`: 82/82 frames, 0 dropped, ratio 0.984. So AV1 reaches
  MediaEngine through dav1d.
- 20 s A/B against the current MediaPlayer path (`playtest-ffmpeg ... software`), Jellyfin AV1 10-bit:
  1080p 10 Mbps 60 fps: MediaPlayer 0.995 / 1.89 cores, MediaEngine 0.989 / 2.31 cores (1187 frames,
  0 dropped). 4K 40 Mbps: MediaPlayer 0.521 / 5.87 cores, MediaEngine 0.528 / 6.79 cores (24 dropped).

Conclusion: MediaEngine adds no throughput. 4K AV1 stays dav1d CPU-bound on either renderer, and
frame-server copies cost ~0.4–0.9 core more. Its value is control (our own D3D11 device, per-frame access
for GPU passes, engine drop statistics), not speed. Only GPU-side AV1 decode (no D3D11 AV1 profile on
Xbox; a D3D12 compute decoder is the remaining option) or a cheaper decode (grain export via patch 0005,
`grain=off`) can move 4K AV1.

#### HDR frame-server probe (phase 0 of GPU tone mapping)

Production HDR on an SDR display uses the wrapper GPU pass when eligible (see "Console tone mapping
by default" below). This debug-only probe asks whether a Bale GPU tone-map pass (PQ → linear, BT.2020 → BT.709,
BT.2390 curve) is feasible at all: can the frame server hand Bale hardware-decoded HEVC HDR10 frames
with the HDR values intact, and what does the copy cost at 4K? If it can, Bale could send the server's
`client_managed_dynamic_range_v1` original_http claim, which Apple's clients already send, and map the
picture itself. The probe only measures. It renders nothing and changes no production behaviour.

```
scripts/bale-debug.sh playtest-engine <url|@file|suite> <seconds> rust target=bgra|fp16|rgb10
```

`target` is only for `rust` mode and needs the seconds and the mode before it; `cs` and `rust-ffmpeg`
reject it. `bgra` (the default) is the old behaviour. `fp16` is `DXGI_FORMAT_R16G16B16A16_FLOAT` and
`rgb10` is `DXGI_FORMAT_R10G10B10A2_UNORM`. The format is requested in the two documented places only:
`MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT` on the engine attributes and the format of the destination
texture given to `TransferVideoFrame`. The report prints `Format support` (`CheckFormatSupport`), the
`Format used` read back from the texture and the attribute, and, when a step refuses the format, the
step name and its HRESULT (`SetUINT32 output format`, engine creation, `CreateTexture2D`, or the
count and first HRESULT of failed `TransferVideoFrame` calls).

For `fp16` and `rgb10`, the first frame, then about one frame a second, and the last frame are read
back: a centred crop (1024x1024, or the frame size on an axis where the frame is smaller) is copied to a
staging texture and scanned. The `Readback:` line times that separately (copy+map, which also waits for
the GPU to finish the frame transfer, and the scan); none of it is inside the `TransferVideoFrame`
timing. Compare the transfer times and `cores` of a `target=fp16` run with a `target=bgra` run of the
same clip for the cost of the wider format.

The last line of the readback block is the verdict, taken over all samples so a black last frame cannot
hide HDR:

- `hdr-range=preserved`: the values above SDR white survived. For `fp16` the texture is read as scRGB
  (1.0 = 80 nits) and the peak is above 1.5 (120 nits). For `rgb10` the code values look like PQ: the
  median of max(R,G,B) is below code 520 (about 100 nits in PQ), the 99th percentile is above it, and
  under 0.1 % of pixels sit at or above code 940. This is a heuristic. SDR video puts its median well
  above 520 or piles pixels up at white (940 limited range, 1023 full range), while PQ keeps most of
  the picture low and only highlights high. A very dark SDR clip or a very bright HDR clip can fool
  it, so read the percentiles on the same line.
- `hdr-range=clipped/sdr`: Media Foundation tone-mapped or clipped to SDR before the copy. The
  frame-server route cannot feed a tone-map pass in that format.
- `hdr-range=unknown`: the probe stopped before any readback; the step and HRESULT are above it.

Results (0.1.446, Xbox Series X, 1080p SDR display, Jellyfin 4K HEVC HDR10 40 Mbps clip, 2026-11-10):

- `fp16`: refused. The format is supported for textures, render targets and video processor output,
  and the engine is created, but the open fails after about 0.9 s with `MF_E_UNSUPPORTED_BYTESTREAM_TYPE`
  (`0xC00D36B4`). The same clip opens in `bgra` and `rgb10`, so it is the output format that's refused.
- `rgb10`: plays (865 frames over 15 s, none dropped; `TransferVideoFrame` mean 1.8 ms, max 33 ms;
  0.32 cores, against 2.3 ms and 0.25 cores for `bgra`), but the values are SDR. All 16 samples
  together: max(R,G,B) p50 = p99 = max = code 940, 77 % of pixels at 940, channel max R 940 G 819 B 940.
  The same crop decoded from the source with FFmpeg (limited-range PQ RGB) has max(R,G,B) p50 585
  (about 230 nits), p99 592, max 642 (about 430 nits), and no pixel at 940. So the engine converts
  PQ to SDR and clips everything above SDR white to 940 (limited-range white) before the copy.
  Verdict `hdr-range=clipped/sdr` is right.

Conclusion: the IMFMediaEngine frame server can't feed a Bale tone-map pass. The documented controls
(output format and texture) give no way to get PQ or linear values out. The route that could:
the console exposes D3D11 and D3D12 hardware decode profiles `HEVC_VLD_MAIN10` (P010, up to 8K)
and `VP9_VLD_10BIT_PROFILE2` (P010, 4K) in app mode (`caps gpu`). An FFmpeg hwaccel decode
(d3d11va/d3d12va) into P010 textures Bale owns would keep the PQ values untouched, like the zero-copy
AV1 path. Bale's FFmpeg build has no hwaccel today, so that would be a new native build, not a
probe. Parked.

## Display HDR

**GPU tone-map pass:** `bale_gpu.dll` now provides tone-map ABI 1 (PQ P010 → limited
BT.709 NV12), with BT.2390/Hable and defaults matching the server's peak/white/desat conventions.
The first frame's apply runs a fixed-pattern CPU/GPU self-test; mismatch returns `0x8004BA01`. The debug switch
`ffmpeg-tune decoder=auto tonemap=off|bt2390|hable|default` requires wrapper 2.1.0-bale.25+;
the pinned .29 wrapper supports PQ and HLG. Older packages reject unknown `bale_*` keys and remain gated.
Production uses BT.2390 on eligible SDR-output starts. See [GPU tone-map ABI and colour details](gpu-tone-map.md),
including the reusable, binding-free `shaders/tonemap_math.hlsli`, 203-nit internal reference,
Hable's explicit desat=0, and documented resampling/quantization differences.

**Debug compressed colour info:** `ffmpeg-tune colorinfo=on|off|default` (wrapper .26+) maps container colour/HDR metadata to system-decoder video using the existing `HdrSupport`/`useHdr` rule; no `decoder=auto` requirement.
It stays off in production until the owner verifies on an HDR TV. VP9 HDR motivates this: VP9 has no in-band colour/HDR info.
`default` removes the key; the debug wrapper logs `Bale compressed colour info: transfer=.. primaries=.. matrix=.. range=.. hdr=..` (source policy, not proof of display HDR).

Display HDR is detected at runtime on the UI thread at each player start, not inferred from the
developer's SDR display or installed codecs. `DisplayHdrOutput` reads the supported HDMI modes;
`DisplayHdrPolicy` claims HDR10 if any non-stereo mode supports SMPTE ST 2084 (PQ). ST 2086
metadata support is recorded but is not required for that claim. A successful read reports
`output.display.hdr_evidence = "exact"`, including an empty claim for a non-HDR display. A failed
or unavailable/empty read reports `"unknown"` with empty HDR, so the server fails closed. Both production
and the debug FFmpeg `policy|off` paths use the detected display. `caps` shows the claim/evidence.
HDR10+, HLG and Dolby Vision remain unclaimed/unverified; Xbox Dolby Vision is low-latency DV
(profile 5) only, to revisit later.

**Dolby Vision profile 8 base layer (`client_dv8_base_layer_fallback_v1`, 2026-11-14).** Bale's
original_http delivery carries this claim (as silo-android does). silo-server (protocol_v3.go,
capabilities_v3.go `clientDV8BaseLayerFallbackV3`, candidate_routes_v3.go) then plays a single-layer
DV profile 8 file unchanged through the ordinary HEVC decoder as its base layer, but only with a
proven base layer whose `dv_bl_compat_id` maps to HDR10 (1), SDR (2) or HLG (4), that range on the
active output, and an HEVC decode entry that fits. The plan has decision reason
`client_dv8_base_layer`, recipe range = the base range, warning `dolby_vision_base_layer_only`, and
never claims Dolby Vision output. Bale routes such plans through the FFmpeg demuxer (MP4 too, so
Windows' MP4 source never sees dvh1/dvhe entries) to the system HEVC decoder, which skips the RPU NAL
units (type 62, unspecified in HEVC). An 8.1 plan switches HDMI to HDR10 like plain HDR10; Bale
claims no native HLG, so 8.4 stays with the server on HDR displays; eligible SDR starts use the
client-managed dynamic-range path below. Debug `ffmpeg off` withdraws the claim, and a failed
mount withdraws it on replan. Since 2026-11-14 `bale-cli play-plan` plans by default like the app on a
Series X with a 1080p SDR display: the console's decoder report (H.264/VC-1/MPEG-2 1080p, HEVC 8K,
VP9 4K), an exact SDR display and the console tone map. `--fallback-claims` plans like a failed
decoder probe (the old CLI default: H.264/HEVC 1080p, no VP9/VC-1/MPEG-2, server tone map); a
library scan with it overstates transcodes. `bale-cli play-plan --hdr10` plans like `hdr pretend` on a Series X:
a 4K DV profile 8 MKV now returns original_http instead of an HLS remux; without HDR10 the server
still picks the SDR version.

### Dolby Vision profile 7 as its HDR10 base layer

**Done (implementation, 2026-11-14); console verification pending with the lead.** The DV7→HDR10
gap no longer requires a server remux solely to strip Dolby Vision. Like silo-apple's
`ApplePlaybackV3Capabilities.swift`, Bale sends `client_video_transformations_v1` and the
`original_http.transformations` entry `client_dv7_to_hdr10`, executor `client`, recipe version
`1`, with exactly `dolby_vision_metadata_removed`, `hdr10_base_layer_preserved`, and
`enhancement_layer_discarded`. Progressive/HLS carry no client recipes. Bale does not declare
DV7→DV8.1 or native Dolby Vision output. Disabling FFmpeg or a conflicting debug decoder/output
override withdraws the recipe.

The server's `client_dv7_to_hdr10` plan (HDR10 output), or `client_managed_dynamic_range` with a
DV7 source (eligible SDR output), plays the original through FFmpeg's HEVC decoder and d3d11va.
FFmpeg decodes only `nuh_layer_id == 0`, ignores the RPU for presentation and drops enhancement
pixels, for both MEL and FEL. No bitstream rewrite or server-produced file is needed. Native
container sources and system HEVC decoding never receive an original DV7 plan. This adds no
software HEVC claim and changes no codec bounds.

Silo describes the first playable video in demux order (`SourceDescriptorFromFileV3`). Bale maps
that stream explicitly instead of trusting FFmpeg's reordered best/default stream, and checks
the catalog video count against the mounted inventory. A separate EL video stream is never
selected. If the inventory is incomplete or FFmpeg initially chose a later video stream, Bale
declines the mount before presentation and asks the server to handle it. On MediaOpened it
explicitly selects and verifies the BL track before Play. The decoded-output guard also checks
the live stream index and d3d11va engine on every video sample, so an EL switch or software/system
fallback is rejected before reaching the presenter.

HDR10 displays use the existing PQ HDMI switch/restore lifecycle. The wrapper explicitly retains
HDR colour attributes; its output must be P010, PQ, limited-range BT.2020. Known SDR displays use
the a6fe7d6 BT.2390 path below; DV7's selected BL must be 10-bit PQ BT.2020 and the stage available.
Dual-track inventories are eligible here because the BL is explicitly selected; other tone-map
sources still require one video track. The SDR output guard requires limited-range BT.709 P010 with the fork's tone-mapped mark (NV12 only from a bale_gpu without P010 output; bit-depth rule in AGENTS.md, wrapper bale.41).
FEL enhancement and RPU trims are intentionally absent from both outputs.

Create/open/MediaFailed, unsupported recipes, missing BL, invalid decoded output, or an HDR HDMI
switch failure spends the existing single recovery replan at the source position with selected
audio/subtitles intact. It removes both `client_dv7_to_hdr10` and
`client_managed_dynamic_range_v1`, retaining working codec claims so the server can remux the
base layer for HDR or tone-map for SDR. HDMI failure also removes HDR output claims. A replacement
that repeats original DV7, or fails itself, ends playback; it never loops. Seek reanchors retain
the working recipe/claim. Stats name “Dolby Vision 7 → HDR10 base layer” and SDR mapping explicitly.

Core tests cover the actual start/replan JSON, recipe scoping, HDR/SDR routing, single/dual-track
eligibility, missing/reordered tracks, decoder/output guard failures and capability withdrawal.
Windows CI builds the UWP integration; no console verification is claimed by this implementation.

### Console tone mapping by default

On a known SDR display, the selected version's HEVC or VP9 10-bit PQ (HDR10/HDR10+ as HDR10)
or HLG picture now plays from the HDR original using FFmpeg d3d11va plus bale_gpu BT.2390.
This replaces the old server-tone-mapping default after the console comparisons below. HDR
displays keep their existing native HDR output and HDMI switching; no range-management claim is
sent for them. This is Bale's GPU conversion, independent of Windows' automatic HDR conversion.

`ConsoleToneMapPolicy` checks the resolved Auto/last-played/explicit version before Start. It
requires exact SDR display evidence, the wrapper revision with HLG support (.29+), tone-map ABI 1
and all four exports at runtime, one unambiguous video track (or a DV7 inventory with explicit
base-layer selection; known pixel formats must fit 4:2:0 P010), a hardware decode claim that fits,
explicit 10-bit PQ/HLG transfer, and BT.2020 primaries with a BT.2020 non-constant-luminance matrix
(or BT.709 primaries/matrix for PQ).
DV profile 8.1/8.4 requires explicit DV configuration/presence and a compatible HDR10/HLG base
layer; profile 7 requires its HDR10 base layer. RPU and profile 7 enhancement pixels are ignored. DV profile 5, AV1/dav1d
(no tone-map stage), SDR, missing/ambiguous facts, unavailable stages and
unknown display evidence keep server planning. The production HDR claim does not expand to SDR.

Bale sends `client_managed_dynamic_range_v1` only in `original_http.validated_claims`, as
silo-apple does. silo-server can then return the untouched original with decision reason
`client_managed_dynamic_range`, bypassing native sink-HDR gates while retaining codec and other
eligibility checks. Because the claim covers the whole start, alternate versions are disabled for
that start. Progressive/HLS never inherit it and remain output-gated. File-id-only callers without
selected-version facts (including CLI planning) do not make the claim.

The executor forces the FFmpeg route for that decision and for any HDR original unexpectedly
returned to an SDR output, including MP4. It requests `VideoDecoderMode.Automatic` (d3d11va) and
`bale_tonemap=1` (BT.2390 with the server's peak/white/desaturation defaults; the white follows SDR Brightness
below). A production guard checks the wrapper's MSS video descriptor and live decoder: only d3d11va NV12 limited-range
BT.709 reaches the presenter. A declined stage, system/software decoder fallback, unavailable ABI,
self-test failure or apply/MediaFailed error spends the existing single failure-recovery replan,
withdraws the dynamic-range claim, and asks for server tone mapping at the current source position.
Working codec claims, track selections and attempt identity survive. A second failure ends playback;
there is no retry loop. Container/bitstream colour disagreement may trigger this fallback even when
the selected version's catalog metadata looked eligible. Native MediaPlayer's container source
never presents an HDR original on SDR.

An SDR-labelled original also arms this executor when the played file is HEVC/VP9 10-bit with
BT.2020 primaries (or an uncontradicted BT.2020 NCL matrix). The plan supplies codec/depth and the
effective file id; that id joins the selected video track's catalog colour facts, never another
version's facts. Known pixel formats must fit 4:2:0 P010 and the video inventory must be unambiguous.
No extra server claim is needed because the original bytes are already delivered. Wrapper bale.29
decides per frame: PQ/HLG gets BT.2390 tone mapping; true BT.2020 SDR gets BT.2020→BT.709 gamut
conversion. BT.709 SDR, 8-bit sources and HDR displays keep their existing routes. The same decoder
and marked-P010 BT.709 output guards, single recovery replan and debug overrides apply; a replacement
that still needs the failed stage is rejected rather than retried.

Stats show `HDR output: SDR / console tone map` for this route and the existing plan reason reads
`player handles HDR`. Debug tuning is still captured per attempt: `tonemap=off|hable` and
`decoder=system|software` override defaults. Off/system/software withdraw the production range
claim before Start; explicit debug HDR-pretend experiments can still bypass that production guard.
Clearing overrides restores the defaults. No console verification of this production integration
was performed during implementation; the console-verified shader/wrapper evidence is below.

**SDR Brightness (owner, 2026-11-24; a deliberate deviation, the official apps never tone-map on the device).**
Settings › Playback › **HDR ON SDR TVS** › *SDR Brightness* is a value row with the Buffering Quality picker sheet:
Default (100 nits), 80, 120, 150, 200, 250 or 300 nits, the SDR white the tone map maps HDR to (higher is brighter). It
is device-local (`AppSettings.SdrWhiteNits`, LocalSettings int nits; Default is stored as no value, and unknown or
wrongly typed values read as Default), captured once per playback attempt and sent as `bale_tonemap_white_nits`
(wrapper bale.77) on every mount that configures `bale_tonemap`, in release builds too, so Bale's stage and rav1g's
display pass give the same picture; Default sends no key. Debug `ffmpeg-tune white=80..400|default` wins over it for
the next attempt. Not console-verified yet. Details: docs/gpu-tone-map.md, Backlog.

**Debug-only tone-mapping comparison:** `scripts/bale-debug.sh hdr pretend|off|status` defaults to
`off` and is memory-only (restart resets it). `pretend` affects later playback attempts: it claims
only HDR10 with exact display evidence, preserves the FFmpeg policy and all other capabilities,
and skips the HDMI switch entirely. The current SDR output is left alone so Microsoft's media
pipeline can tone-map a direct HDR10 picture (including the server's validated HDR10 base-layer
fallback for HDR10+). This is an explicit experiment, not a production-policy change or proof of
picture quality. Stats and `where` show `HDR output: console tone map (debug)` for that plan;
turning the toggle off mid-play does not change the captured attempt. `hdr off` restores normal
planning, which now prefers console tone mapping when eligible.
`ffmpeg-tune hdr=on|off|default` sets FFmpegInteropX HDR support for the next real FFmpeg attempt;
`default` restores Automatic, and omitted keys keep their current overrides. Stats and `where` show
`Video media type (track)` on native, FFmpeg and HLS, plus `(mss)` with decoder mode and compressed
status on FFmpeg; both log the MF colour/HDR attributes, with absent attributes shown as `unset`.
`ffmpeg-tune decoder=auto|system|software|default` is debug-only, for the next real FFmpeg route;
use `ffmpeg direct` to force that route for other containers (HLS stays native).
Auto tries FFmpeg d3d11va, reports a software fallback explicitly, and refreshes the MSS decoder/subtype after start.
Production uses Automatic for the guarded console-tone-map route and otherwise keeps
ForceSystemDecoder/ForceFFmpegSoftwareDecoder; `decoder=default` restores that route choice.

For the same-frame comparison, `scripts/bale-debug.sh seek <seconds> [pause]` seeks the active
native, FFmpeg or HLS player to absolute **source/movie** time, optionally pauses, waits for seek
completion and prints actual source/player positions. HLS timeline offsets are mapped rather
than treating a reanchored player clock as movie time. `scripts/bale-debug.sh play`, `pause` and
`toggle` control that same mounted native/FFmpeg/HLS player and print its source/player positions
and resulting state; use `play` to resume after `seek <seconds> pause`. They reject unmounted or
still-opening players and share display/subtitle state updates and sequenced progress reporting.
Non-seekable/loading players, positions outside the current timeline/duration and seeks that do not complete within 10 seconds fail
explicitly. These endpoints and the player hooks compile only under `DEBUG_SERVER`; production
builds cannot use these controls or overrides.

**Debug HLS reproduction:** `scripts/bale-debug.sh delivery hls` disables non-HLS deliveries on
subsequent attempts without changing start time, selected tracks, codec/HDR evidence or the HLS
claims. `delivery progressive` does the same for the progressive remux (a file it cannot carry
gets the server's terminal answer). `delivery auto` restores normal planning; no argument reads the mode. The switch is
memory-only, captured per attempt, and disappears with `BaleDebugServer=false`. CI's development
MSIX uses `Configuration=Release` **with** `DEBUG_SERVER`; the shipping configuration omits it.
The forced attempt logs `player: delivery forced=hls` (or `=progressive`); the accepted plan still logs the actual
`delivery=server_remux_hls` or `delivery=server_transcode_hls`. Copyable H.264/HEVC SDR with
supported audio and subtitles Off is a useful remux candidate. Unsupported video/HDR, burn-in
subtitles or quality/bandwidth limits may require video transcoding instead; audio-only
conversion can still use `server_remux_hls`.

To check skips: enable the switch, open Detail for an item with saved progress, choose **Start
over**, let it play about 14 seconds, then RT twice and LT three times (or keyboard L, L, J, J, J).
Expect roughly 14 → 44 → 74 → 64 → 54 → 44 seconds, allowing playback between presses. Repeat
with Resume, then leave playback and reset `delivery auto`. No special media or server setting
is required to force HLS; the server still needs an executable HLS route.

The start log records request/source/player/offset seconds; Start over must send explicit zero
regardless of delivery. An omitted start position asks the server to restore saved progress.
Copy-remux plans use the preceding keyframe as `timeline_offset_seconds`, a player start of
`source_start_seconds - offset`, and an open source-time seek window beginning at that origin
(`configureCopyRemuxTimelineV3` in silo-server). Growing encoded HLS uses an aligned segment
origin; complete synthetic VOD uses offset zero and `can_seek_anywhere=true`.
Windows' native HLS seeks can jump to the production edge of a growing EVENT playlist even
inside its advertised seekable range. Neither `NaturalDuration`, played/buffered time nor that
range proves reliable seek landings. Bale therefore reanchors every open-window HLS seek;
only a complete server-published window or `can_seek_anywhere=true` authorizes native HLS seeks.
This uses Android's `PlaybackTimelineSeekPolicy.kt` without its optional mounted-range override;
Apple's `PlaybackTimelineMapper.swift` likewise replans when `can_seek_anywhere=false`.
The replacement mounts once at its returned player start; it must not issue another native
seek after opening, when playback may already have advanced.
Debug seek logs show target, player clock, offset, range count, native/reanchor choice and landed
source/player clocks. The Linux regression harness runs the actual `PlayerPage.Seek.cs`, source
mapping, authenticated start/replan, media transport and progress reporter, with a native-session
stand-in; it does not emulate AdaptiveMediaSource's parsing or Xbox's native HLS landing.

Reanchor requests count mounted plans starting at **1**, as Android's `newActiveAttempt` does;
they retain that count across seeks (2 after Bale's one failure recovery). Zero counts failed
v2's `PlaybackReplanBody` validation before reaching the handler. Seeks keep the same plan,
session, selected tracks and recipe, and do not consume the failure-recovery budget.
`PlaybackProblemLog` emits HTTP status, the recognized problem type's code/title and owning
validation field names/codes. Detail, instance, unknown metadata and dynamic field keys are
never printed.

The CLI can exercise the server contract without a console:
`dotnet run --project tools/Bale.Cli -- play-plan <content-id> --delivery hls --start 0 --reanchor 900 --reanchor 890 --inspect-hls`.
It uses only the test profile and stops the session on exit. Repeat with a nonzero `--start` to
check resume timelines. Inspection prints playlist shape and produced duration, never manifest
URIs. The server normally serves copied video as real variable-duration fMP4 EVENT segments
with a positive `EXT-X-START`, adding `ENDLIST` on completion; encoded video can use full synthetic
VOD. The server's optional keyframe-playlist setting can provide copy VOD from a verified index
when starting at zero, but it is not a client capability and cannot fix resumed growing remuxes.

**Superseded decision: keep server tone mapping.** The 0.1.237 comparison found Windows'
automatic HDR-to-SDR conversion washed out and desaturated, with lifted blacks; the server's
BT.2390/Hable transcode retained colour and contrast. That justified the former server default.
The verified d3d11va + bale_gpu pass below supersedes it; see "Console tone mapping by default".
`hdr pretend` remains a debug comparison, not the production conversion mechanism.

**Why it looked washed out (0.1.463, 2026-11-13).** It is not missing colour info from Bale. Same
paused frame of a plain HDR10 1080p HEVC MKV, SDR display, Device Portal screenshots, luma on 0–255
(active picture), mean HSV saturation:

| Case | Media type MF received | min/p1/p50/p99/max | sat |
|---|---|---|---|
| `hdr pretend`, FFmpeg route, HdrSupport Automatic | no colour attributes (compressed to system decoder) | 0/6/69/128/154 | 0.40 |
| `hdr pretend`, FFmpeg route, `ffmpeg-tune hdr=on` | same, no colour attributes | identical (0 pixels differ) | 0.40 |
| `hdr pretend`, native route (`ffmpeg off`) | PQ, BT.2020, limited, MaxCLL/MaxFALL, mastering, custom primaries | identical (0 pixels differ) | 0.40 |
| server tone-mapped transcode (`hdr off`) | BT.709 SDR | 0/4/61/177/223 | 0.60 |

An HDR10+ HEVC clip on the FFmpeg route repeats it (0/13/43/115/123, sat 0.44 vs server 0/9/32/149/166, 0.61).
All console cases match "no conversion": PQ code values shown as SDR gamma and BT.2020 not mapped to
BT.709, so highlights never pass ~60 % white, mid-tones sit high and colour is flat. Full HDR attributes
on the native route change nothing. `HdrSupport` cannot help either: FFmpegInteropX sets colour
attributes only for video it decodes itself, never for compressed HEVC/VP9/VC-1/MPEG-2 sent to the
system decoder. The 0.1.237 comparison used the native route (HEVC + E-AC-3 had no FFmpeg reason then).
The system decoder's output type is not observable from the app. This ruled out a pipeline
setting; the production path now uses Bale's GPU pass on d3d11va P010 frames.

**FFmpeg d3d11va on the console (0.1.465, 2026-11-14, debug `ffmpeg-tune decoder=auto`).** With the
fork's wrapper 2.1.0-bale.23 and the existing native FFmpeg (d3d11va already compiled in), the plain
HDR10 1080p HEVC Main10 MKV decodes through FFmpeg d3d11va: `decoder=ffmpeg-d3d11`, output P010,
hardware status Available, no software fallback. Both decoders play in real time (source advanced
15.09 s in 15.09 s wall). Idle process CPU over 10 s windows: d3d11va 0.15–0.18 cores, system decoder
0.13–0.15 cores (both with FFmpeg software DTS audio); app memory 663–686 MiB vs 590 MiB.
Picture at the same paused frame (595.25 s, `hdr pretend`, SDR display): `hdr=default` 0/6/70/128/155
sat 0.40 (media type BT.2020 matrix, transfer/primaries unset); `hdr=on` 0/6/69/128/154 sat 0.40 with
PQ + BT.2020 tagged. Both match the system-decoder result; the server transcode is 0/4/61/177/223
sat 0.60. Even FFmpeg-decoded P010 tagged PQ/BT.2020 gets no conversion from the media pipeline, so a
console tone map needs Bale's own GPU pass on these textures.
Wrapper bug found (also upstream): the HDR side-data reads cast the `AVPacketSideData*` returned by
`av_packet_side_data_get` to `AVContentLightMetadata*` / `AVMasteringDisplayMetadata*` instead of
using its `data`, so `hdr=on` reported MaxCLL 488887616 / MaxFALL 553 (pointer bits; the native
route reads 4057 / 321) and no mastering luminance. The display-matrix rotation read has the same
pattern. The fork fixes all three reads in commit `c3a9adbf2d81024a54063e7570ed9883afd5403c`,
first consumed by Bale as wrapper `2.1.0-bale.24` and retained in `.25`; console verification of that fix remains pending.
Automatic is now used in production only for the guarded console tone-map route.

**GPU tone map on the console (0.1.475, wrapper 2.1.0-bale.25, 2026-11-14, debug
`ffmpeg-tune decoder=auto tonemap=bt2390`).** Same plain-HDR10 1080p24 HEVC MKV, `hdr pretend`, SDR
display. The fork's frame stage ran bale_gpu's BT.2390 pass (source peak 1000, white 100, desat 0):
`Bale tonemap active: curve=1 1920x1080`, self-test passed on hardware, MF output type NV12 BT.709
limited with no HDR attributes, real time, no replan. Same paused frame (595.25 s):
GPU tone map 0/4/62/169/218 sat 0.62; server transcode 0/4/61/177/223 sat 0.60; no tone map
0/6/69/128/154 sat 0.40. It matches the server closely; highlights end slightly lower.
GPU cost at 1080p (Device Portal engine utilisation): 3D engine 12.5 % mean with the pass vs 6.2 %
without, about 2.6 ms per frame including the slice copy; these samples were taken within one second,
so treat them as rough (the 4K figure below is sampled properly). Process CPU about 0.19 cores either way. Memory over 5 minutes showed no growth on bale.24 or bale.25.
Follow-up (0.1.480): Hable on the same frame 0/3/56/149/198 sat 0.62 (darker than BT.2390 and the
server, so BT.2390 stays the default). An HDR10+ 1080p HEVC title (base layer, dynamic metadata
ignored) with BT.2390: 0/9/32/147/164 sat 0.62 vs the server's 0/9/32/149/166 sat 0.61. An SDR 10-bit
HEVC MKV with the switch on logs `Bale tonemap: request ignored; not a D3D11 10-bit PQ stream.` and
plays unchanged. 4K is untested: no 4K HDR10 HEVC file in the library takes the FFmpeg route.
This evidence informed the console-tone-mapping default described above.
4K (0.1.481, 2026-11-14): a Dolby Vision profile 8.1 HEVC MKV, 3840x2160@24, via the new base-layer
claim with `hdr pretend`. System decoder: decodes cleanly with the RPU NAL units left in, real time,
0.155 cores. `decoder=auto tonemap=bt2390`: active at 3840x2160, real time, 0.13 cores, clean
picture. GPU 3D engine (20 samples one second apart) 32.0 % with the pass vs 12.2 % on d3d11va
without it, about 20 points, i.e. about 8.3 ms of GPU per 4K frame including the slice copy (system
decoder alone: 7.9 %). That fits a 24 fps frame (41.7 ms) comfortably.
4K VP9 (0.1.481): a VP9 profile 2 10-bit HDR10 MKV, 3840x2160@23.976, 28.7 Mbps, `hdr pretend`,
original_http. System decoder: real time, 0.17 cores, but the media type Media Foundation receives has
no colour attributes at all. VP9 carries no colour signalling of its own (unlike HEVC's VUI/SEI), so
on an HDR TV the system VP9 path likely presents PQ as untagged and sends no static metadata; this is
unverified without an HDR display. The fix belongs in the fork: tag compressed video media types
from the container. `decoder=auto tonemap=bt2390`: vp9_d3d11va decodes it, the pass runs at
3840x2160 in real time (0.28 cores, 3D engine 31.7 %), and the picture is clean with full contrast.
App memory for this file is 1.2–1.3 GiB (vs 0.6–0.7 GiB for 1080p HEVC).
A 4K HEVC Main10 MKV that looked like HLG reports transfer 14 (BT.2020 10-bit, the SDR curve) and
primaries/matrix 9 in its container (`ffmpeg-tune colorinfo=on` log): wide-gamut SDR, which silo-server
correctly calls `sdr`. Neither the server nor Bale converts BT.2020 SDR to BT.709 on direct play, so on
a BT.709 display its colours are slightly undersaturated (minor, later).
Console check (0.1.502): with `ffmpeg-tune colorinfo=on` alone, HdrSupport Automatic withholds the
BT.2020 primaries on this SDR display, so the picture is identical. With `colorinfo=on hdr=on` the media
type carries matrix BT2020_10, transfer 2020 and primaries BT2020, and the picture is still unchanged
(saturation 0.166 in both). Windows' pipeline doesn't gamut-convert BT.2020 SDR to BT.709 here, so the fix
would be an "SDR BT.2020" branch in Bale's GPU pass (linearise, BT.2020→BT.709 matrix, gamut clip,
re-encode), on the d3d11va route like the tone map.
Correction (0.1.506, wrapper bale.28): that title is actually HLG. Its HEVC stream signals transfer 18
(ARIB STD-B67) with BT.2020 primaries/matrix, while the MKV container tags transfer 14, which is what
silo-server reads (`range=sdr`). The tone-map stage logged `apply frame transfer=18 primaries=9 matrix=9
full_range=0` and bale_gpu refused it (HLG not in ABI 1's v1 set), so playback fell back to the server's
HLS remux. Next: an HLG branch in bale_gpu (transfer 18 is already in the ABI) and HLG in the fork's
eligibility. The BT.2020 SDR branch stays for genuinely SDR BT.2020 sources.

Done (0.1.509, wrapper bale.29): bale_gpu decodes HLG through the BT.2100 inverse OETF and OOTF at the
1000-nit nominal peak (75% HLG = 203 nits), then the PQ path; the fork lets transfer 18 through when the
container signals BT.2020. On the console (decoder=auto, tonemap=bt2390) the HLG frame plays direct and
looks correct: median luma 100 vs 65 and saturation 0.27 vs 0.17 against the untone-mapped default, with
highlight detail kept. A container that tags BT.709 over an HLG stream stays ineligible (not seen yet).

The default executor now arms that same stage for SDR-labelled 10-bit BT.2020 HEVC/VP9 originals
on SDR output, covering this container/bitstream mismatch without changing Silo's range claim.
The per-frame transfer chooses the HLG/PQ or true SDR branch; stats say console tone map.

Microsoft's media pipeline exposes no tone-mapping algorithm or parameter controls.
FFmpegInteropX's `SetFFmpegVideoFilters` is not a practical alternative: filters run on the CPU,
this build has no zimg/zscale or libplacebo, and Xbox offers no usable OpenCL/Vulkan path for
`tonemap_opencl` or libplacebo. The configure log's `vulkan=yes` is not Xbox runtime evidence.
The normal system-decoder HEVC route never exposes decoded frames to FFmpeg filters. The
production console-tone-map route instead uses d3d11va textures directly in Bale's GPU shader.

Before an HDR10 direct-play mount (including progressive remux with an unchanged HDR picture),
Bale requests a non-stereo PQ HDMI mode with `HdmiDisplayHdrOption.Eotf2084`. It keeps the current
resolution/refresh when available, otherwise chooses the smallest supported resolution at least
as large, then the closest refresh rate. Media modes are capped at 60 Hz: Microsoft's Xbox
guidance explicitly excludes 120 Hz for media playback, even when that is the desktop mode. Server-validated HDR10 base-layer playback of HDR10+ /
legacy unknown-range sources switches the same way. The default production behavior still preserves
resolution/refresh; the debug-only content-matching experiment in section 6 combines the PQ and
refresh selection in one request. HDR10 direct play switches HDMI to HDR and restores the default afterwards: Back,
end of playback, error, replan to transcode, page unload/navigation and app suspend all restore it.
Restore failures log only a boolean and retain restore authority for the next teardown attempt.

A false/throwing switch request, no eligible mode or lost display uses the existing **single**
failure-recovery replan before opening media. The request withdraws all global/output/per-delivery
HDR claims, sets display evidence to unknown, and asks for server tone mapping at the same source
position with the same selected tracks and attempt identity. This is an output failure, not a codec
failure: working decoder claims stay intact. A replacement that still requires HDR, or a failed
recovery, shows the normal error/Retry rather than knowingly sending HDR as SDR.

The manifest declares the restricted `hevcPlayback` capability required for Xbox HDR10/4K.
This opts into the 3.25 GB media memory budget and prevents simultaneous app/game execution:
launching a game suspends/closes Bale, and launching Bale waits for a game to close. It does not
broaden the measured codec/resolution claims above or add a background-music feature.

References supplied by the owner:
- [Microsoft: 4K video playback for UWP apps on Xbox](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/hevc-xbox)
  documents the manifest flag, HDMI switch/restore APIs and media refresh-rate restrictions.
- [Microsoft: supported media type strings](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/supported-play-type-strings)
  describes `ProtectionCapabilities.IsTypeSupported` decode/display queries as a future source of
  bounded evidence; it is not proof of actual playback. Audio `codecs=ec-3` decode support is
  distinct from an endpoint's `audio-endpoint-codec=DD+JOC` support. The endpoint feature is
  Media Foundation-only, not supported by WinRT query APIs. No new passthrough claim is made.

**Untested on real HDR hardware so far.** Pure mapping, selection, serialization and HDR-claim
withdrawal have Core tests, plus output failure/restore tests using an HDMI stand-in; Windows CI
builds both debug and production Native AOT packages.

### 4K SDR downscale on smaller displays (Xbox MF leak, 2026-11-17)

**Symptom.** Repeated 4K plays in one Bale session crashed the app at about open 22–26 (hardware
decode, engine or MediaPlayer). Crash dumps: `EXCEPTION_BREAKPOINT` in the Xbox D3D12 driver
`umd12ddi_arden.dll` (+0x73cda, +0x6f162, +0x69ba4), usually on MF's renderer thread
RTWorkQ → `mfsvr` (Simple Video Renderer) → `msvproc` (video processor) → d3d11 → d3d11on12 →
D3D12Core → driver. One dump was a stack overflow on the same path.

**Root cause.** On Xbox, MF's video processor leaks process-level driver state on every open in which
it scales **4K SDR (BT.709)** video down to a smaller display. It is a count, not memory (a run of
failed opens peaking at ~180 MB still died at 26), and it survives D3D11 device destruction. The
breakpoint fires in whoever allocates next, so `msvproc` or FFmpegInteropX appear as victims.

**Evidence** (all on the 1080p SDR TV, 40 opens per pass; the raw dumps and logs were not kept):

| What MF's video processor received | Result |
|---|---|
| 4K HDR passthrough (tone map off), d3d11va or the system decoder | 40/40, peak ~0.45 GiB |
| 4K tone-map output, NV12 or P010, any fork variant (pool binds, no Flush, no colour attributes) | died at 22–26, peak ~1.2–1.3 GiB |
| bale_gpu tone map alone (`tonemap-churn`, no MF/FFmpeg) | 40/40 |
| Fork stage without bale_gpu (mask 8) | died at 24 |
| Synthetic 4K SDR HEVC 8-bit, system decoder, engine present | died at ~30 |
| A 4K VP9 10-bit SDR film, system decoder, real player | died at 24, peak ~1.1 GiB |
| Synthetic 1080p SDR HEVC, system decoder, engine present | 40/40 |
| 4K SDR, engine frame-server mode into a native 3840x2160 texture (no downscale, no mfsvr) | 40/40 |
| **Tone map with bale_gpu area downscale to 1920x1080** | **40/40**, peak ~1.08 GiB |
| **Automatic sizing (no debug switch)** | **40/40** |
| **That 4K VP9 SDR film on the SDR downscale route** | **40/40**, peak ~1.0 GiB |

Ruled out on the way: bale_gpu (churn 40/40, self-test and context-state switches made no
difference), leaked D3D11 devices (the device marker shows every device destroyed), the fork's output
pool (5–7 textures per open), bind flags, per-frame Flush, NV12 versus P010 (P010 SDR also died at 23),
codec and decoder. Windows on Xbox has no HDR→SDR tone mapper to fall back on.

**Fix (default since 4535a71 + ab84dd3, wrapper 2.1.0-bale.40).** MF never scales 4K SDR itself:
- *HDR on an SDR display* (tone-map route): when the video is larger than the current HDMI mode in
  either dimension, Bale passes `bale_tonemap_output_width/height` = the display size; the fork fits
  the picture (aspect kept) and bale_gpu tone-maps and area-downscales in linear light to P010
  (`player: tone map output fits WxH`, fork `Bale tonemap downscale 3840x2160 -> 1920x1080`).
- *Plain SDR larger than the display* (`console_downscale` route in bale-core `route.decide`):
  hardware HEVC/VP9 SDR originals with no HDR, DV or HDR10+ go through d3d11va and the same stage's
  BT.709 scale-only pass (stats: `ffmpeg d3d11va + console downscale`). The fork treats unspecified
  colour tags as BT.709 for video ≥1280x720 (owner-approved); other explicit tags are declined. If the
  stage declines a file, the guard rejects the unmarked output and the same plan remounts **once** on
  the system decoder without a server replan (`player: console downscale declined`).
- The fork marks the stage's media type with `{b41e6a52-3c9d-4f0b-8e7a-5d2c1f9a0b37}` = 1;
  `FfmpegVideoOutputGuard` accepts P010 SDR only with that mark (a declined stage can pass P010
  through with BT.709 container tags).
- Gates: wrapper ≥ bale.38 (tone-map sizing) / bale.39 (SDR route), and bale_gpu's
  `bale_tonemap_output_formats` bits (DOWNSCALE; plus INPUT_NV12 and SDR709 for the SDR route).
- On a 4K display nothing changes: the sizes match, so there is nothing to scale.
- *Software frames* (phase B of [software-decode.md](software-decode.md), wrapper bale.80+, 2026-11-24): the fork runs
  the same stage on FFmpeg software frames (swscale into a staging texture, then the stage), so software H.264/HEVC/VP9
  routes take the downscale and the tone map too (stats: `ffmpeg software + console downscale`). A software frame
  above 1080p plays only through it or on a display known to fit it; after a declined stage the remount refuses such a
  route, so the replan transcodes instead of handing MF 4K SDR. Console checks pending (the 25-open leak check is in
  software-decode.md "Verify phase B on the console").

**Do not undo:** do not hand MF 4K SDR on a smaller display again (removing the size keys, sending
SDR 4K straight to the system decoder, or letting the guard accept unmarked P010). If a new route
produces SDR larger than the display, give it the same display-sized stage. Untested: a real 4K
display (frame-server mode skips `mfsvr`, so "4K SDR without downscale is safe" is probable, not
proven), and whether the remaining ~0.6 GiB above HDR passthrough is MF's (see the memory note).

## Display resolution matching

A title can have several file versions (say a 4K remux and a 1080p encode). With the version
selector on Auto, the official apps pick the highest resolution whatever the TV
(`PlaybackVersionSelector.kt`, `DetailVersionSelection.swift`). **Bale deviates on purpose:** Auto
picks the version that best matches the connected display.

The rule, in Rust `formatting::select_version`:

1. An explicit version pick wins, as in the official apps. Otherwise the official Edition rule
   (`DetailVersionSelector.kt`, 2026-11) picks the edition: the viewer's Edition pick, else the
   last played edition (`last_edition_key`, then the edition of `last_file_id`), else the edition
   chosen by name first (unnamed or standard, then theatrical, then any other cut; Android `e15879514`)
   whose Auto file compares best within that class. History picks only the edition, not the file, except
   a later part of a multi-part item in progress. Display matching below ranks inside that edition.
2. On Auto, the display's height is the height of its largest supported HDMI mode:
   - the best version at or below that height that a decode claim admits (so it plays as it is);
   - else the best version at or below that height (the server transcodes it);
   - else the smallest version above it, preferring one a decode claim admits.
   "Best" keeps the server's order: resolution, then HDR, then file size (no bitrate). A file of
   unknown resolution is picked only when no file's resolution is known.
3. A 4K file is still picked when the display is 4K and the decode claims admit it, and when it
   is the title's only version.
4. Quality "original" / "source" / "max" and the resolution caps ("720p", ...) use the official
   rule: the best file at or below the cap, else the closest above it.
5. If the display modes can't be read, Auto is the official highest-first.

Why: on a 1080p TV the 4K version costs several times the bandwidth, and on this console often a
server transcode as well, for a picture the TV can't show. The 1080p version of the same title
plays directly. It is on by default with no switch yet; the toggle arrives with the 0.2.x Settings
menu, so a cinephile who wants the highest-quality file every time can turn it off. Off leaves
`DisplayVersionMatch.Current` null, which is exactly the official behaviour.

**Codec claims stay decoder-based.** The capabilities sent to the server say what the console can
decode and never shrink to the display; the display's size lives only in this version choice. The
choice reads the same production decode claims the player sends (`PlaybackClaims`), so the Detail
readout names the file the player will ask for. The hardware claims follow the decoder probe, so
on a Series console a 4K TV gets a title's 4K HEVC version and a 1080p TV its 1080p one. The
debug-only claim overrides stay in `PlayerPage` and are not seen by the matching.

`PlaybackClaims.RefreshVersionMatch` sets the match on the UI thread at launch, once the window
is active, and again each time a Detail page opens, since the TV can change. The launch call also
starts the decoder probe on a pool thread; the match is set when it finishes. The safe log is
`version match: display=<height>p claims=<count>` or `version match: off (no display modes)`,
written when it changes. This is separate from phase 6's display *mode* matching below, which
switches the HDMI mode to fit the content and logs `display match:`.

Core tests cover the rule and the claim bounds; the Xbox read has tests with an HDMI stand-in.
**Not yet verified on the console.**

### What the server decided

Bale's choice is only the file it asks for. The server can answer with another version of the same
edition: when the requested 4K file would need a transcode, its media-version fallback
(`playback.prefer_lower_version_transcode`, on by default; silo-server
`docs/architecture/playback-protocol-v3.md`) serves the lower qualities from a lower-resolution
version. A 4K Dolby Vision pick on an SDR display then plays the title's 1080p H.264 file as it
is. The plan says so in `requested_media_file_id` / `effective_media_file_id`, and two diagnostics
show it:

- **Log**, one line for every plan the player mounts (the start, the failure replan and each seek
  reanchor), from `PlaybackPlanLog.Describe` in Core:
  `player: plan delivery=original_http reason=quality_device_limit requested=<id> effective=<id>
  quality=1080p warnings=<code>,<code> transformations=<name>,<name>`.
  Empty fields are left out. Every value is a protocol id held to Rust's `playback_stats::metadata_id`
  (ASCII letters, digits and `_-.+ `, at most 160 characters); anything else is written as `?`.
  Warnings give their code, never the message; transformations their name. A list shows eight
  entries, then `+N`. The stream URL, grants, headers and source details are never written.
- **Stats**, in the **Delivery** row after the delivery and its `decision_reason` text
  (`PlaybackStats.DescribeDecisionReason`): `Direct play · 1080P version instead of 4K · DV`.
  The names are the Detail readout's (`version_labels::compact_label`) for the two
  files in the title's versions. Two versions with the same label read `other 1080P version
  played`; a file that isn't in the versions, or has no usable label, reads `other version
  played`. No note when the two ids match or the plan names no requested file.

An **explicit** Detail version pick now also gets a five-second, non-blocking player notice when
the effective file differs. Auto stays quiet even though Start resolves its file id. The timer
starts when the mounted picture is ready, never during loading; seeks/recovery of the same file
do not repeat it. This uses Android TV's `TvPlayerNoticeOverlay.kt` informational surface
(top/start 32dp, blue 92% background, 16dp corners, 480dp maximum, info icon and TV-scaled 18sp
text), with no focus or dismissal action. Android currently identifies alternate versions in
`TvPlayerHud.kt`; Apple's `PlayerSettingsSheet.swift` shows plan reasons/warnings in diagnostics.
Neither has a dedicated automatic version-substitution notice to copy.

The notice (bale-core's `version_notice.rs`) compares the explicit selection with `effective_media_file_id` (older
plans can use `source.media_file_id`), and uses only numeric resolution facts in its message.
For example, a 4K AV1 pick above the captured decode claims reads “Playing 1080p — this console
can't play the selected 4K version directly.” A known bandwidth cap, connection limit, device
limit or chosen quality gets corresponding wording. Otherwise it says “Playing 1080p instead of
the selected 4K version.” The server's `planAlternateVersionV3` returns the successful version's
decision reason, not the discarded refusal about 4K transcoding being disabled or another
version serving this quality. Bale therefore cannot attribute every substitution to that server
policy and uses neutral wording when the cause is absent. Warning messages and arbitrary labels
are never echoed. Playback continues without waiting for the notice. Console verification is
left to the lead; Core tests cover detection, wording, expiry and duplicate suppression.

## Phases

Each phase ships on its own, is verified on the console and is ticked here.

### 1. Playback session (Core, testable on Linux)
- Add the `/api/v2/playback/*` paths to `scripts/generate-api.sh`: `capabilities`, `start`,
  `{id}/progress`, `{id}/stop`, `{id}/replan`.
- `PlaybackStartRequestV3`, following the official model:
  - file id, profile id, attempt id, start position
  - audio/subtitle track from the Detail selectors
  - `client_capabilities` and `client_playback_context.deliveries`: original_http / progressive /
    hls with containers, video codecs, `audio_decode_codecs`, `audio_passthrough_codecs`,
    max channels, HDR details
- A capability builder fed by the probe results, replacing the static `XboxAudioCapabilities`
  baseline.
- Progress, the official way:
  - a sequenced writer: increasing `sequence`, `installation_id`, `stop_id`
  - positions recorded every 10 s (`POSITION_RECORD_INTERVAL_SEC`)
  - a final position on stop
  - a small durable journal, so a crash still reports the last position next launch
    (`SequencedPlayback`'s `PlaybackJournalEntry`)
- Exercised against the server under the **Bale Test** profile only.

### 2. Bare player screen
- `PlayerPage`: full screen `MediaPlayerElement`, opened from Play / Resume on Detail.
- Loading spinner and error notice (`TvPlayerNoticeOverlay.kt`). The `MediaFailed` reason goes
  to `replan` for one server-side fallback before the error shows.
- Back stops playback (stop + final position) and returns to Detail with focus restored.
- Verify: plays direct and transcoded titles, resume point lands, Detail shows the new progress.

**Done, verified on the console (0.1.215, Bale Test profile):**
- **Transcoded HLS** (`?st=` stream token) plays, and so does **direct MKV** (`original_http`, 1080p EAC3). Direct play keeps real time: 15.04 s of source per 15 s.
- **Resume** lands 7 s early (`PlaybackStartPosition.kt`). Start Over starts at 0.
- **Back** stops playback and restores focus to Resume / Start Over. The Detail label refreshes, e.g. Resume 14:38 → 15:20.
- **Spinner** follows `PlayerSpinnerVisibility.kt`: 500 ms show delay, 500 ms minimum.
- **Playback failure:** a fault triggers one `replan`, then the error notice with Retry focused. Retry resumes at the failed position with no rewind (`TvPlayerViewModel.kt` `retry()`).

Things learned on the way:
- **Server:** it only stores a resume point at ≥ 5% of runtime.
- **Direct-play evidence:** the server needs `video_decode` entries before `platform_attested` evidence allows direct play (Apple's `AppleDecodeCapabilities.swift`).
- **Range reads:** Windows' MKV source alternates read positions, so the range stream (`RustRangeStream`, range_stream.rs) serves 1 MiB blocks from a small LRU cache with read-ahead. With one request per jump, playback crawled.

### 3. Transport overlay (`TvPlayerScreen.kt`, `TvPlayerTransportCluster.kt`, `TvPlayerScrubber.kt`)
- Controls auto-hide after 5 s (`CONTROLS_AUTO_HIDE_MS`). Skip feedback shows 1.2 s.
- From clean playback:
  - Left/Right skip
  - Down opens the playback HUD
  - Play/Pause acts on the first press, consuming repeats
  - Menu opens the settings HUD on key-up (`TvPlayerRemoteKeyAction.kt`)
- With the overlay up, Left/Right move focus.
- Scrubber: focus enters scrub mode, Left/Right nudge the preview, Select commits. Chapter ticks
  and time bubble. Hold-seek (`TvHoldSeekIndicator.kt`, 300 ms threshold).
- Back: overlay first, then leave the player.

### 4. HUD (`TvPlayerHud.kt`)
- Tabs: Info · Stats · Video · Audio · Subtitles · Chapters (`visibleHudTabs`: Info and Video
  always, the others when they have data).
- Audio/subtitle switching mid-playback, as a local track switch or a `replan` when the server
  must re-plan.
- Chapters seek and close the HUD.

### 5. Up next and auto-play
- Next-episode card with a 10 s countdown (`NEXT_UP_COUNTDOWN_SECONDS`), auto-play-next setting.
- Watched state at the end, next episode becomes the series' Play target.

### 6. Display mode matching
- **Debug switch implemented; console HDMI verification pending.**
  `scripts/bale-debug.sh display-match [on|off|status]` (no argument = status) is memory-only,
  defaults to off and resets on restart. It is captured for the next playback attempt, never
  changes an open player, and is absent with `BaleDebugServer=false`. Production behavior is unchanged.
- Resolution follows Android TV's `HdrDisplayController.kt`: first exact video width/height, otherwise
  modes that hold the video, otherwise the largest modes. Refresh follows Apple TV / AetherEngine
  (owner, 2026-11-17; also Silolux's `DisplayModeMatcher`): only a whole multiple of the frame rate,
  first within 0.05% (23.976 vs 24 kept apart), then within 0.15%; the smallest multiple wins. With no
  fit, the refresh closest to the current one stays (24 fps on a 50/59.94 Hz TV keeps 59.94 Hz 3:2
  pulldown instead of switching to 50 Hz). Rates within 0.005 Hz tie, preferring 16:9 over DCI
  4096×2160, then the largest pixel area, then the current mode.
  Xbox candidates exclude stereo and anything above 60 Hz, even on a 120 Hz desktop.
- At mount, use the plan's frame rate (`PlaybackStats.ResolveFrameRate`; recipe/source for HLS)
  and output dimensions (source for original delivery, otherwise effective recipe with source
  fallback). Unknown frame rate/size skips matching and logs why; normal HDR10 negotiation remains.
  Direct HDR10 restricts the same selection to PQ and makes one `Eotf2084` request; other matched
  content requests `HdmiDisplayHdrOption.None`. `hdr pretend` still bypasses all HDMI changes.
- Equal current modes and repeated width/height/milli-fps signatures avoid redundant handshakes
  (the signature also includes HDR10 output). Requests share HDR's existing default-mode restore
  authority on Back/end/error/replan/unload/suspend, including retry after a failed restore. A failed
  HDR match uses the existing HDR-withdrawal replan; SDR matching failure does not fail playback.
- The safe log is `display match: content=<fps> <W>x<H> picked=<W>x<H>@<Hz> switched=<bool>`.
- **Console check (0.1.587, 2026-11-17):** the switch works: `content=24 1920x1080 picked=1920x1080@50
  switched=True`, then `restored=True` on leaving. The owner's display only offers 1080p@59.94,
  1080p@50 and 720p@50 (no 24 Hz; Xbox Settings → TV & display options → Video modes → *Allow 24 Hz*
  controls that). Without an integer multiple, the selector (like `RefreshRateSelector.kt`) takes the
  closest rate, so 23.976 fps goes to **50 Hz** (uneven 2:2:…:3 cadence) instead of 59.94 Hz (even
  3:2 pulldown). **Decided (owner, 2026-11-17):** follow Apple TV / Silolux: switch only on a
  whole-multiple refresh (tight tolerance, 23.976 vs 24), otherwise stay on the current mode.
  Debug Stats / `where` add **Display mode**, reading current HDMI timing and active HDR/SDR rather
  than treating PQ support as active HDR. **Later:** the Match Content Frame Rate Settings row and
  mid-playback video-size/frame-rate notifications, as in `TvPlayerScreen.kt`.

### Later
- Shuffle, trickplay thumbnails. (Intro/credits skip: docs/player-controls.md step 6, 2026-11-25.)
- Subtitle search. (Styling: Settings › Subtitles' appearance draws text sidecars since 2026-11-25, `SubtitleTextStyle` →
  `bale_sub_overlay_load_text_styled`; ASS keeps its own styles; image subtitles' size and position are not applied yet,
  docs/parity-backlog.md.)
- Watch Party.
- Audiobooks.
- **Software decode fallback for H.264 / HEVC / VP9** (owner, 2026-11-24). **Phase A is in release** (2026-11-24,
  console-checked on 0.1.768): what the console's hardware decoder can't take (this console: H.264 stops at 1080p,
  `H264_VLD_NOFGT NV12 1080p`; H.264 High 10/4:2:2/4:4:4, HEVC RExt/12-bit, VP9 profile 1/3) decodes in FFmpeg software
  inside the console-measured 1080p envelopes (4:2:0 H.264 High 10 and 12-bit HEVC up to 60 fps, 4:2:2/4:4:4 up to 30
  fps; 0.8-2.1 cores, 0 missed frames), claimed as bounded software entries and checked per mount by the route
  (`route.software_fallback`); everything else is refused and the replan withdraws the codec, so the server transcodes.
  **Phase B is in Bale** (2026-11-24, wrapper bale.81): software frames go through the console stage (fork bale.80;
  threaded conversion bale.81), which adds 8-bit H.264 up to 4K30 at 50 Mbps (only through the stage's downscale or on a
  fitting display) and the console tone map for HDR software video on SDR TVs. Phase B console-checked on 0.1.769
  (2026-11-25): 4K30 through the stage 1.6-2.8 cores, ~400 MiB less than MF scaling, 25-open leak check passed, HDR
  software tone-mapped. Left: a library title end to end through Silo. Research,
  envelopes, what the server plans per case and the console checks: [software-decode.md](software-decode.md).

## Playback resource lifetime

Production rule: **player off-screen → release; background/suspend → trim**. A new mount lazily
creates its video presenter, MediaPlayer, subtitle device/swap chain. There
is no periodic trim, collection or cache purge during playback or foreground browsing. The Core
`PlaybackResourceLifetime` lease prevents a late shutdown from trimming a newer player.

The lifecycle audit found these ownership paths (code evidence, not a console heap capture):

| Owner | After the old teardown | Release rule |
|---|---|---|
| `Mount.Item.Source` | FFmpeg `CreateMediaPlaybackItem` creates a MediaSource; Bale closed the FFmpeg wrapper but never explicitly closed this source. Native/HLS mounts also retained their disposed wrappers in mount fields. | Close the item source as well as the wrapper and clear every mount reference, including tracks, observers and streams. |
| XAML video presenter | `SetMediaPlayer(null)` detached the explicit player, but its MediaPlayerElement remained in the page. PageFrame keeps an outgoing page during its 500 ms fade. | Remove the presenter on teardown; recreate on mount. Player navigation cache is explicitly disabled. |
| FFmpeg / MF | Wrapper Close stops decode-ahead, clears sample providers/upload pools and drops its device-manager references. Driver allocations had no Trim call. | Borrow the MSS renderer device at Starting (also for system-decoder HEVC, before end-of-media can close the source); detach that observer, then ClearState / Flush / IDXGIDevice3::Trim after middleware Close, and release the borrowed device. Native/HLS renderer devices are OS-owned and not exposed by MediaPlayer; their source, player and XAML presenter are closed/detached. |
| Subtitle overlay / PGS | Overlay destruction already joined its worker and detached the swap chain. PGS windows are scoped CPU data; the overlay owns bitmap textures/queues. | Keep that destruction, detach the panel before worker GPU teardown, unbind resources and trim the private D3D11 device after its textures/views drop. |
| NativeFrameDelivery | Debug-only: Dispose requests stop and joins up to 1 s; the worker destroys the native observer even if the join times out (with the frame log on, after a last drain and write). No sample survives its callback. An engine observer's clock is emptied when the engine session closes. | Unsubscribe/dispose before source Close and clear the mount's observer fields; a late worker owns its remaining cleanup. |
| Grain | Each wrapper provider owns its `bale_grain_gpu` handle and frame textures. The zero-copy handles, heaps, landing textures and `ZeroCopyRuntime` were removed on 2026-11-27. | Normal wrapper Close destroys the grain handle; the trim after Close releases the driver's idle memory. Registries hold only Weak references. |
| Other caches/devices | PlaybackSessions caches client/reporting services, not GPU objects. HardwareDecodeProbe caches only its report. Rust engine devices exist only during debug probes. Artwork keeps up to 48 decoded logos. | Trim short-lived probe devices before final release; drop the logo cache on background/suspend and player entry, including ignoring late cache insertions. Keep disk artwork and the OS-owned XAML compositor; `UiResidency` now clears decoded model/visible sources and Composition art/shadows on background and underneath the player (see `docs/ui-memory.md`). Release DisplayRequest and restore HDMI as before. |

`App.EnteredBackground` and `App.Suspending` take deferrals, release decoded UI sources/surfaces,
shut down an on-screen player using the same idempotent path as `PlayerPage.OnSuspending`, then
retire idle native resources (UI release precedes Trim; see `docs/ui-memory.md`). A quick foreground
return suppresses stale app-wide cleanup. A return to the app closes the stopped player to the page it was opened from (behavior-spec PL-8, 2026-12-23; before, it showed Retry). The
existing post-close GC pass remains a backstop for unreachable WinRT wrappers, not a substitute
for native Close/Trim. See Microsoft's [suspend guidance](https://learn.microsoft.com/en-us/windows/uwp/gaming/how-to-suspend-an-app-directx-and-cpp)
and [Trim ordering](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_3/nf-dxgi1_3-idxgidevice3-trim).
Lifecycle ABI 1 is additive: existing GPU/frame, subtitle and grain ABIs are unchanged.

Under DEBUG_SERVER, `scripts/bale-debug.sh mem` still prints the actual App memory and Xbox
general-heap/graphics accounting, plus `Playback resources: idle releases=… trimmed=… owned D3D11=…`.
`trimmed` counts completed DXGI Trim calls, not freed bytes; `owned D3D11` counts registered native
device owners (not OS compositor devices). Teardown logs distinguish renderer device availability;
missing device access is reported, not silently presented as a successful renderer trim.

Console verification (parent; no console test performed by the implementation agent):

1. Install the normal push-CI build. Fresh launch, navigate to Detail without playing, wait at least
   20 s after the last real input, run `scripts/bale-debug.sh mem`, and record the baseline. Suspend
   Bale by opening the other app and record its GPU timings at the same idle/input offset.
2. Return to Bale, play a 4K system-decoded HEVC item for 30 s, press Back, run
   `scripts/bale-debug.sh wait page Detail`, wait the same 20 s, then `scripts/bale-debug.sh mem`.
   Expect App memory to fall toward the fresh ~70–100 MiB, `owned D3D11=0`, increased `trimmed`, and
   a mount release log with `renderer_device=released` for an FFmpeg/MSS route. Do not use `mem gc` as the
   acceptance condition. It is a diagnostic only if memory remains high.
3. Open the other app to background/suspend Bale. Its GPU timings must match the fresh-Bale
   baseline (previously ~18.8 ms busy / ~1.4 ms inter-prediction, rather than ~50.6 / ~19 ms).
   Repeat several playback/Back cycles: Detail memory must not accumulate.
4. Repeat with native MP4/HLS, AV1 8-bit and 10-bit (HDR where available), text subtitles,
   embedded bitmap subtitles and windowed PGS. Check seek/reanchor, Back, replay and background
   while playing; Resume after the return must recreate playback/subtitles correctly. During 30 s of
   uninterrupted visible playback the idle-release/trim counters must not advance. Foreground
   browsing and artwork/focus navigation should retain their usual responsiveness.

## Testing rules
- Every server write (progress, watched, track picks) runs under the **Bale Test** profile.
- Drive the player with `bale-debug.sh key/press` and check it with `where`, `wait` and
  screenshots.

## PGS sidecars on packaged playback

`player_subtitles/drawn.rs` (native/bale-core) accepts the server's `render`/`.sup` artifact. Original HTTP continues
using the FFmpegInteropX stream-index sink (wrapper 0022, unchanged). HLS and progressive advertise
`embedded_bitmap`; silo-server `subtitle_policy_v3.go` gates that boolean to embedded PGS. Neither
external bitmap sidecars nor DVD/DVB extraction is claimed. `sidecar_bitmap` stays false. This
removes a PGS-only burn-in requirement from an otherwise remuxable route; video or audio conversion
required for other reasons is still the server's decision.

`pgs_schedule.rs` requests `windowed=1&position=…&duration=180`, starting 30 source seconds before
the current position, and refreshes 45 seconds before coverage ends. The server defaults to a full
track without that opt-in. Its positioned extracts retain source PTS (`-copyts` with container-start
correction); the client must fetch again outside coverage. The cache can warm a full extracted
track in the background, then slice future windows from it. Bale limits each binary response to
16 MiB and each decoded window to 64 MiB of indices/palettes and 4096 events, and serializes native
decodes. An overlapping window may carry one still-visible picture if extraction starts inside
a long display set; retained indices stay bounded by the new window plus that one picture.
Parsing/fetching never runs on the UI thread. A failed window logs a fixed stage/HRESULT
and retries after 10 seconds without changing the playback plan.

Rust `subs/pgs.rs` handles PCS/WDS/PDS/fragmented ODS/END, PAL8 RLE, limited-range BT.709 (SD:
BT.601), palette updates, forced flags, cropping and clears. Synthetic fixtures contain only small
hand-authored segment structures. The bitmap ABI remains version 1; subtitle overlay ABI is 3.
A decoded handle is committed atomically only after mount and request checks. Retained windows
survive backward seeks; leaving coverage clears the previous picture while fetching. Source time
comes from the mounted `PlaybackTimeline` via `SourcePosition`, so resume, Start over and reanchor
origins are applied once. Paused seeks refresh too. Remounts cancel old requests, unbind with token
0 and fetch/rebind under a fresh token. A window's final cue cannot outlive its coverage.

Console validation (owner-run; implementation deliberately performs no console actions):

1. Set `scripts/bale-debug.sh delivery hls`. Select an embedded English PGS track on a source whose
   video/audio HLS route can remux. Expect `server_remux_hls`, subtitle `mode=render` with a `.sup`
   artifact, and `player: subtitles mode=render format=sup windowed=1` in the log. No subtitle-only
   video transcode. `scripts/bale-debug.sh suboverlay stats` should show queued events and images
   during an authored cue.
2. Watch past three minutes (a window rollover). Use `key l` / `key j` for forward/backward skips;
   use `seek <source-seconds>` to cross both window edges and the HLS origin. Check cue starts,
   clears, placement in letterbox bars, and no old picture after a seek. Pause and seek both ways;
   cues should reflect the landed source time and remain still until playback resumes.
3. Exit, Resume at a later source time, then exit and choose Start over. Confirm the opening cues
   return at their original times. Reanchor before the remux origin and repeat backward/forward.
4. Repeat with a route requiring video transcode for a separate codec/quality reason. It should
   retain `.sup`/render instead of adding PGS burn-in. Repeat with forced PGS selected through Auto
   (`show forced` and matching audio language), explicit PGS, and Off; check no stale overlay.
5. Restore `scripts/bale-debug.sh delivery auto` and verify direct MKV still uses the native
   embedded stream-index bitmap path. Repeat steps 1–3 with `delivery progressive` on a source the
   server remuxes (see "Progressive remux"); the same `.sup` windows follow its source clock.

## Progressive remux (`server_remux_progressive`), 2026-11-14

**Console check (0.1.518, forced with `delivery progressive` on a 1080p H.264 MKV):** plays on
`FFmpeg Progressive` after two fixes found on the console: a client transformation on a disabled
delivery made every forced start 422 (`2734a6d`), and `ForwardInputStream` (the C# adapter of the
time) zeroed the wrapper buffer's Length before reading its Capacity, which NativeBuffer ties to Length, so FFmpeg read 0 bytes
(`0.1.518`). Seeks (1800 → 1796.8, 300 → 299.0) and ±skips land within a GOP through seek_reanchor.
A 200 s pause resumed and kept playing on the same response (the server did not reap it). Not seen:
the `progressive reconnect reason=idle` log after a ≥60 s pause; the reopen did not fire, harmless
here but worth a look.

**Subtitles and the unforced route (0.1.518 console + bale-cli, 2026-11-14):** progressive gets every
selected subtitle as a server artifact drawn by Bale's overlay: ASS, SRT and SubRip→VTT text, and
embedded PGS as a windowed `.sup`. On the console, embedded ASS and PGS rendered on progressive, and
after reanchored seeks (paused at the plan's GOP-aligned source position) the frame and the
subtitle line matched direct play at the same position exactly. Embedded PGS on direct play shows
nothing at a seek target until the next display set starts (the cue in force across the seek is
not replayed); progressive's `.sup` window does not have that gap. Unforced: `bale-cli play-plan
--delivery remux` withdraws only `original_http`, as the audio-mapping replan does; the server chose
`server_remux_progressive` for all 182 directly playable home titles (180 container normalization,
2 AAC audio adaptation). With the original offered, none of the library's titles remux at all, so
in practice progressive is the recovery route, not a first choice.

Silo's planner ranks a copy remux's progressive delivery **ahead of HLS**
(`candidate_planner_v3.go` "Progressive before HLS"); until now Bale (like Android's
`PlaybackCapabilityDetector.kt`) declared it off, so every copy remux became `server_remux_hls`.
Bale now enables it. The server writes one fragmented MP4 (`frag_keyframe+delay_moov+default_base_moof`,
`-avoid_negative_ts make_zero`) from its `seek` origin and streams it as a single chunked 200
response with no byte ranges (`docs/playback-api.md` "Delivery", protocol v3 §4).

**What moves from HLS.** Every copy remux of H.264/HEVC/AV1 video that used to be
`server_remux_hls`: chiefly a container the original route doesn't claim (MPEG-TS/M2TS, AVI, …),
including when its audio is converted to AAC on the way (TrueHD/DTS/PCM, or more channels than
claimed), and the replan after an original whose selected audio track could not be mapped
(`audio_track_selection_failed` withdraws `original_http`). MKV/MP4 originals keep direct play.
HLS keeps everything progressive can't do: video transcodes
(codec, HDR tone mapping, bitrate or quality caps), the server's DV7→DV8.1 conversion (HLS only),
burn-in subtitles, `remux_execution=worker_only` servers, and every replan after a progressive
mount failed. Since 2026-11-16 (owner) VP9/VC-1/MPEG-2 and MPEG-4 Part 2 are claimed on both
packages too: FFmpeg reads them as it reads the originals. Console check on 0.1.554 (2026-11-16,
forced delivery, start at 600 s, a seek to 1200 s, screenshot): every package played with a clean
picture, VP9/VC-1/MPEG-2 on the system decoder (FFmpeg demuxer), MPEG-4 Part 2 in FFmpeg software.

| Source | Progressive remux | HLS |
|---|---|---|
| VP9 4K SDR | remux, playing 5.9 s, seek 2.8 s | remux, playing 6.6 s, seek 3.5 s |
| VC-1 1080p | remux, playing 5.6 s, seek 2.4 s | server transcode to HEVC (`quality_bandwidth_limit`, not a codec refusal) |
| MPEG-2 480p | remux, playing 4.4 s, seek 1.9 s | remux, playing 4.7 s, seek 2.5 s |
| MPEG-4 Part 2 480p (AVI) | remux, playing 5.7 s, seek 1.6 s | remux, playing 4.6 s, seek 2.2 s |

**Claims.** `deliveries.progressive`: containers `mp4`; the original's video codecs; audio `aac`, `ac3`, `eac3`, `mp3`, `flac`, `opus`, `alac` (the planner copies any
claimed codec into MP4 with no muxability check, and FFmpeg's MP4 muxer takes TrueHD/DTS/PCM only as
experimental, so those convert to AAC); the same HDR details and subtitle claims as HLS (sidecars
plus `embedded_bitmap` for `.sup` windows, no `native_embedded`); no validated claims or client
recipes; `features: ["progressive_range_refusal_v1"]`. `ffmpeg off` (`WithoutFallbacks`) withdraws
the delivery, because only FFmpeg can play it.

**Executor.** `RustProgressiveStream` (progressive_stream.rs) sends one GET **without any Range**
and accepts only a 200. A bounded pump (256 × 64 KiB = 16 MiB) reads ahead of the demuxer; when the demuxer stops
(pause) the pump stops too, which is what lets the server's stall window reap a long pause.
Its Rust `IInputStream` (`winrt_stream.rs`) hands it to
`FFmpegMediaSource.CreateFromInputStreamAsync`, FFmpeg's non-seekable AVIO (no seek callback, no size). Reads **never throw**: the wrapper's
`InputStreamRead` calls `ReadAsync(...).get()` inside FFmpeg's C read callback with no exception
handling. A transport failure, cancellation or disposal ends the data cleanly and sets `Faulted`;
only a clean end of the chunked body sets `Completed`. The route is always FFmpeg with the system
decoder (dav1d CPU output on D3D11 for AV1); Windows' own MP4 source needs a length and ranges. The remux
carries one audio stream, so the local audio ordinal is 0. MSS duration is unknown; the UI and
reporting use the plan's `source.duration_seconds`.

**Timeline and seek model.** The server resolves the keyframe before the request:
`stream_origin = timeline_offset = origin`, `player_start = requested − origin`, an open window
from the origin, `can_seek_anywhere=false` (`configureCopyRemuxTimelineV3`). FFmpeg cannot seek a
non-seekable input, so a progressive mount opens at **player 0** (the origin) instead of
`player_start` (`PlaybackProgressive.MountPlayerStart`); it starts at most one GOP before the
request, and its source clock is exact through the offset. `PlaybackSeek.CanSeekInMount` is false
for every progressive seek, so skips, `bale-debug.sh seek` and reconnects all use the existing
HLS `seek_reanchor` machinery in `PlayerPage.Seek.cs` (same plan id, route, session and tracks;
no failure budget). Progress, journal, transport chip, PGS windows and the subtitle overlay all read
`SourcePosition`, i.e. `origin + player clock`. Resume opens at the keyframe before the rewound
resume point; Start over sends explicit zero, so origin and offset are zero.

**Range refusal (409).** With the feature listed the URL carries `remux_range=refuse` (now allowed
by `PlaybackMediaUrl`), and a GET whose range starts past byte 0 is 409 before the remux starts.
Bale never sends such a range. If a 409 arrives anyway, `ProgressiveRangeRefusedException` makes
the mount reanchor once at the plan's source start ("reopen at the current position") and remount;
a second refusal takes the ordinary failure path.

**Lost connection (protocol §6.2).** An incomplete response is a transport failure, never the end
of the title. `MediaEnded` with the stream not `Completed`, or `MediaFailed` with it `Faulted`, on a
mount that showed frames reanchors at the current source position on the same route and plays on
(at most 3 times within two minutes). A mount that never showed a frame, a refused reanchor or a
replacement that does not open uses the ordinary single `failure_recovery` replan, which withdraws
progressive (`PlaybackProgressive.WithoutProgressive`) so the next plan is HLS. As on the web
player (`PROGRESSIVE_REMUX_IDLE_REOPEN_MS`), Play after a pause of 60 s or more reopens the stream at
the paused position instead of trusting a response the server may have reaped (stall window 180 s).

**Debug and stats.** `scripts/bale-debug.sh delivery progressive` forces it (see "Debug HLS
reproduction"). Stats show `Remux (…)` as delivery, `FFmpeg Progressive` as backend route, stream
bandwidth from the forward stream, `Stream reads: N B · forward`, and no `Stream waits`.

**Console test (lead).** Pick a title the server remuxes (an `.m2ts`/`.ts` H.264/HEVC file; an
MKV/MP4 original direct-plays, so forcing progressive there only tests the transport), `delivery
progressive`, then `play <id>`: the log shows
`delivery=server_remux_progressive`. Check RT/LT and `seek` land on
the reported source time (≤ one GOP early), Resume and Start over, a selected `.sup`/text subtitle
after each seek, a 70 s `pause` then `play` (idle reopen), and `delivery auto` (the same title
should now plan progressive without forcing).

## Connection speed test (Silo connection_speed_v1), 2026-11-14

Bale runs silo-server's connection speed test (design: buffering-quality, "Connection speed test").
- **Core:** `ConnectionSpeedMeter` implements the window arithmetic and passes every server probe
  vector (fixture copied from silo-server, AGPL-3.0). The reading rules, and when a test is due, are
  `connection_speed.rs` in bale-core.
  `PlaybackClient` reads `GET /playback/connection`, posts results, resets the learned limit and streams
  the probe (on this server's origin only).
- **Console:** Bale checks on sign-in, on return to the foreground and on a network
  change. An automatic quick test runs only when due, with no media active, in the foreground and on an
  unmetered link, and a 429 holds tests. Starts on an unmetered link declare `buffering_quality_v1` and
  send the highest current reading as a `probe` estimate. Replans never send an estimate, but repeat the
  start's `buffering_quality_v1` (`PlaybackProtocol.ReplanFeatures`), so the server keeps planning a track
  change or failure recovery under the connection's reading, as on the start.
- **Debug:** `bale-debug.sh speed [check|test]` and `bale-cli speed-test [quick|accurate]`, which prints
  per-window rates.

Console measurement against the owner's remote server, one connection (2026-11-14):

| HTTP stack | Accurate test |
|---|---|
| `HttpClientHandler` (old) | 17 Mbps |
| `SocketsHttpHandler`, OS default receive buffer | 188–201 Mbps |
| `SocketsHttpHandler`, 4 MB receive buffer | 249 Mbps |
| Desktop on the same path | 201–248 Mbps |

On UWP, `HttpClientHandler` is a much slower stack for a single connection. Since 2026-12-22 the test runs in
Rust (`speed_test.rs`, docs/rust-port.md), like all of Bale's requests. The remote route ramps over
about 2.5 s (1 → 4 → 10 → 24 → 51 → 186 Mbps per 500 ms window), so a quick test can read low on a
cold connection. It reports a lower bound when it reaches the target.

**Settings (2026-11-17, Windows build and console check pending).** Settings → Playback copies
`TvSettingsScreen.kt` / `TvConnectionSettings.kt` (`connection_settings.rs` in bale-core, `settings_page.rs` in bale-app):
- **Streaming**: *Lower quality when buffering* (`playback.buffering_quality_mode`, shown only when the
  server defines the key; a pick stores a profile_device value, "Use profile setting" deletes it) with
  its footer, then "Limited to 44 Mbps after buffering on Oct 17" with **Reset**
  (`DELETE /playback/connection/learned-limit`, then a reread; hidden in Never; focus moves up first).
  Until the first read of a launch lands, starts use the last mode this Xbox saw for the server and profile
  (`PlaybackSettingsFeed.Memory`, local settings under a hashed key), as the official apps keep it on the device.
- **Connection** (only with `connection_speed_v1`): *Connection speed* with **Test speed** / *Testing…*,
  the speed line (latest probe, else the playback sample as a lower bound, else "Not measured yet"),
  the Test speed answer (429 countdown, stop playback, failed, not saved), and "Auto plays videos up
  to N without converting them" (hidden on a metered link, and in Never while a limit exists). A
  metered link shows the note instead of the speed, Test speed and budget.
- Starts and replans send `learned_limit: ignore` in Never mode whenever they name
  `buffering_quality_v1` (`PlaybackProtocol.LearnedLimit`). The mode is read on sign-in, on return to
  the foreground and when Settings opens; a start never waits for it.
- **HDR on SDR TVs** (Bale's own group, owner's deviation, 2026-11-24): *SDR Brightness*, the console tone map's SDR
  white (see "Console tone mapping by default"). It follows Episodes. The former **Experimental** group (*GPU film grain*,
  2026-11-19) was removed on 2026-11-27 (owner: GPU grain only, no setting).
- Skipped from the official Streaming group (Bale has no honored setting behind them): Resolution,
  Maximum Bitrate, Audio Language, Dolby Vision / Profile 7 fallback, Match Frame Rate, Force HDR
  Passthrough, True Black Bars and the streaming footer that explains them.

The player's step-down (Ask first / Automatically, Restore quality) and `plan_summary` route events: see
"Buffering quality" below.

## Buffering quality (silo buffering_quality_v1, playback_plan_summary_v1), 2026-11-17

Bale lowers quality when playback keeps buffering, as silo-server's design
(`docs/design/2026-10-17-buffering-quality.md`) specifies and silo-apple implements; the pill and notices copy
`TvPlayerNoticeOverlay.kt`. Windows build and console check pending.

- **Core:** `BufferingQualityController` is a port of silo-apple's controller (stall tracker, trigger, the three modes,
  Restore quality, re-offer wait, no-lower cooldown, rearm, kept estimate, pills and plan summaries). The tests replay
  all 66 cases of the server's conformance vectors (`Fixtures/buffering-quality-v1-vectors.json`, copied unchanged), with
  and without `buffering_quality_v1`. Thresholds are the spec's: startup grace 10 s; a stall counts from 1 s; two counted
  stalls ending within 120 s, or one stall reaching 6 s, trigger; prompt and undo pill 10 s (15 before 12-26, as Apple TV); re-offer 120 s after an
  unanswered prompt; 300 s cooldown after a lowering that came back no lower; rearm 60 s after a replan that was never
  adopted; step-down estimate `floor(delivered × 7 / 10)`, nothing under 100 kbps.
- **Signals** (`BufferingSignals`, a port of silo-apple's BufferingSignalMapper): both backends report Playing /
  Buffering / Paused / Opening; the page hands the state over on every state change and on the 100 ms tick. Only a
  network wait is a stall: buffering after a seek (until playback runs), a pause, a remount of a plan that played (a
  quality or track change, a reconnect), a direct play's local audio switch (from the pick until playback runs
  again, at most 15 s; silo-apple, 12-08) and the end of the media never count; a start wait counts only with evidence
  (below). An outage (a broken progressive body, or a wait while no media byte arrived for 4 s, 15 s on HLS) is no stall
  and ends only when media data arrives or playback runs.
- **Local audio switch, in place** (wrapper 2.1.0-bale.100, release default 2026-12-08): a direct play of the original
  opens with `bale_audio_switch_in_place=1`, and a mid-play pick in the playing track's codec, channel layout and bit
  depth is fed into the stream Media Foundation already plays (no MF switch, seamless on the console for E-AC-3, AC-3,
  DTS, TrueHD and FLAC); a different format falls back to the MF switch (about 1 s). The wrapper keeps about 15 s of
  each unused audio track (a few MB each, sized against the 3328 MiB app memory limit). Debug A/B:
  `ffmpeg-tune switchinplace=off`. Decisions and failed routes: `docs/playback/audio-switch.md`.
- **Throughput** (`PlanThroughput`, silo-apple's `UpstreamReadMeter`): the range/progressive transports' body bytes in
  windows of about a second, each window that saw bytes charged its whole length (a lower bound), per plan, once 1 s of
  receiving time has accumulated, 100–1,000,000 kbps. It is the summary's `throughput_kbps` and, off HLS, the
  controller's reading. Omitted for a plan that played across a network change.
- **HLS reading** (`SegmentThroughput`, 2026-11-25): Silo answers a transcode segment only once its encoder has written
  it, so a clock that runs while the request waits reads a slow encoder as a slow link. The Rust HLS reader times each
  segment body inside its reads (`progressive_stream.rs`, `Transfer`; Apple times server HLS on its relay per segment,
  `3709c5fb`): the body's first read (which waited for the server), the time before and between bodies and the pump's
  pauses on its full 16 MiB buffer never count, and a body with under 1 s of receiving counts nothing. Apple times
  first byte to last; Bale counts only time inside the reads because its pump stops mid-segment when FFmpeg is not
  reading, and a span would then read FFmpeg's pace as the link's. It is HLS's evidence and the lowering's
  `observed_throughput_kbps`, never a `throughput_kbps` sample (Apple sends none on server HLS, and the server keeps the
  highest sample as proof of what the link carries). Omitted across a network change too.
- **Slow-link evidence** (silo-server `f503d7e`, Android `878c972c4`, Apple `3709c5fb`, 2026-11-25): the plan's reading
  below its delivered bitrate. A wait before the first frame counts only with it. Every Auto lowering (a trigger, a
  missed start deadline, Lower quality on the prompt), before and after the first frame, carries
  `bandwidth_estimate_source: observed_rebuffer` with the reading as `observed_throughput_kbps` only with it, and drops
  both when the reading is gone by the time the request is built (a network change; `WithEvidenceAtSend`). Otherwise
  the step-down estimate goes alone: the server plans under it and learns nothing, since a stall can be the server's own
  work (a slow encoder, subtitle burn-in, a node starting). Not ported: Apple's veto by the device's own receive count
  (it guards a second reader of the source sharing the link; Bale reads a source through one stream and has no
  interface counter).
- **Modes** (`playback.buffering_quality_mode`; a server without the key runs Automatically): *Automatically* sends a
  `quality_change` replan with `quality_preference: auto` and the step-down estimate (with `observed_rebuffer` and
  `observed_throughput_kbps` on slow-link evidence), then shows the undo pill ("Quality lowered to stop
  buffering" / **Restore quality**) when the new plan is lower. *Ask first* shows "Playback keeps buffering" with
  **Lower quality** / **Keep quality**; Lower sends the same replan and shows the "Quality lowered…" notice. *Never*
  detects and reports only (`buffering_action: ignored`). No lower rung: "Can't lower quality for this video", once
  per title. **Restore quality** replans Auto with no estimate and `learned_limit: clear`.
- **Replans:** the quality change remounts the same session, tracks and position like a track change
  (`PlaybackAttempt.AskForQualityAsync`); it never queues behind another pipeline change (it fails and rearms), Restore
  waits its turn. After a lowering, track changes, seek reanchors and failure recovery repeat the kept estimate without
  a source until Restore quality or a new attempt. `player_session/features.rs` drops the source, observed throughput and
  `learned_limit` unless the attempt negotiated `buffering_quality_v1`.
- **Pill:** top-start at the notice anchor (under a notice), takes focus once as it appears (not mid-scrub); A presses
  the focused action, Left/Right stay on the card, Down brings up the controls, Back answers Keep quality on the prompt
  and only hides the undo pill. Options, a track menu and Up Next hide it with its timer frozen; a pause freezes it too.
- **plan_summary:** whenever a plan stops playing (replaced by a quality change, track change, seek reanchor or failure
  recovery, the end of the media, an error, or the player leaving), Bale posts `POST /api/v2/playback/route-events`
  with `played_ms`, `stall_count`, `stall_total_ms`, `stall_longest_ms`, `delivered_kbps`, `buffering_mode`,
  `buffering_action`, `bandwidth_estimate_kbps` (what the plan's request carried) and `throughput_kbps`, only when the
  server advertises `playback_plan_summary_v1`. Best effort, never retried.
- **Debug:** `bale-debug.sh buffering` prints the controller's state; `bale-debug.sh buffering stall [ms]` injects a
  network stall of `ms` (default 8000) into the controller, bypassing detection: 6000 ms or more lowers on Auto, two of
  1000 ms or more within 120 s also trigger (not inside the first 10 s of a plan). The plan's reading stays real, so on
  a link faster than the plan the injected stall lowers with the estimate alone; the `player: buffering replan` log line
  shows `source=` and `observed=` as sent (`evidence=gone` when the reading went before the request was built), and
  `buffering` prints the HLS segment books next to the throughput.
- **Skipped:** renderer waits (neither backend reports media buffered past the playhead, so a decoder that falls behind
  reads as a network stall; the spec's AVPlayer route has the same gap); waiting out an outage instead of failure recovery; keeping a summary on the device for
  the next launch when the app is killed; quality picks, Watch Party suspension and Wi-Fi/cellular pairs (Bale has no
  quality menu, rooms or cellular).

## How a play starts, 2026-12-23

A play used to take 2.4 to 2.6 s from the key press to the picture on the console, with a server 130 ms away, and 3.9 s for a
resumed H.264 film. Everything waited for the thing before it: the page's fade, the server's two answers, the opening of the film
in a chain of requests, a first picture at 0:00, the jump to the place, and the film between the last keyframe and that place.
Now what doesn't need the other runs side by side:

1. The key press asks the server what it offers this viewer and opens three connections for the film (`PlayerRequest.BeginStart`).
   Beside that the title is read anew and the player's page is made: neither changes the question. The request carries the
   answer to come (`PlaybackHeadStart`); a retry asks anew.
2. The page fades in for half a second. `MakeRoomAsync` (PlayerPage.HeadStart.cs) waits for that, takes the menus down and waits
   until the memory they and the last play held is free. Only a mount and the error screen need that.
3. Meanwhile the start goes to the server. As soon as its plan is accepted, the film's stream opens (PlayerPage.EarlyStream.cs):
   its first block, its index and the film at its place come in while the page still fades (docs/rust-port.md, "How a film
   opens").
4. `MountPlanAsync` waits for step 2 and takes that stream. What the demuxer asks for is there already.
5. The film opens where it plays.

Back works from the first moment, also while the page still fades in (App.xaml.cs, `DropsInput`). A film left before its first
picture stays where it was: until then Silo hears place 0 (`PlaceToReport`), for which it saves nothing. Without any place it saves
the one the start had named, 7 s before the viewer's, so that every such visit moved a resumed film further back. Retry and a
renewed session repeat the same start when no picture had shown. A place the viewer chose (Start Over) counts at once.

The log says how long each part took: `player: room | fade=… release=…`, `player: start | prepare=…`, `player: admitted |
capabilities=… start=…`, and the wrapper's `Bale start: …` line.

Key press to picture on the console, medians (server 130 ms away; before: 0.2.9032.321 and 322, 5 and 3 plays; now:
0.2.9032.323, 3 to 4 plays):

| | before | now, opened at 0:00 and sought | now, opened where it plays |
|---|---|---|---|
| AV1 1080p, resumed, first film | 2.51 s | 1.18 s | 1.17 s |
| AV1 1080p, resumed, second film | 2.62 s | 1.28 s | 1.09 s |
| H.264 1080p, resumed | 3.90 s | 1.57 s | 1.22 s |

The page is through its fade after 0.65 s and the film has opened after 0.77 s. What follows is the landing and the decoder's
first pictures.

### A film opens where it plays

The media engine opens every source at its beginning, decodes a picture there and takes a jump only then. A source of ours can
start elsewhere: with `bale_start_ms` (wrapper bale.146) it seeks in the file on the engine's first `Starting`, before it gives a
sample, and names the place with `SetActualStartPosition`. `FfmpegSource.ApplyStart` sets it on every seekable direct mount that
doesn't begin at 0; the engine then opens at 0 and nobody seeks (`Mount.OpensAtStart`). The player's clock stands at 0 until the
first picture, so until then the planned start is the position. A mount that is to stay paused (a change of quality during a
pause) seeks as before: its position is read from the clock at once.

Where the film may open is a window (`PlaybackStartWindow`):

- **Exactly at the place** for everything a viewer or the player asked for: a jump, a chapter, a track or quality change, a debug
  start. Windows shows no picture before the exact place it was sent to. It decodes all film from the last keyframe on and throws
  it away, and all of that has to come over the line first.
- **On a keyframe near it** for a resume. That starts 7 s before where the viewer stopped, so that they find back into the
  story, and 4 to 12 s do that as well. The film starts on the last keyframe in that window. When there is none, it starts at the
  place itself. This is not the fast seek that went off in November (above): that one landed up to 10 s away on either side, this
  one always lands before the place where the viewer stopped.

A 4K film (HEVC, 30 Mbit/s, a keyframe every 4 s) from two simulated lines, seconds from the start to the picture. The places lie
1.5, 0.5 and 0.5 s behind a keyframe; the further behind, the more an exact start costs, and many films have one only every 10 s:

| Place | 190 Mbit/s, 130 ms: exact | on a keyframe | 50 Mbit/s, 30 ms: exact | on a keyframe |
|---|---|---|---|---|
| 101.5 s | 2.8 | 1.9 | 3.1 | 1.6 |
| 104.5 s | 2.7 | 2.1 | 2.0 | 1.6 |
| 108.5 s | 2.8 | 2.7 | 2.0 | 1.7 |

Software video (AV1, MPEG-4 Part 2) lands on a keyframe wherever it goes, so there any keyframe up to the window's end will do.
The Windows player that takes over when the engine can't open a film seeks as before.

`ffmpeg-tune openat=window|exact|seek|off` compares the ways: in the window whatever the start, exactly, only once the engine
seeks there (the source opens at 0 first), and as before bale.146.

### The first play after Bale starts

takes longer than the next ones, because the console prepares things on their first use (key press to picture for the first
title, "player: start" to picture for the second):

| | first play | next play |
|---|---|---|
| H.264 1080p, resumed, server 130 ms away (0.2.9032.326) | 1.9 s | 1.1 s |
| 4K HEVC on a 1080p display, from the local network (0.2.9032.327) | 4.4 s | 0.9 s |
| the same since the stage tests only what it uses (0.2.9032.333) | 1.6 s | 0.9 s |

2.9 s of the 4K film's first start went into the self-test of the stage that scales and tone maps: it drew with shaders the
film never uses, and the driver compiles a shader at its first draw ([gpu-tone-map.md](gpu-tone-map.md#ownership-and-gpu-work)).
What is left: 0.2 s for the stage's own two shaders, about 0.3 s more for the engine, the decoder and the FFmpeg stream than
later on, and for a film from a server 0.25 s of first handshakes. AV1's programs are built while Home rests (`Rav1gPrewarm`);
the rest could be prepared there too.

## Start budget (silo-apple `b9446d5d`), 2026-11-18

Before this, nothing bounded a start: a mount whose open never returned (an engine or MediaPlayer that never raised
MediaOpened, an FFmpeg probe stuck on its reads) showed the spinner forever, and the server saw only `plan_selected`
until the session expired. silo-apple bounds the engine's load with the 45 s AetherEngine gives server HLS
(`PlaybackOpeningBudget`) and the adopted plan until it plays (`PlaybackStartDeadline`); a start that misses it fails as
`noPlayableTrackWithinBudget` and the existing recovery asks for the next route.

- **Decision** (`PlaybackStartBudget`, Rust `start_budget.rs`, handle ABI `bale_core_start_budget_*`): one 45 s budget
  per mount, the first plan's and every replacement's (failure replan, quality change, track change, seek reanchor, HLS
  seek remount, progressive reconnect, the engine→MediaPlayer fallback and the SDR-downscale remount each get their own,
  as Apple's saved-address retry does), from the mount's creation to its first frame (`Mount.Started`: the clock moved
  while playing, or a paused remount opened). A Bale mount opens and starts in one step, so one budget covers Apple's
  two. Held while the device has no network connection (any connection profile with local access or better counts, so
  a LAN-only server is fine); deferred while a seek, track change or replan owns the mount. A first frame or a queued
  failure at the same tick wins, and it fires once. A viewer pause cannot meet an unstarted mount (the controls refuse
  Play/Pause until it started), so the pause hold is unused on Xbox.
- **Routes:** all of them. Apple exempts server HLS only because AetherEngine has its own readiness deadline; Bale's HLS
  goes through the Rust reader and FFmpeg with none, so it is bounded too. Bale has no downloads.
- **When it runs out:** the buffering controller is asked first (`StartDeadlinePassed`: Auto, always mode, media that
  measurably arrived below the plan's bitrate, no outage). A lowering owns the recovery and waits for the lifecycle;
  the failure is held (Apple's `heldStartDeadlineFailure`) and goes to the usual recovery if the lowering is refused,
  fails or is never adopted, unless the mount started meanwhile. Otherwise the mount fails on the single recovery replan
  with `failure.classification: noPlayableTrackWithinBudget` ("Playback didn't start within 45 seconds."). The replan
  keeps every decode, stage and audio claim (a slow or hung source says nothing about them) and only withdraws
  progressive, as for any progressive failure; the server excludes the failed route by its attempted key. It skips the
  SDR-downscale same-plan remount and the DV7/tone-map "server ignored the withdrawal" guards, since nothing was
  withdrawn.
- **Stopping an open in progress:** a mount still inside `MountPlanAsync` holds the lifecycle, so the budget cancels the
  mount token and closes its transports: stream opens are abandoned (`OpenStepAsync`, a late stream is closed),
  FFmpeg's create and the engine's open see the end of data, and an engine that could not open does not fall back to
  MediaPlayer. Whoever was opening (start, recovery, quality change, seek, track change) fails, and exactly one recovery
  runs: the caller's own, or the queued failure when the caller swallows it.
- **Exercise it:** `bale-debug.sh start-budget seconds=10 hang=open` (the next mount's open never returns: the lifecycle
  path) or `hang=ready` (the backend opens but MediaOpened is ignored: the out-of-lifecycle path), then `play <id>`.
  The log shows `player: start budget ran out`, `player: failed`, `player: replan`; the replacement mounts normally
  (the hang is one-shot). `start-budget` alone prints the switches and the current mount's remaining budget;
  `seconds=default` restores 45 s.
- **Not covered:** a server-reachability hold (Apple also holds while its server is unreachable; Bale has no server
  monitor, and a replan that cannot reach the server shows the error screen as before), and the engine's own 20 s open
  timeout still moves a slow source to MediaPlayer before the budget runs out.

## Seek watchdog (AetherEngine seek budgets), 2026-11-18

On the debug rav1g route (fork wrapper bale.52) a seek issued right after the previous one completed never reached the
provider: the picture stayed at the old position for minutes, every later seek timed out after the skip's 10 s wait, and
only Back recovered (a clean close). The fork is fixing its livelock; Bale no longer leaves a viewer on a frozen player
because a seek never lands, on any route.

- **What Apple does:** AetherEngine bounds both seek paths. Its native (AVPlayer) host waits
  `nativeSeekReconcileBudgetSeconds` (8 s), extends in 4 s steps (at most four) only while the buffer at the target
  measurably grows, then re-anchors its producer at the target and re-seeks once (the clock held at the target), and
  finally reports the seek stalled. Its software (FFmpeg) host gives a reposition `seekBudgetSeconds` (30 s) and then fails
  the item as `softwarePipelineFailed` ("Playback source could not reposition."), which silo-apple's
  `serverCanAdapt` list sends as an ordinary `failure_recovery` with its capabilities unchanged. silo-apple itself does not
  use the server's `seek_failure_recovery` operation (Android TV does, for failed reanchors).
- **Decision** (`PlaybackSeekWatchdog`, Rust `seek_watchdog.rs`, handle ABI `bale_core_seek_watchdog_*`): every local seek
  (the player's clock moved inside the mounted source, MediaPlayer or engine, Windows' reader or FFmpeg) is watched from the
  moment `SeekAsync` issues it until it lands: `SeekCompleted` after it was issued, or the clock within 5 s of the target
  (Aether's landing window; only for a seek that started farther away, so a frozen clock never passes). One 15 s window per
  seek: above Apple's 8 s first native window (Bale cannot read the target's buffer without the source lock, so it cannot
  extend a shorter one), below its 30 s software budget, and above the skip's own 10 s wait, so the skip has let go of the
  player by then. A seek_reanchor or forward-HLS seek remount is a new mount under its start budget and is never watched.
- **Recovery:** the attempt's first stuck seek remounts the same plan, session and tracks at the seek's source target
  (`RemountStuckSeekAsync`, the forward-HLS remount's shape: `MountPlanAsync` keeps the HDMI mode and reloads the subtitle
  track; the old source closes on the pool), with the seek's pause intent. The remount is bounded by its own 45 s start
  budget; an open that fails or runs out takes the ordinary single replan with its own classification. Any later stuck seek
  of the attempt (one remount per attempt, so it never loops) fails the mount through the single recovery replan as
  `softwarePipelineFailed` on FFmpeg routes or `nativeItemFailed` on Windows' source (both in Apple's server-can-adapt
  list), from the seek's target rather than the frozen clock. Like the start budget, that replan keeps every claim (only
  progressive is withdrawn, and progressive seeks are reanchors anyway) and skips the SDR-downscale and rav1g→dav1d
  same-plan remounts and the DV7/tone-map "server ignored the withdrawal" guards. With the single replan already spent,
  the error screen shows, as for any second failure.
- **Races:** a landing or an ended mount in the same tick as the deadline wins. A newer seek replaces the watch with a full
  budget (a superseded seek spends nothing). Back, suspension, a queued failure, or a replan, reanchor or track change
  that replaced the mount drop the watch without spending the remount. The budget is held while the device is offline,
  and an expiry waits while something else holds the player lifecycle.
- **Threading:** the check runs on the UI tick (`UpdateSeekWatchdog`) and reads only the backend's clock and state, the
  connectivity flag and mount fields; it never touches the FFmpeg source, so a source wedged on its sample thread cannot
  stop it (`FfmpegUiThreadTests` covers the file). The completion flag is set from the backend's thread.
- **Exercise it:** `bale-debug.sh seek-watchdog hang=once` (optionally `seconds=5`), then skip (`key l`) while playing.
  The skip times out after 10 s (`player: skip not completed outcome=TimedOut`), then `player: seek did not land;
  remounting the same plan at the target` and the player resumes at the target. Arm `hang=once` again and skip: `player:
  seek did not land after the remount; failure recovery`, `player: failed`, `player: replan` and a new route. For a
  remount that hangs too, also arm `start-budget seconds=10 hang=open` before the first stuck seek: the remount's start
  budget fails it to the replan. `seek-watchdog` alone prints the switches, the watched seek's remaining budget and
  whether the remount was spent; `seconds=default` restores 15 s. The debug hang watches the seek but never sets the
  player's position, so it does not show a wrapper's real livelock (Back still closes cleanly either way).
- **Not covered:** Apple's progress-based extensions (no lock-free buffer-at-target reading), and a seek that lands and then
  stalls (that is buffering, not a stuck seek).

## Playback reliability (upstream reviews), 2026-11-25

Rules from the 2026-11-19 to 11-24 upstream reviews (docs/upstream-log.md, docs/parity-backlog.md "To review or
check") for playback that meets an outage or an unusual stream.

### original_http retry window (silo-android `bb59172f8`)

Since 2026-12-25 the film reader is HuitzilAV's (`film_reader.rs`). It has its own window, 90 s as well, and reports a spent one
the same way (`last_read_failed`), so what follows holds for it from "A spent window" on. The rest describes Bale's older reader.

Before: a block of the original the player waited for (`range_stream.rs` demand fetch) was retried once, at once, and a
second failure failed the read. On the FFmpeg route that read error is FFmpeg's end of file (the fork's `FileStreamRead`
returns -1, libavformat marks the input `eof_reached`, `FFmpegReader` stops reading), so a server away for more than a
moment ended a direct-played film as if it had finished; on Windows' reader the engine failed and took the single failure
replan. There was no time window at all, so nothing tied a late outage to an early one, but nothing rode one out either.

Now (`retry_window.rs`, a port of silo-android's `MediaLoadRetryPolicy.kt` with `bb59172f8`):

- **Retries:** a demand fetch still retries any failure once at once (a pooled connection the server closed fails its
  first request). After that a transient failure waits 1, 2, 4, then 8 s between attempts while the outage's window
  lasts: 90 s, measured from its first failure or summed from the waits, whichever is longer. Transient means a
  transport failure (connect, reset, timeout), a body that ended early, or a status a restarting server answers (404,
  500, 502, 503, 504, 520–527, 530: Android's `isRetryableMediaStatus`). A wrong `Content-Range`, a 401 after the refresh,
  `Busy` (429/503/504 after the client's own three retries, http.rs) and other statuses fail as before. Speculative
  prefetches still get one attempt; a read that joins a failed one retries it as a demand fetch.
- **Fresh window after sustained progress (`bb59172f8`):** a stream lives for the whole film (local seeks keep it), so one
  window from the first outage would leave nothing for a later one. A failure opens a fresh window when the blocks fetched
  since the previous failure total at least 512 KiB, span at least 20 s, and the failing block is at least 512 KiB away
  from where the last substantial run before a failure ended. Short bursts between failures, frequent cuts and re-reading
  the same part of the file stay one outage. Android measures one long request per load; Bale's run of 1 MiB block
  fetches stands in for it, and the failing block's offset for the request's end offset.
- **A spent window is a transport stall, not the end** (`PlaybackTransportStall`): FFmpeg reads a failed read as the end
  of the file, so the film used to end there as if finished. The range stream reports whether its latest read
  failed (`last_read_failed`, cleared by the next good read; closing never sets it), and MediaEnded checks it first. A
  stall then follows silo-android's TvPlayerViewModel: one remount of the same plan at the position
  (`MAX_TRANSIENT_NETWORK_RETRIES` = 1, renewed after two minutes, as Bale's progressive reconnects), then the single
  replan as `transport_stall` with every claim kept (an outage says nothing about a decoder, stage or track, as for the
  start budget), then the error screen with Retry at the position.
- **Unchanged:** the sequential reader of a server without ranges keeps its single reopen.
- **Tests:** `retry_window.rs` replays Android's `DirectPlayRetryWindowTest` cases on Bale's block runs; `range_stream.rs`
  runs the real stream against a loopback server (`test_http.rs`: outages ridden out, dropped connections and cut bodies,
  a spent window, non-transient failures, a later outage's fresh window, the debug outage);
  `RustRangeStreamTests.ABlockFailingTwiceRidesOutTheOutageButAWrongRangeFailsTheRead` covers it from C#.
  `PlaybackTransportStallTests` covers the stall's classification, remount rule, kept claims and MediaEnded wiring.
- **Console check:** `media-fault outage=N` longer than the 90 s window during a direct play of a library title (FFmpeg route; `play-url` reports failures to the debug caller instead): the log shows
  `media ended after a failed range read`, then `range stream gave up; remounting the same plan`. Ended before the
  remount opens, the film resumes at the position; still on, the remount's open fails and the replan decides (the debug
  outage leaves the API reachable, so the server's next route plays, or the error screen offers Retry).
- **Console results (2026-11-25):** 0.1.774, a 1080p AV1 MKV direct play (FFmpeg, rav1g): a 20 s outage was ridden out
  (one 23 s network stall, 5 range retries, playback on). A 150 s outage spent the window after an 87 s stall; the log showed
  the transport stall, the same-plan remount (its open failed, the outage still on), the replan to a progressive remux (its
  open failed too) and the error screen with Retry. But the engine's clock had run on to the title's end after the false end
  of file, so the remount and Retry started there and ended at once. Fixed in 272ac6d (the position is held while the
  stream reports a failed last read); 0.1.775: the same run left the error screen at the stall's position and Retry resumed
  there (1511 s) once the outage ended.

### A seek kept across a quality or track change (server `4a73f48`, `d22e55f`)

Before: a quality change (the buffering controller's lowering or Restore quality) and a track change hold the player
lifecycle from their replan request until the replacement opens, and `SeekAsync` refuses to queue behind them, so a skip
pressed meanwhile was dropped (`skip not completed outcome=Busy`), and the replacement mounted where the change was asked.
A press while the replacement opened was ignored outright, and a seek that had not landed yet when a change began (the
seek watchdog still following it) was lost with its mount: the change resumed at the clock that never moved.

Now, as the web (`VideoPlayer.tsx` `replanSeekRef`, `noteViewerSeek`):

- **While a change is in flight** (`BeginReplanSeeks` … `EndReplanSeeks`, PlayerPage.Seek.cs; a Restore that waits for
  the player counts from when it starts waiting), every seek waits in the skip queue instead of being refused: skips,
  bumpers, scrub commits and `bale-debug.sh seek` (which answers `202 Accepted`). Presses build on the newest target, and
  are taken while the replacement opens too.
- **Where the change resumes:** its request asks at the newest waiting seek, or at a local seek that has not landed yet,
  else at the clock (`ReplanSeekPosition`). The replacement mounts at the newest seek made meanwhile when the new plan
  starts there (`PlaybackReplanSeek.StartsAt`: anchored within the web's 1 s settle tolerance, or the plan can seek
  there itself) and takes it out of the queue (`TakeReplanSeek`).
- **Otherwise the seek follows:** a seek the replacement did not take (a later press, a remux that can't seek, a change
  the server refused) runs once the change lets go of the player, on whatever plays then: a local seek, or a
  `seek_reanchor` where the stream can't seek anywhere, as the web asks for one.
- **Unchanged:** a lowering still refuses to start while the player is busy (the spec: it fails and rearms); seeks during
  a failure replan, reanchor, reconnect or seek-watchdog remount are still refused as before.
- **Tests:** `PlaybackReplanSeekTests` runs PlayerPage.Seek.cs against the seek stub (skips during a change, a refused
  change, a press after the replacement mounted, a remux that can't seek, a seek still in flight, the debug seek) and pins
  the quality and track change call sites by source.
- **Console result (0.1.774, 2026-11-25):** a seek sent while a buffering lowering's replan was in flight was queued
  ("its stream starts at this seek or the seek follows it"); the lowered HLS transcode opened at the seek's target with no
  seek remount of its own.

### Empty segments at a transcode's end (server `4bee8f8`)

A transcode's synthetic VOD playlist lists segments up to the file's stored duration, which can outlast its audio and
video. Once FFmpeg has read the media to its end, Silo answers the segments past it with `200` and a segment that holds
no media: the PAT and PMT of the session's MPEG-TS, an fMP4 `moof` whose tracks have no samples with an empty `mdat`, or
no bytes when it can't read the init segment (before, a `404`/`500` that players retried until they gave up).

- **Played into, they end cleanly** (checked with FFmpeg 9.0.2 on Linux through a pipe, as Bale's reader feeds it, on
  real H.264/AAC segments: the same packet counts with and without the empty tail, no errors): the Rust reader appends
  them to the forward-only stream like any segment, reaches `EXT-X-ENDLIST`, completes (not faulted), FFmpeg reaches its
  end, and the engine's `MediaEnded` sees a completed stream: Up Next or back to Detail, as for any end.
- **A mount that starts in that tail** (a skip or seek past the media's real end, which `SkipTarget` allows up to the
  stored duration, or a start there) has nothing to play: FFmpeg can't open an MPEG-TS stream of only PAT/PMT (no
  streams), and an fMP4 init with empty fragments opens with no packets. That failed to the single failure replan, or
  waited out the 45 s start budget. Now the reader scans every media segment (`segment_media.rs`: an MPEG-TS packet that
  starts a PES, or an `mdat` with a payload; it decides within the first packets or boxes and then stops) and reports a
  mount that completed with no media from its start (`EndedWithoutMedia`, `ProgressiveStats.no_media`). The player then
  ends playback as `MediaEnded` does (`EndAtEmptyTail`): when FFmpeg's open fails, when the backend fails, or on the
  tick once the open finished without a first frame. Never an error screen, a replan or a wait for the start budget, as
  the web's hls.js steps over such segments to the end.
- **Tests:** `segment_media.rs` (the server's three empty shapes, real segments in any pieces, adaptation fields,
  64-bit and open-ended `mdat`), `hls.rs` loopback playlists (TS and fMP4 ending in empty segments play to a clean end; a
  mount starting in the tail reports no media; the debug tail), `RustHlsStreamTests.AMountThatStartsPastTheMediasEndReportsNoMedia`,
  `PlayerEmptyTailWiringTests`.
- **Console result (0.1.774, 2026-11-25):** `empty-tail=20` and a seek 30 s before a forced HLS transcode's end: 15 empty
  segments served, the mount reported no media, and playback ended to Detail with no error screen or replan.

### HLS through a server outage (server `40c093c`)

The web (`VideoPlayer.tsx`, protocol §6.2 step 1): after hls.js gives up on the network, the element plays on from its
buffer while at least a second of it lies ahead; the reconnect cycle (waits of 1 s doubling to 15 s, 12 attempts, about
two and a quarter minutes) starts only when the buffer runs out, a seek needs the server, or another fatal error comes.

Before: Bale's Rust reader failed on the first segment request that failed (only 429/503/504 were retried, inside the
client), or on a body cut mid-way, and ended the stream as a fault. FFmpeg played what the pump had queued (up to
16 MiB, seconds at 4K) and then the forward-only mount's "incomplete" reconnect remounted at once, which with the server
still away failed to the single failure replan and the error screen.

Now (`outage_budget.rs`, hls.rs; the web's constants and its 30 s "continue the cycle" rule):

- **Keeps playing what it has:** the pump's queue goes on feeding FFmpeg while the pump retries; FFmpeg's read waits once
  the queue is empty (the engine shows buffering; with no media byte for 15 s the buffering controller sees an outage, not
  a stall to lower quality for).
- **Retries through the outage:** a failed init or segment request, a growing playlist's refresh, and a body cut
  mid-way (a reset, a 30 s read stall, the debug outage) wait 1, 2, 4, 8, then 15 s between attempts, at most 12, while
  the failure is one the server can recover from (§6.2 step 3: a network failure, a 5xx, 408, or 429/503/504 after the
  client's own retries). A cut body is requested again and the bytes already queued are skipped (a different length
  can't be spliced and ends the stream). Any success ends the cycle; a cycle that starts within 30 s of the previous one
  recovering continues its attempts. A growing playlist gets a full 60 s to list its next segment once the server answers
  again.
- **Fails only when both run out:** a spent budget, or a final answer (a 404 or other 4xx, a sliding playlist that
  evicted the segment), ends the stream as a fault, which the player sees only after FFmpeg has read the queue dry; then
  the existing "incomplete" reconnect and the single failure replan decide, as before.
- **Unchanged:** opening a mount (the start, a seek's remount, the reconnect) still fails at once when the server is away,
  so a seek during an outage waits for its start budget as before (the web reconnects at the seek's target); a progressive
  remux (one response) still faults on a cut and reconnects with `seek_reanchor`.
- **Tests:** `outage_budget.rs` (the web's waits, a fresh or continued cycle), `hls.rs` loopback playlists (segments
  ridden out, a cut body spliced exactly, server errors vs a 404, a spent budget faulting after what was queued, a growing
  playlist's refresh, the debug outage), `RustHlsStreamTests.ASegmentThroughAServerOutageIsRetriedWhileTheStreamPlaysOn`.
- **Console result (0.1.774, 2026-11-25):** a forced HLS transcode with a 40 s outage played on from its buffer: 6 HLS
  waits, one cut body resumed, no budget given up, no reconnect or replan.

### Debug: `media-fault`

`bale-debug.sh media-fault outage=<0..600>` (native/bale-core/src/media_fault.rs, memory only, nothing armed at start):
for that many seconds every Rust media request (range opens and blocks, HLS playlists and segments, the progressive
open) fails as a network error, and reads of bodies already open fail too, as a server that went away mid-response;
`outage=0` ends it. `hang=<0..600>` gives them no answer instead, as a connection that went silent: each waits until the
hang ends or 30 s pass, then fails; closing the stream does not end the wait. `empty-tail=<0..20>` makes the next HLS mount answer that many of a complete playlist's last segments
itself with no media, as Silo does past a transcode's real end (the PAT and PMT the mount saw for MPEG-TS, else no
bytes), without requesting them; it applies to one mount, so arm it after the first mount started to aim it at a seek's
remount. Without arguments it prints the armed faults and the Rust streams' recovery counters (range retries, fresh
windows, windows given up; HLS segments without media, debug empty segments served, mounts that found no media, HLS
outage waits, cut bodies resumed, budgets given up). It works on any route, the real server's or `play-url`'s, because
it sits in Bale's own transport; API calls (plans, replans, progress) go through the C# client and are not affected.

## Debug: play a file URL through the real player

`POST /play-url?url=<encoded-http(s)-file-url>[&start=<source-seconds>]` is compiled only with
`DEBUG_SERVER`, including its anonymous transport factory in Core. It opens `PlayerPage` directly,
returning the same `Page:`, `Player: state=...` and `Plan: delivery=original_http` lines as `/play`.
An already selected profile is required, as for `/play`; this route never queries that profile or
creates a Silo playback session. Back/Escape uses the normal controls/previous-page behavior.

Serve a folder on the development PC, then use a URL reachable from the console (set `MEDIA_HOST`
to the PC's LAN host name or address; no address is saved in the repo):

```sh
python3 -I scripts/serve-media.py ./test-clips --bind "$MEDIA_HOST" --port 8765
# Alternatively: uv run scripts/serve-media.py ./test-clips --port 8765
scripts/bale-debug.sh play-url "http://${MEDIA_HOST}:8765/clip.mkv" start=0
scripts/bale-debug.sh wait page Player
scripts/bale-debug.sh stats
scripts/bale-debug.sh mem
```

The stdlib-only server prints each file's quoted URL, supports GET byte ranges and HEAD, rejects
paths outside its root, and supplies MP4/Matroska/WebM content types. There is no directory listing
or write endpoint. Its default bind is all IPv4 interfaces; `--bind` restricts it. On Fedora, allow
the chosen TCP port in the active firewall zone yourself; the tool does not change the firewall.
`python3 -I scripts/serve-media.py --self-test` checks ranges, HEAD, types and traversal locally.

Bale probes the bytes with the packaged FFmpeg 8 demuxer through the mount's **same range reader**,
then rewinds it and releases the probe before the regular decoder opens. Codec/profile, dimensions,
frame rate, source bit depth, pixel format, color primaries/matrix/transfer/range, audio codec and
known duration populate the synthetic plan and its one video-track inventory. There is no filename
or library metadata lookup. FFmpeg may inspect decoded headers/frames to fill missing facts;
that temporary state is freed before playback. Probe IO uses 32 KiB and one CPU probe thread,
adding no playback queue, GPU allocation, full-frame copy or second reader. The real-player cache,
network read-ahead, rav1g 250 ms buffer/texture cap and software tuning are unchanged, sized for the
3328 MiB shared pool, 2857 MiB GPU budget and four shared cores (the practical app ceiling remains
about 1.2 GB). The normal mount start budget bounds probing too.

The existing route policy, `FfmpegSource.Configuration`/`ApplyRav1g`, d3d11va, tone-map/downscale stage,
display matching, output depth, backend and debug switches apply. `av1-decoder`, `av1-claim`,
`ffmpeg-tune` and `rav1g-tune` are captured as for Silo playback. **There is no server planner**, so
`av1-claim` changes the captured capabilities but cannot impose a server size/fps/bitrate gate: a 4K AV1
file above the claims' 2160p60 / 40 Mbps ceiling can still be attempted with `av1-decoder rav1g`.
This does not broaden production claims. Probe/route facts and decoder selection are included in
the response; a failure returns a fixed diagnostic and HRESULT, with rav1g's fixed decline/failure
reason where available. A small SDR AV1 file may still use the fork's ordinary open-time dav1d
fallback (reported explicitly); an HDR AV1 stage refuses that fallback. The existing safe
`Bale rav1g:` logs, stats pane, `stats`, `mem` and memory ledger remain on the real-player path.
URLs and credentials are redacted from Bale logs, command logs and `play-url` output.

This session has no Silo headers, bearer/profile refresh, progress/scrobble/stop/journal reporting,
plan-summary reporting, quality/lower-version/server recovery, server track replan, sidecars or Up Next.
Nor has it an audio catalog: the synthetic detail lists no audio tracks and the plan names none, so the original's
catalog-to-mounted audio mapping (`PlaybackOriginalAudioSelection`, `audio_selection.rs`), which refuses a mounted audio
track it cannot map, would fail every file with audio (`player: opened type=PlaybackAudioSelectionException`, then
`Debug file: player pipeline failed`, 0.1.790). A debug-file attempt keeps the wrapper's default audio stream instead
(`player: debug file keeps the default audio stream`); the rule is unchanged for every real Silo play, and the bypass
exists only in `DEBUG_SERVER` builds.
Pipeline failures stop visibly; Retry can open the same URL again. The transport uses a separate
HTTP client and supplies empty native headers even after a 401. No release-build factory can open
these URLs, and the authenticated Silo media URL boundary is unchanged.

Probe limits: self-contained files only (MP4/MOV, MKV/WebM, AVI, MPEG/TS, Ogg, ASF, FLV, IVF), exactly
one non-cover-art video stream, and a known source size/depth. The probe does not collect chapters,
subtitle/audio track inventories or prove Dolby Vision base-layer compatibility; DV configuration
is refused explicitly. Missing color tags remain unknown (never invented); routing/output guards
may decline them. Actual decoded-frame color and output remain subject to the normal stage/guard.
HDR AV1 uses rav1g's existing stage/mark guard rather than asking the HEVC/VP9 stage gate to accept
dav1d. Console decode/performance, HDMI switching and physical Back behavior require Xbox checks.

## Playback smoothness (2026-11-22)

**Stats tab layout (owner decision, 2026-11-27).** Production shows only the Options panel's Stats tab, laid out as Apple's
tvOS panel (`PlaybackStatsPanel`, `PlaybackStats.swift`): **Playback** on the left (Playback, Video, Dynamic range, Audio,
Subtitles, Playback rate only while it is not 1×, Diagnostics); **Stream** and **Engine** on the right (Playback status,
Network throughput, Dropped frames, Missed frames; Route, Delivery, Backend, Video and Audio decoders). Labels are Apple's
English strings and values follow its formats ("HEVC · 3840×2160 · 23.976 fps", "EAC3 5.1", "Server Remux HLS"). A section
with no rows is left out, as on tvOS, and so is a row Bale cannot measure, never a faked value. Left out on purpose:
Forward buffer and Display cushion (no Bale source), A/V sync gap, Instant read bitrate and the read, cache and memory
counters (no Bale source), Source (Apple shows a host name; Bale never shows a URL), Audio underruns (never counted) and
Hard containers (a constant "No"). **Missed frames** stays as the owner's smoothness reading. It is not Apple's "Dropped
frames" (the engine's own count), which is shown beside it where the engine route measures it. The debug overlay (`DEBUG_SERVER`
only) shows the same rows plus Source, Media bitrate, Buffering and its own counters.

**Smoothness = stalls + drops; never judge it from dropped frames alone.** A waiting IMFMediaEngine
pauses its playback clock. No frame arrives late, so a visibly stuttering decode can drop zero frames,
show a healthy playing-only fps, and take much longer than the media's duration.

Neither the engine's state nor its events show every wait: through an outage it reports Playing, with no waiting event,
while its clock stands still (measured 2026-12-10). The backend therefore treats a clock that has not moved for 1 s while
it should play as waiting (`FrozenClock`): the spinner shows and the wait counts as a stall.

Every build's Stats tab adds one row, **Missed frames: N (x%)**:

- `missed = engine drops + stalled seconds × stream fps` (round the final count, keeping fractional fps).
- `expected = (playing seconds + stalled seconds) × stream fps`; `x = 100 × missed / expected`, bounded 0–100.
  With no elapsed time the percentage is zero. Unknown/nonfinite fps is unavailable, never assumed 60.
- A waiting/bufferingstarted event after Playing starts a stall. Bufferingended or Playing ends it;
  overlapping notifications count once. Initial start, resume/seek preroll, user pauses and seeking
  are excluded. A pause or seek during an existing stall preserves only the portion before the command.
  Network rebuffering counts because the viewer sees a pause either way.
- Totals belong to one playback attempt and survive source replacements (including seek reanchors).
  Source replacement starts fresh preroll, media-position and engine-drop baselines. A new playback resets all.
  MF's raw counters reset on seeks/pauses; the meter accumulates their deltas across those boundaries.
- Example: 30 s of media taking 41 wall seconds at 60 fps, with 0 engine drops and 11 s stalled,
  reports **660 (26.8%)**. This is a stall-equivalent metric, not a claim that the renderer dropped 660 frames.

Debug overlay and `bale-debug.sh stats` keep each source visible separately (all rows default visible):

| Row | Meaning |
|---|---|
| Missed frames | The production number |
| Stalls | Count, total ms, longest ms; count of starts in the last 10 wall seconds and duration overlapping that window; network/decoder count and ms |
| Dropped (engine) | Cumulative IMFMediaEngine drops, independent of its per-segment resets |
| Decode rate | The latest fork `Bale rav1g: delivery ... rate=` window in fps / stream fps; dav1d and missing delivery reports are unavailable |
| Decoder discarded | `Bale rav1g: destroyed (... discarded=N ...)`; unavailable until decoder close, not falsely zero while playing |
| Starved | Latest `Bale decode-ahead timing: ... starved=N` counter; unavailable when the fork has not reported it |
| Playback time | Elapsed wall time since first Playing vs media seconds advanced; wall includes pauses/seeks, media advance excludes seek jumps |

Every completed stall logs `player: stall cause=network|decoder duration=N ms`. The **heuristic** samples
only nonblocking transport counters at the existing backend state/event cadence: an empty unfinished
progressive/HLS reader or growth in range demand-wait count/time tags network; otherwise decoder. A
later HTTP completion can upgrade an ongoing stall. Prefetch activity, shared reader work and event
polling can misattribute a cause; it is evidence, not a definitive bottleneck diagnosis. The classification
does not change the missed-frame total. Missed-frame percentages use only playing + stalled time; the
separate elapsed Playback time readout also includes user pauses and seeks. Source teardown logs `player: smoothness summary` with all rows
after FFmpeg disposal, so the final rav1g discard/starved diagnostics are included. The raw **Engine frames**
row remains useful for MF's rendered/dropped/corrupted/playing-fps values but cannot demonstrate smoothness.

The native timestamped event feed (`bale_gpu_engine_session_events`, ABI 15; ABI 16 adds each event's
QueryPerformanceCounter milliseconds and, with the debug frame log, the engine position) is separate from the close
log's truncated event list. It drains on the existing 100 ms state poll, so a complete stall between two
polls still counts at its event times. Only playback transitions enter a fixed 256-entry ring (32-byte events,
~8 KiB per engine); timeupdate/progress do not enter it. Overflow logs a lost-event count (results then incomplete).
The Core meter keeps only counters/timestamps and the last 10 s of stall intervals. This adds no per-frame
work, frame histories or pixel copies, fitting the console's four shared cores and throttled idle RAM.
MediaPlayer fallback lacks renderer-drop statistics: its missed-frame total and dropped row are unavailable;
its buffering events still feed the stall meter. Late delivery and delivered-ahead remain separate sample
observer diagnostics and are not substituted for renderer drops.

### Frame log (debug), 2026-11-23

To classify each missed frame of 4K60 AV1 playback (parse, decoder GPU, stage or present), the renderer side logs one
line per video sample and per engine event, to join with the FFmpegInteropX fork's per-frame line
`Bale rav1g stage u=<unit> pts=<100 ns as handed to MF> take= submit= release= gpudone=`. **The clock: every `t=` is
QueryPerformanceCounter milliseconds** (counter × 1000 / frequency, 3 decimals), the clock of the native observer's
records, of Stopwatch and of the fork's line, so the two logs also join on time. **`pts` is the MediaStreamSample
Timestamp in integer 100 ns ticks**, exactly the value the fork handed MF: join on pts.

- `bale-debug.sh frame-log [on|off]` (`GET /frame-log`, `POST /frame-log?mode=on|off`): default off, memory only,
  captured per playback attempt like `frame-delivery`; every mount logs `player: frame log on backend=...` saying which
  lines follow. Sample lines need the native observer (`frame-delivery native`, the default) on FFmpeg software video.
- `frame: t=<ms> pts=<ticks> dur=<ticks> pos=<ticks> lead=<ms> kind=<n> flags=<n>`, one per observer record, written
  by the observer's drain thread every 250 ms in one batch (`Log.Lines`), never on the sample thread. Kind 1 is a video
  sample at delivery (after FFmpeg's sample handler filled it) with the player position read then; `lead` = pts − pos in
  ms (1 decimal; negative = late). Kinds 2 (MSS Starting) and 3/4 (seeking on/off) print `-` for pts, dur, pos and lead.
  Flags: bit 0 playing, bit 1 discontinuous, bit 2 no player clock (`pos=- lead=-`).
- `frame-event: t=<ms> kind=<name> pos=<ticks>` for each engine playback event from the event ring above (play, pause,
  waiting, playing, seeking, seeked, ended, bufferingstarted, bufferingended), written after each 100 ms state poll;
  `pos` is read in the engine's callback without waiting: `-` for the open's own events (before the session's frame
  log is on) and, rarely, when a sample callback held the engine clock at that instant.
- **With `frame-log on`, the observer also runs on the engine** (bale_gpu ABI 16; off by default so default debug
  playback and its measurements are unchanged): it subscribes to the FFmpeg MediaStreamSource before
  the engine opens (its preroll records carry flag bit 2) and takes the engine's clock once the session is open
  (`bale_frame_observer_attach_engine`): IMFMediaEngine's current time, paused/seeking/ended and ready state, read on the
  sample thread without the session lock. Close empties that clock before Shutdown, so no reader is inside the engine
  then. Late frames, Delivered ahead and `frame-trace` therefore work on the engine too. `frame-delivery managed`
  stays MediaPlayer-only (it needs MediaPlaybackSession).
- Volume and limits: 60 fps × 45 s ≈ 2700 lines (~350 KB). bale.log is capped at 1 MiB: debug builds now move it to
  bale.1.log (replacing the one before) and start the new file with `log: bale.log passed 1024 KiB; earlier lines are in
  bale.1.log` (release builds still start it again); `scripts/xbox-logs.sh 100000 bale.1.log` reads the older part.
  The live `bale-debug.sh log` buffer keeps the newest 2000 lines (it polls every 0.5 s). Nothing drops silently: a
  native ring overflow (4096 records, ~68 s of 60 fps without a drain) fails the observer closed with
  `player: native frame delivery unavailable`, and a writer backlog over 16384 records logs `frame-log: N records dropped`.

## rav1g (release default since 2026-11-26; debug since 2026-11-18)

The owner approved testing [rav1g](https://github.com/getbale/rav1g) (AV1 in D3D12 compute shaders) inside Bale behind
a debug switch. The fork's side (wrapper 2.1.0-bale.44: `GpuDecoderSampleProvider`, `BaleRav1g.h`) is described in its
`bale/design-rav1g-provider.md` and the "GPU AV1 decoder option (rav1g)" section of `bale/README.md`.
Owner decision, 2026-11-19: **rav1g (D3D12, debug) → dav1d (D3D11 only, max 1080p) → server transcode**.
Keep dav1d as the fallback for older consoles.
It must not require D3D12; it uses CPU decode, CPU grain and MF CPU NV12/P010 buffers.
**Owner decision, 2026-11-26: rav1g is the default AV1 decoder in release builds too** (since the commit that wrote
this), with the same chain: rav1g → the fork's in-open dav1d fallback (max 1080 lines) → one same-plan dav1d remount
→ the ordinary replan or server transcode. Every build packages the pinned rav1g.dll. **Claim:** rav1g was tested to
4K60 on the console and plays reliably to about 40–60 Mbps, and real content stays under 40 Mbps, so with a usable
library every build claims AV1 Main 8/10-bit up to **3840×2160 at 60 fps with `max_bitrate_kbps` 40 000** (the soft
ceiling: silo-server's `videoDecodeTakesSourceV3` holds the source's bitrate to it, a file of unknown bitrate passes)
beside dav1d's 1080p60 entry with no bitrate bound, and promises the HDR AV1 tone map of rav1g's display pass
(`Av1DynamicRangeMappingSupported`). A faster 4K AV1 file takes a lower version or a server transcode. Auto's display
matching counts the same entries, so a 4K display now prefers a 4K AV1 version within them.

- **Library check (every build):** once per process, on the thread pool (first used by the launch's version match),
  `Rav1gLibrary` checks rav1g.dll as the fork's loader will (`BaleRav1gExports`): packaged, loads (`NativeLibrary`),
  has the 12 exports the fork resolves and interface version 3 (`rav1g_abi_version`, a constant); then frees it, since
  the fork loads it again for its first stream. No D3D12 device is created, and consoles without measured software
  video (Xbox One, no AVX2), which claim no software AV1 at all, skip the load. The verdict is Rust's
  (`av1_decoder::library_status`; the export list and interface version are tested against scripts/rav1g-common.ps1 and
  scripts/rav1g.json) and is logged once (`player: rav1g.dll usable (interface 3)`, `… not packaged`, `… failed to
  load`, `… lacks <export>`, `… interface N, expected 3`). Not usable: no rav1g route, no 2160 claim, AV1 on dav1d at
  1080p60 with dav1d's own tuning, exactly as before rav1g. A device or stream rav1g can't take is still the fork's
  open-time fallback. Each attempt logs its AV1 claim (`player: av1 claim=2160p60 40 Mbps (rav1g)` or
  `… 1080p60 (dav1d; <why>)`).
- **Switch (debug only):** `bale-debug.sh av1-decoder [dav1d|rav1g]` (memory only, captured per playback attempt,
  absent from production like the other `Debug*Switch` classes) and `av1-claim [1080|2160|2160-dav1d]`. Their defaults
  are the release behaviour (rav1g, 2160); `av1-decoder dav1d` and `av1-claim 1080` keep dav1d's 1080p60 until restart,
  and `2160-dav1d` adds rav1g's entry with dav1d too (memory/stress tests). Neither can take rav1g without a usable
  library. No argument prints the switch, whether the package carries rav1g.dll, the library check's verdict and rav1g's
  `loaded <version> (interface N)` line once an open tried the library. Decisions: `Rav1gPolicy` (Rust `av1_decoder.rs`).
- **Keys** (`FfmpegSource.ApplyRav1g`, software AV1 only): `bale_av1_decoder=1` and
  `bale_av1_fallback_max_height=1080` (bale.59). dav1d's D3D11 output and captured grain setting (mode 0
  by default, mode 3 when enabled) are configured for the fork's in-open fallback (missing library, interface mismatch, unsupported
  stream). No zero-copy registration or upload keys (the debug `dav1d-path zerocopy` switch was removed on 2026-11-27).
  If rav1g declines a stream taller than 1080, the fork refuses it with `MF_E_UNSUPPORTED_FORMAT`, logging
  `Bale AV1: refusing video stream (GPU decoder declined, height N above the fallback limit M)`;
  the open failure reaches Bale's normal failure replan, never CPU dav1d at 4K. FastSeek stays on.
  `bale_tonemap_output_width/height` = the display size when the video is larger (bale_gpu area downscale),
  and `bale_tonemap=1` on an SDR display. A dav1d fallback ignores the stage keys.
- **BufferTime, decode-ahead and the texture cap (owner, 2026-11-18):** 250 ms at every resolution, 8 decode-ahead
  frames, and `bale_gpu_output_textures` (fork bale.56) = frames in 250 ms at the source frame rate + 4 in flight + 2
  (12 at 24 fps, 14 at 30, 21 at 60; no cap when the rate is unknown, since a cap below the buffer makes frames wait
  150 ms each) — `Rav1gPolicy.Route`, Rust `av1_decoder::output_textures`. `ffmpeg-tune buffer=`/`ahead=` and
  `rav1g-tune outtex=` override them. History: the first 200 ms / 5-frame cap starved the renderer (engine fps 21-38,
  bursts over 100); bale.46 decoupled the pools and bale.52/54 added the feeder (4 in flight), after which 4K AV1 on
  the console measured app memory 1225 MiB uncapped at 500 ms, 1179-1205 with cap 16 at 500 ms, and 1157-1182 with
  cap 12 at 250 ms, the steadiest (23.92-23.99 fps, 0 overruns, seeks ~1.1 s). The Xbox's practical ceiling is ~1.2 GB.
- **Provider knobs (wrapper bale.52):** `bale-debug.sh rav1g-tune [inflight=1-8] [perf=on|off] [parse=1|2]` (each also
  `default`; memory only, rav1g route only) set the fork's `bale_gpu_decode_inflight` (its feeder thread's units in
  flight, default 3; 4 since bale.54, which the owner watched as smooth), `bale_rav1g_perf=1` (rav1g's own CPU/GPU ms in the "Bale rav1g: delivery" line) and
  `bale_rav1g_parse` (frames in parse; 2 only when the decode call is still the limit). The throughput finding that
  led to the feeder: bale.50 measured rate ~21.7/s against 23.976 with an empty queue, ~93 ms request-to-delivery,
  where rav1g alone takes ~15 ms a frame when kept fed.
- **Prewarm (every build since 2026-11-26, owner; wrapper bale.48):** the fork's plain C export
  `int bale_rav1g_prewarm(void)` from FFmpegInteropX.dll (`Rav1gPrewarm`, DllImport with ExactSpelling) creates rav1g's
  process device and starts its ~99 pipeline compiles (about 6.5 s and 77 MiB on a Series X, 6 compile threads), so the
  first rav1g open does not do them itself (with 2 threads, inside the 45 s start budget). **First trigger: a resting
  Home** (owner, 2026-12-22; until then never on Home). Its rows have been on screen, and no button pressed anywhere in
  the app, for two seconds (`landing_page/home.rs`, `RustAppPage.Rest.cs`, `UiCollection.LastInput`), and at least one title on it is AV1:
  the server names the codec of each title's best file with its card (`overlay_summary.video_codec`), so nothing extra is
  asked for and a library without AV1 never pays (`Rav1gPolicy.PrewarmHome`, Rust `av1_decoder::prewarm_home`). It
  prepares every pipeline state, since the title isn't chosen yet. It needs rav1g 0.9.0-alpha.4, whose threads build at
  the lowest priority and raise only the states a stream waits for. Measured on a Series X (2026-12-22): 2 UI calls over
  33 ms during the build, none over 100 (alpha.2: 21 and 1); a key press takes 177 ms at the 95th percentile (174
  without a build, alpha.2 336); an HD film opened as the build starts opens as fast as without one, a 4K AV1 film in
  7.5-8.0 s instead of 4.2-5.0 (alpha.2 8.8). The prepare bits below, without `RAV1G_PREPARE_ONLY`, name the states Home's
  first AV1 title needs; rav1g builds those first from 0.9.0-alpha.5 on, earlier ones ignore them. Measured with its
  candidate the same day, on a film whose decoder asks 3 s into the build: a 1080p SDR one waits 0.55-0.63 s (without the
  bits 1.8), a 4K HDR10 one 0.95-0.99 s (without 2.0, alpha.4 3.1), and no frame is missed while the rest builds.
  **Second trigger: the Detail page**, for a title Home doesn't show or one opened before Home rested, when it shows a
  playable item whose selected or Auto version (the readout's `formatting::select_version`)
  will play on rav1g. `Rav1gPolicy.PrewarmCandidate` (Rust `av1_decoder::prewarm_candidate`) decides it as a playback's
  claims and route would: the decoder is rav1g, software AV1 is claimed (a measured console), rav1g.dll is usable (the
  library check, awaited on the pool) and the AV1 claims admit the version (`formatting::decodes` over dav1d's 1080p60
  and rav1g's 2160p60 40 Mbps entries), so the server sends the original and its software AV1 route takes rav1g. A
  version they refuse (4K above 40 Mbps, 8K, a profile other than Main) is transcoded and gets none. Once per process (a
  process-wide flag besides the fork's own idempotence, so a later Detail page costs one read), on the thread pool (the
  UI thread reads the flag and queues the rest), never while a player holds playback resources
  (`PlaybackResources.Lifetime.Active`: a rav1g playback's own open makes the device, and beside any other playback the
  6 compile threads would only compete with it), never at app start (`Rav1gReleaseTests` scans every Xbox
  source for callers), never with an unusable library. Debug builds pass the captured `av1-decoder` switch and
  `av1-claim` (2160 carries rav1g's entry) and keep the switch's own trigger: `bale-debug.sh av1-decoder rav1g` asks at
  once. Skipped when the pinned wrapper is older than bale.48 (`Rav1gPolicy.PrewarmSupported`) or rav1g.dll is not
  packaged; a missing export is caught. The log reads `player: rav1g prewarm started (return 0)`, `already started
  (return 1)` or `failed (could not start its thread) (return -1)`, then (debug FFmpeg log provider, installed at launch
  since 2026-11-28 so a Detail-page prewarm logs before any player opens) the fork's
  `ffmpeg: Bale rav1g: prewarm ready ms=N (device ms=D pipelines=S)` (wrapper bale.85+: N lasts until every pipeline
  state exists, S is the wait's status, 0 = OK; before bale.85 N stopped at device creation and missed the compiles). **Prepare bits (wrapper bale.86, rav1g 0.9.0-alpha.1, interface 4):** with a
  known bit depth the Detail page calls `bale_rav1g_prewarm_prepare(prepare)` instead, which compiles only the
  version's states (rav1g.h `RAV1G_PREPARE_*`, `Rav1gPolicy.PrewarmPrepare` / Rust `av1_decoder::prewarm_prepare`):
  `RAV1G_PREPARE_ONLY` (0x40000000) | bit depth (8-bit 1, more 2) | the display pass the route will run: PQ 8 / HLG 16
  on a known SDR display (none on an HDR one), SDR 4 when SDR is larger than the display mode or BT.2020 SDR is mapped
  for an SDR display. Film grain and super-resolution are not in the catalog; a stream that needs a state the prewarm
  left out compiles it at its decoder's creation (the fork passes the key frame's stream info), so a wrong guess costs
  time only. The display facts (raw mode size, HDR) are read on the UI thread, for an AV1 version only. An HDR10 title on
  the SDR display is `prepare=0x4000000A` (rav1g's test player: 56 of 96 states, 5.8 s instead of 7.9 s on 4 threads).
  Logs: Bale's `player: rav1g prewarm started prepare=0x.. (return 0)`, the fork's `Bale rav1g: prewarm started
  (prepare=0x..)`, `prewarm ready ms=N (device ms=D pipelines=S prepare=0x..)`. Without any prewarm, the first AV1 stream
  creates the device with only its own states on 4 threads (`Bale rav1g: device created (threads=N prepare=0x.. ok=N)`).
  **Resume fix (bale.90):** a sample request cancelled around a seek used to disable the GPU stream while the
  reader dropped video packets, so the decoder ran on after a gap of units and its parse desynced (the 600 s resume
  fell back to dav1d). The feeder now pauses on a cancel and keeps its packets; a unit still lost forces drain +
  flush + wait for a key frame (`resync (units lost)`), and a corrupt frame resyncs the same way instead of failing.
  **Damage (bale.145, rav1g 0.9.0-alpha.6):** a corrupt frame no longer resyncs. Only the frames that depend on it are
  missing and the next unit is fed as usual (`decoding goes on`); 60 failed units in a row without a frame resync as before.
  **Seek flush (bale.86):** after a seek's drain the fork calls `rav1g_decoder_flush`, which drops the frames in flight
  and every reference, so a resume's first frames never name a cancelled frame (0.2.810's first-open
  `CORRUPT_FRAME`, hr=0x80042B27); `Bale rav1g: flush failed (hr=..)` only on error. **Memory:** the device and pipelines stay resident for the process (the
  fork's idle reading: app 228 MiB before, 275 MiB after), the allocation the first rav1g open makes anyway; a Detail
  page whose AV1 version is then not played keeps that much of the 3328 MiB app pool (2857 MiB DXGI budget). Console
  check pending (test list below).
- **UI thread (all routes, after the 2026-11-18 deadlock):** with `av1-decoder rav1g` the fork's `get_image` waited
  (fixed in bale.48) while the sample thread held the wrapper's source lock, and the UI thread blocked in
  `CurrentVideoStream` for the stats panel, which stopped the start budget (driven from the UI tick) and the debug
  server. The fork lists the members that take that lock (its bale/README.md, "rav1g prewarm and threading notes"),
  and its `PlaybackSession` setter does too. Bale's rule and how each call is placed:

  | Call | Where | Thread / when |
  |---|---|---|
  | `CurrentVideoStream`, `CurrentAudioStream` (HUD Stats tab, debug stats, `where`/`stats`, `DebugVideoMediaType.Refresh`) | `PlayerPage.HudStats.cs`, `PlayerPage.Stats.cs`, `DebugVideoMediaType.cs` | Was the UI tick during playback; now the mount's `FfmpegStreams` snapshot (`FfmpegStreamSnapshot` over Core `BackgroundSnapshot`): read once at open, refreshed on the thread pool (one read in flight, requests meanwhile coalesce into one more) on MediaOpened, an audio switch and each HUD/stats refresh; the UI shows the last completed read and never waits |
  | `CurrentVideoStream` for `Rav1gActive` | `PlayerPage.Media.cs` mount | Open time (after creation, before `CreateMediaPlaybackItem`): now the snapshot's open read |
  | `CurrentVideoStream` in `ValidateVideoDecoders` (DV7) | `FfmpegSource.cs` | Open time, before the item exists |
  | `CurrentVideoStream` | `FfmpegVideoOutputGuard.OnSampleRequested` | Sample thread (MSS `SampleRequested`, after the wrapper's own handler returned): fine |
  | `PlaybackSession =` | `PlayerPage.Media.cs` | Was MediaOpened on the UI thread (the MSS already started); now set before `player.Source`, when no sample thread exists. Engine mounts never had a session |
  | `CreateMediaPlaybackItem`, `GetMediaStreamSource` (BufferTime, guard, `MediaDevice`, frame delivery, media type, engine and present-engine sources) | `PlayerPage.Media.cs`, `PlayerPage.Present.cs`, services' constructors | Open time, before `player.Source` or the engine open |
  | `Close` via `FfmpegSource.Dispose` and via the item `MediaSource.Dispose` (MSS Closed → `Close(true)`) | `DisposeMount` | Was the UI thread at stop/seek/replan, while a sample request may wait; now a thread-pool continuation in the old order (item source, source, FFmpeg, streams, renderer device, cancellation), serialized across mounts; `MountPlanAsync` and the page's shutdown (before the idle trim) await it for up to 5 s without blocking, then log and continue |
  | `CurrentVideoStream`, `CurrentAudioStream`, `CreateMediaPlaybackItem`, `PlaybackSession =`, `AddExternalSubtitleAsync`, `Dispose` in the `playtest-ffmpeg`, subtitle and engine probes | `DebugServer.Ffmpeg.cs`, `DebugServer.Subtitles.cs`, `DebugServer.Engine.cs` | Debug-server request threads (UI work hops through `OnFfmpegUiAsync`): they can delay that probe's reply, never the UI |
  | `bale_rav1g_prewarm` (a plain C export, no `FFmpegMediaSource` member, so no source lock) | `Rav1gPrewarm` (a resting Home, the Detail page; debug `av1-decoder rav1g`) | Thread pool, never while a playback runs; it returns at once (the device and compiles run on the fork's own threads) |
  | `MetadataTags`, `PlaybackItem`, `StartBuffering`, `ExtractThumbnail`, filter setters | none | Not called |

  Not on the lock: `VideoStreams`, `AudioStreams`, `SubtitleStreams` (read in MediaOpened) return the open-time lists.
  `FfmpegUiThreadTests` pins the UI-thread files, the open-time read, the session order and the pool close.
- **Guard** (`FfmpegVideoOutputGuard` + `Rav1gOutputCheck`, attached on every rav1g mount in every build): direct output must carry
  the rav1g mark (media-type attribute `{6d553633-9287-4856-bc9f-0c23af00e184}` = UINT32 1, set by
  `BaleRav1gDecoder::DescribeOutput` on the stream descriptor), the source's depth (8-bit NV12, more P010; never NV12
  for 10-bit) and the container's colour as the catalog reports it (primaries, transfer, matrix; the HDR policy may
  omit BT.2020 primaries and HDR transfers but never changes them; PQ/HLG direct output on an SDR display means the
  stage declined and is rejected). Stage output must carry the tone-map mark as P010 limited BT.709, as today. No mark
  means the open fell back to dav1d: logged (`player: rav1g output unmarked …`) and shown in stats, not rejected (the
  chain's next decoder). A rejection fails the mount like any guard rejection.
- **Remount (every build):** when a rav1g mount fails after rav1g opened (the fork's latched `stream failed` → `NotifyError` →
  MediaFailed, or a guard rejection), the same plan is remounted once on dav1d/D3D11 **only with a known source
  height of at most 1080**, with no server replan, through
  the helper the console-downscale-declined remount uses (`RemountSamePlanAsync`). The attempt then stays on dav1d; a
  second failure takes the ordinary single replan. HDMI, embedded-subtitle and start-budget failures, and an open that
  already fell back to dav1d, take the replan directly. Above 1080 (regardless of downscaled output), or with
  unknown height, the ordinary decoder-failure replan withdraws software AV1 including the debug 2160 entry
  from the start request and every delivery; it never rebuilds the raised debug claim. Never loops.
- **Reading it:** the stats/`where` row `AV1 decoder` says what the open used: `rav1g direct · output WxH NV12|P010
  direct hdr=N`, `rav1g + stage · output … processed …`, `dav1d (rav1g fallback to dav1d (reason, status=0x…))`,
  `dav1d (no rav1g mark: open fell back)`, `rav1g failed: stream failed (reason, hr=0x…)`, `dav1d (remounted after a
  rav1g failure)` or `dav1d (rav1g unavailable)`, plus the library check's words (`rav1g.dll not packaged`, …) when it
  is not usable. Release builds' HUD Stats tab names the decoder `rav1g` (rav1g's D3D11 engine on a rav1g mount) or
  `FFmpeg software` (dav1d). The debug row combines the engine FFmpegInteropX reports
  (rav1g's provider reports the D3D11 engine, dav1d the software one), the guard's mark verdict and the fork's
  `Bale rav1g:` lines (debug FFmpeg log provider). The log carries `player: AV1 decoder rav1g buffer=… output=…
  tonemap=… library=…`, `player: AV1 open used rav1g|dav1d …`, `ffmpeg: Bale rav1g: active WxH bits=N slots=S …`,
  `… output WxH P010 direct hdr=0`, `… destroyed (frames=… blocked=…)` (pool counters at stream end) and, on a
  failure, `player: rav1g failed; remounting the same plan on dav1d`.
- **Package:** `scripts/rav1g.json` pins the release (tag, source commit, interface version, SHA256 of `rav1g.dll`,
  `rav1g.h` and `rav1g-licenses.zip`); `scripts/restore-rav1g.ps1` verifies them before the Windows build (every CI
  matrix entry, production included) and every MSIX, debug-server and production alike since 2026-11-26, carries
  `rav1g.dll` next to `bale_gpu.dll` with `Licenses/rav1g/`. CI (`scripts/check-rav1g-package.ps1`, fixture-tested by
  `scripts/test-rav1g-checks.ps1` for both builds) checks each package's hash, the 12 exports the fork resolves, no
  desktop CRT, and the `Microsoft.VCLibs.140.00` dependency the DLL's app CRT needs; only an empty pin
  (`"release_tag": null`) carries none, and the library check then keeps AV1 on dav1d at 1080p60. A new release:
  update every field of the pin, never a hash alone (and the interface version in `av1_decoder.rs` with the wrapper's).
- **Test build (debug-only CI override):** a manual run can package another getbale/rav1g release in the debug-server
  package without touching the pin. Take the three assets' SHA256s, then dispatch:

  ```sh
  dir=$(mktemp -d) && gh release download <tag> -R getbale/rav1g -p rav1g.dll -p rav1g.h -p rav1g-licenses.zip -D "$dir" && sha256sum "$dir"/*
  gh workflow run ci.yml --ref main -f rav1g_test_tag=<tag> -f rav1g_test_dll_sha256=<rav1g.dll SHA256> \
    -f rav1g_test_header_sha256=<rav1g.h SHA256> -f rav1g_test_licenses_sha256=<rav1g-licenses.zip SHA256>
  ```

  `restore-rav1g.ps1` restores that tag instead of `scripts/rav1g.json` (a temporary pin object, `Get-Rav1gTestPin`),
  verified exactly as a pinned release: the three hashes (either case), the header's interface version (the wrapper's,
  3) and the six licence files; `check-rav1g-package.ps1` then requires the test DLL's hash in the package, and
  `check-production-package.ps1` leaves rav1g to it in a debug-server package. The restore and package-check steps
  print `TEST rav1g build from tag <tag>`. All four values or none: hashes without the tag fail the run. A test build is
  for the debug-server package alone: with `production=true` the job's first step fails every matrix entry, and both
  scripts refuse it for a production package too (fixtures in `scripts/test-rav1g-checks.ps1`). `deploy-xbox.sh` takes
  push runs only, so install the test build with `BALE_RUN_ID=<run id> scripts/deploy-xbox.sh`. A dispatch on `main`
  shares the push builds' concurrency group: it cancels an in-flight push build of `main`, and a later push cancels it.
- **Console test list** (the fork's design §9; check the rav1g thread and that `uwp_dx12_player.exe` is not running
  first): `av1-decoder rav1g`, then `play <id>` and `stats`/`where` for each.
  1. Parity with dav1d: the same AV1 clips up to 1080p (8-bit, 10-bit, film grain) with `av1-decoder dav1d` and
     `rav1g`; compare screenshots at the same `start=`.
  2. Heavy 4K in real time (needs `av1-claim height=2160`): `CPU`, `Late frames`, `Xbox memory`, `mem` at a fixed idle
     offset.
  3. HDR AV1 tone-mapped on SDR (only when the plan delivers the HDR original; the server normally tone-maps AV1), and
     4K SDR AV1 downscaled: 40 opens (`play` loop) for the platform-leak check.
  4. Seeks forward/back 20× (`seek`), stop/start 20×; the `destroyed (…)` pool counters stay steady.
  5. Fallbacks: a build with `"release_tag": null` (missing DLL → `player: rav1g.dll not packaged`, AV1 claim
     `1080p60 (dav1d; …)`, no rav1g route), and a forced 1080p stream failure to see the one dav1d remount. Above 1080,
     an open/runtime decoder failure must replan to server transcode.
  6. Release build (`BaleDebugServer=false`, only with the owner's go-ahead for a production package): the log's library
     line and AV1 claim, a 4K60 AV1 title at or under 40 Mbps on rav1g, the HUD's `rav1g` decoder row.
  7. Detail prewarm, each from a fresh launch without the `av1-decoder` call (it prewarms by itself): `open <id>` of a
     title whose Auto version is AV1 logs `player: rav1g prewarm started (return 0)` once and the fork's `prewarm ready
     ms=N`, and a later `play` opens without the compiles; a second AV1 Detail page logs nothing more; an HEVC-only
     title's Detail page logs none; `mem` before and after the prewarm.
  8. Home prewarm, from a fresh launch: Home with an AV1 title in its rows logs the same two lines about 2 s after the
     last key press, and never while keys keep coming; a Home without one logs none. `ui-delay` with keys pressed
     during the build shows whether browsing still feels the same.

## Debug: IMFMediaEngine rendering mode (windowless swap chain)

`scripts/bale-debug.sh playtest-present <url|@file> [seconds] [target=…] [hdr=on|off]` plays a URL
through IMFMediaEngine with `EnableWindowlessSwapchainMode`, sets the engine's swap chain handle on a
full-screen `SwapChainPanel` (`ISwapChainPanelNative2::SetSwapChainHandle`, UI thread) and reports
the engine statistics (rendered, dropped, corrupted, fps, jitter, delay) and the display mode before,
during and after. This is the only lower-level mode that can keep the system HDR10 / Dolby Vision
presentation; frame-server mode (`playtest-engine`) cannot. Debug only; production stays on
MediaPlayerElement until this is verified on the console.

**Results (0.1.584, 2026-11-17, SDR display 1920x1080@59.94, public Jellyfin 1080p test clips, 15 s):**

| Clip | Rendering mode | Frames rendered / dropped | fps | CPU |
|---|---|---|---|---|
| HEVC HDR10 | presents full screen, system tone-mapped to SDR | 766 / 0 | 60.0 | 0.13 cores |
| DV Profile 8.1 | presents full screen | 885 / 0 | 59.9 | 0.17 cores |
| DV Profile 5 | `MF_E_INVALIDMEDIATYPE` (0xC00D36B4) right after play | — | — | — |

DV Profile 5 fails the same way through MediaPlayer (`playtest`), so it is the console on an SDR
display, not rendering mode. The swap chain handle arrives about 100–130 ms after canplay. The HDR10
run's ratio of 0.85 is 2.3 s of network buffering at start. Untested: an HDR10/DV display (the
`hdr=on` switch, real passthrough), 4K, audio, seeking.

**Library playback (0.1.587, 2026-11-17, same SDR display).** Library media needs Bale's auth headers,
so `scripts/bale-debug.sh present-engine <seconds>` makes the real player hand its authenticated Rust
range stream to the engine (`MFCreateMFByteStreamOnStreamEx` + `SetSourceFromByteStream`) instead of
MediaPlayer, then leave. The panel is sized to the screen's raw pixels and scaled back to view pixels
(before 0.1.586 only the top-left quarter showed), and follows DPI/window/HDMI mode changes.

| File (MKV, played directly) | Result (30 s) |
|---|---|
| 1080p version (Auto on SDR) | correct framing, real time, 0.11 cores; 490 rendered / **113 dropped**, jitter 1.6 (24 fps on a 59.94 Hz output) |
| 4K DV 8.1 version | correct framing and colour on the first frame, then **frozen**: 2 frames rendered while the audio clock ran |

Open: why 1080p24 drops ~19% on a 60 Hz output (needs a 24 Hz mode test), and why 4K DV stalls on an
SDR display (try the HDR10 4K version, or an HDR display). Production stays on MediaPlayerElement.

**Frame accounting (0.1.588, 2026-11-17, 1080p24 MKV, 59.94 Hz).** `present-engine <s> frames` runs
frame-server mode on the player's stream: every decoded frame is a stream tick, nothing is presented.
Both modes print `Frame accounting` (counted vs position × the plan's frame rate) and rendering mode
prints a per-second `Timeline` of rendered/dropped.

| Run | Counted | Expected | Drops |
|---|---|---|---|
| frames (decoder) | 686 decoded + 16 dropped | 702 | 16, decoder keeps up |
| present #1 | 692 rendered + 12 dropped | 714 | all 12 in the first 2 s, then 24/0 every second |
| present #2 | 706 rendered + 2 dropped | 709 | both in the first 0.5 s, then 24/0 every second |

Rendering mode on this file is clean after startup; the 113–143 drops of the earlier 0.1.585/0.1.587
runs did not reproduce (cause unknown; the timeline will show where if they return).

**4K DV 8.1 MKV (0.1.588, same SDR display).** Frame-server (`frames`): 644 decoded + 31 dropped of
700 expected at real time, 0.17 cores, `TransferVideoFrame` mean 3.4 ms: the decoder keeps up.
Rendering mode: `Timeline 1/0 0/0 ×7, 4 26 24 24 25 23 25 24 23 21, 4, 0/0 ×11`: about 8 s with no
frames, about 10 s of clean 24 fps, then no frames again, while the clock advanced and nothing
counted as dropped (224 of 703). No HDMI/display change was logged. So the stall is in rendering
mode's presentation of DV on an SDR display, not the decoder or the stream; re-test on an HDR/DV TV.

**Routed (0.1.591, 2026-11-17, same SDR display).** `present-engine` now hooks in after routing and
hands the engine the source the mount built. With a caller media source the engine returns no swap
chain handle until the output rectangle is set, so the probe calls `UpdateVideoStream` before
`GetVideoSwapchainHandle` (Chromium's order); the handle then arrives at once. Each call returns a new handle that
the caller must close (2026-12-25): one left open keeps the film's swap chain, about 25 MiB in 1080p, until the app ends, and no
count of the app shows it.

| File | Route | Result (30 s, rendering mode) |
|---|---|---|
| 4K DV 8.1 MKV | FFmpeg d3d11va + console tone map (DV layer untouched) | 710 rendered / 0 dropped, 24 every second, 0.31 cores, correct picture |
| 1080p MKV | FFmpeg demux, system decoder passthrough | 722 rendered / 0 dropped, 24 every second, 0.11 cores |
| 4K DV 8.1, frames mode | as above | 711 decoded of 711 expected, 0.23 cores, transfer 4.6 ms |

The earlier 4K DV stalls came from handing Windows' own reader the raw file (its DV path on an SDR
TV); Bale's routing never does that on a non-DV display. Rendering mode is clean on both routes.

**Debug engine player (`present-engine <n> player`, 0.1.593).** The routed source plays in a
`bale_gpu` engine session with sound, Bale's key map and a live stats pane. Verified on 4K DV 8.1
(tone-map route): opens in 0.09 s at the saved position, 24–25 frames shown per second, 0 dropped;
pause/play, ±10/30 s skips and debug-server seek work; Back leaves cleanly. HLS through FFmpeg plays
but stops at the end of its coverage window (~28 s): the engine player has no reanchor. Windows' native
HLS (`hls-engine native`) cannot be handed to the engine: the `MediaSource` wrapper has no
`IMFGetService`, and the `AdaptiveMediaSource` has one but `MF_MEDIASOURCE_SERVICE` fails
(`0x80004002`, 0.1.595). Bale's default HLS engine (FFmpeg) works.
No subtitles, no progress reports. **Fork note:** FFmpegInteropX FastSeek works only when
`FFmpegMediaSource.PlaybackSession` is a MediaPlayer session (FFmpegMediaSource.cpp ~l.3184); the
engine player sets none, so every seek is a full seek. For software AV1 that is the 4K seek that ran
zero-copy out of GPU memory (`0x8007000E`); check 4K AV1 seeks in the engine player before using it
for AV1.

**Engine player on forward-only deliveries (0.1.597).** IMFMediaEngine ends at the duration it reads
at load, and FFmpegInteropX reports a forward-only input's probed length (4–28 s on HLS) and grows it
with `AutoExtendDuration`, which MediaPlayer follows and the engine does not. In engine mode the
mount turns auto-extend off and the engine player sets `mss.Duration` to the title's remainder from
the mount's origin; forward-only mounts open at 0 on their own clock (as `OnMediaOpened` does), and
reconnects are capped at three in a row without frames. Seeks take the normal player's paths (HLS
remount inside the window, else server reanchor). Console: forced HLS played past the old stop
(duration 527 s), a skip reanchored at 108 s and a seek to 400 s landed at the 398.667 s keyframe,
0 dropped; forced progressive opened with 527 s and a seek to 300 s landed at 296.5 s. This test
title has no chapters.

**Engine player seeks (0.1.598).** Seekable routes seek with `SetCurrentTimeEx` approximate mode and
the stats pane reports the landing. Console: 1080p FFmpeg passthrough 300 s → 300 s (391 ms); 4K DV
d3d11va + tone map 100/250/401/450 s → 100/250.016/401/450.021 s (532–891 ms). Every landing is
frame-exact, so FFmpegInteropX's MediaStreamSource ignores the engine's approximate mode and still
does a full seek without a MediaPlayer session; a fork-side FastSeek switch is needed for software
AV1. Trigger taps merge (three quick +30 s taps → one seek, +90 s); hold scan needs a real
controller (the debug server has no key hold).

**Sessionless FastSeek (wrapper 2.1.0-bale.30, Bale 0.1.599).** The engine player sets
`bale_fast_seek_without_session=1`: FastSeek without a MediaPlayer session, backward-only keyframe,
reported via `SetActualStartPosition` (log `Bale seek: sessionless fast seek target=.. landed=..`).
Console, 4K AV1 10-bit SDR software decode (debug `av1-claim 2160`): seeks to 600/1800/900/3000/120 s
landed on keyframes 0.6–6.6 s before the target in 0.8–2.1 s, and a four-tap burst merged into one
seek; no `0x8007000E`, playback continued at ~24 fps (12 frames dropped in total, all around the seeks).

**Owner check (0.1.601, 2026-11-17).** With a controller: engine player hold-scan, A pause/play,
picture and sound in sync, stats pane all fine. The owner's display is a 1080p SDR FreeSync
monitor; Xbox's *Allow 24 Hz* is greyed out (no 24 Hz mode), so 24 fps keeps 59.94 Hz 3:2
pulldown under the whole-multiple matching rule.

## Engine player becomes the main path (owner, 2026-11-17)

Owner decision: IMFMediaEngine (rendering mode) replaces Windows MediaPlayer once it matches it; HDR/DV
display work on the engine path waits for a capable display.

1. **Native HLS removed.** Windows' AdaptiveMediaSource can't feed the engine; HLS always plays through the
   Rust HLS reader and FFmpeg (a playlist the reader refuses fails to a replan). `hls-engine` switch gone.
2. **`PlaybackBackend`** (`Services/PlaybackBackend.cs`): the page drives a MediaPlayer-shaped backend
   (play/pause, opened/ended/failed, a session with position, state, can-seek, rate, video size, seekable
   ranges and their events, plus audio/video track listing and selection). `MediaPlayerBackend` wraps
   MediaPlayer and keeps it reachable for the element, command manager, FastSeek session and debug observers.
3. **`EngineBackend`** (`Services/EngineBackend.cs`, bale_gpu ABI 16): the Rust session on a raw-pixel
   SwapChainPanel in the player's video host; a 100 ms state poll raises the events; tracks come from the
   engine's stream list (new `stream_count/stream_info/select_stream`). Debug switch
   `player-backend engine` (memory only).

**Console, 0.1.618 (2026-11-17), engine backend, Bale Test:** direct play (FFmpeg route) opened in ~220 ms;
pause/resume, a native seek (300 s, landed 300.1), trigger skip (+30 s), local audio switch (no replan;
Info "Dolby Digital · Stereo"), end → Up Next countdown → next episode on the engine, and forced HLS
(segment start, server reanchor seek, engine reopen ~140 ms) all worked. Owner: picture sharp and full
screen, the switched audio really changed, controls/Options/subtitles draw correctly over the video, hold
scan smooth.

Remaining before the engine is the default: media remote / Guide controls (MediaPlayer's command manager
is gone on the engine), engine rows in the stats pane, display mode switching on the engine path (on hold).

**Phase 5 (2026-11-17): the engine is the default player.** Release and debug builds play through
`EngineBackend`; the media remote and Guide tile go through `EngineSystemControls` (SystemMediaTransportControls).
If the engine cannot open an attempt's stream, that attempt remounts on Windows MediaPlayer
(`Attempt.EngineRefused`). The debug switch `player-backend mediaplayer` keeps MediaPlayer for comparison
(memory only; engine after restart). Still to confirm on the console: the media remote and Guide tile with the
engine, and a production build (CI builds the debug package only).

**Engine output depth (2026-11-18, owner's revised bit-depth rule).** Work at source depth, deliver at
display depth: each mount's swap-chain format is capped at the current HDMI mode (`EngineOutputPolicy` →
`engine_output.rs`, passed per open through `bale_gpu_engine_session_open_target`, bale_gpu ABI 14). P010
frames get R10G10B10A2 for HDR/HLG passthrough (not console tone-mapped). For SDR output, including console
tone-mapped HDR, P010 gets R10G10B10A2 only at 30 bpp or more; below that or with unknown display depth it
gets B8G8R8A8. AV1 follows the same rule: its temporary exception (P010 → R10G10B10A2 on every display, so
decoder development kept realistic 10-bit resource use) ended on 2026-11-26 with rav1g as the default AV1
decoder (owner). NV12 and unknown frames always keep B8G8R8A8. Decoders, tone map,
scaling and the reported `frames` stay at their existing depth (source, else catalog bit depth/pixel format,
else HDR/DV implies 10-bit; the SDR area downscale still writes P010 for 8-bit sources too). HDMI bpp is read
on the UI thread at engine open and logged (`player: engine output=... frames=... display=24bpp reason=...`).
Debug `output-depth display|source` selects this ceiling (default `display`, as in release) or the old P010 →
R10G10B10A2 behaviour for all displays. Debug `engine-target` (`auto` default, or force `bgra`/`rgb10`/`fp16`)
still wins over everything. Both switches are memory only and apply on the next engine open.
See "First 10-bit video after a boot slows the console GPU" below for the reason for the display ceiling.

**Stage output at display depth (phase 2, 2026-11-19; AV1 since 2026-11-26).** On an 8-bit SDR display the
console stage itself delivers 8 bits: when the route uses the stage (tone map or SDR downscale), the current HDMI
mode is below 30 bpp (or unknown) and not HDR passthrough, the debug `output-depth` is `display`, and bale_gpu
reports `BALE_TONEMAP_OUTPUT_NV12_DITHERED`, `engine_output.rs` returns `stage_output_depth` 8. AV1 is no longer
excepted (owner, 2026-11-26): on the rav1g route the tone map is the route's own `ConsoleToneMap` and the SDR
downscale rav1g's display pass (`Rav1gRouteDecision.DownscaleStage`, `rav1g_downscale`, since route.rs keeps AV1
off the console downscale), and with depth 8 rav1g's display pass writes ordered-dithered NV12 itself, after grain
and tone map (rav1g 0.7.0-alpha.1+, pinned 0.9.0-alpha.10; the fork's BaleRav1g.h maps the key into the pass's depth).
Its threshold is R2 quasirandom, and since 2026-11-26 bale_gpu's stage dithers with the same R2 threshold by default
(owner), so both routes write the same 8-bit codes for the same value. A rav1g mount without a stage (the source
fits the display, no tone map) keeps its direct output at the source depth, and the engine's B8G8R8A8/R10G10B10A2
target follows the display as for any codec.
`FfmpegSource.ApplyStageOutputDepth` then sets the fork key `bale_tonemap_output_depth=8` (beside
`bale_tonemap_output_width/height`; unset keeps P010), the stage writes ordered-dithered NV12 in the same pass
(half the stage's output frame memory, one rounding at full precision; rav1g's R2 threshold since 2026-11-26, after a
console bench found it no slower than the static 8x8 Bayer it replaced, which debug `tonemap-debug bayerdither` still
selects; docs/gpu-tone-map.md), and the engine
decision reads `frames=nv12 target=bgra reason=console stage writes dithered NV12 (SDR 8-bit display)`.
`FfmpegVideoOutputGuard` (and on the rav1g route `Rav1gOutputCheck`, Rust `output_verdict`'s `nv12_requested`)
accepts that NV12 only with the tone-map mark, and still accepts marked P010.
Each FFmpeg open logs `player: stage 8-bit output requested|not requested (<reason>)`. This needs a fork
wrapper that reads `bale_tonemap_output_depth` (it applies the key on every stage route, D3D11 and rav1g);
older wrappers ignore the key and keep P010, which then plays as before with the B8G8R8A8 target.

**First 10-bit video after a boot slows the console GPU (2026-11-18, bisect with rav1g timing).** The first
10-bit video output after a console boot leaves the GPU slow for a while: rav1g's j4k40 GPU time went from
18.6 to about 30 ms, ext_borders rose 7x, and Bale's own playback still dropped no frames.
- **Not Bale's engine path:** it happens on both the engine (R10G10B10A2) and the MediaPlayer backend, where
  Windows picks the format.
- **The decoder doesn't matter:** HEVC hardware and dav1d/D3D12 both trip it. The same films with B8G8R8A8
  forced stay clean, and later 10-bit plays in the same boot are clean.
- **Usually short:** it normally wears off within 2 minutes. One afternoon case lasted 35+ minutes, after
  longer, repeated 10-bit viewing.
- **Consequence:** the revised engine policy avoids 10-bit presentation on 8-bit SDR outputs, except for
  an explicit debug override (the temporary AV1 development exception ended on 2026-11-26). Before GPU timing runs, do not
  take a reading within a few minutes of the first 10-bit play after a boot.

**No longer reproduces (2026-11-23, console OS 26100.9673, build 261116).** Restart before each play, 60 s of
the same 1080p HEVC Main 10 SDR clip on a 24 bpp display, rav1g j4k40 health run before and at +0/+2/+5 min
(GPU busy / inter / ext_borders, baseline ~11.7 ms / 1.01 / 0.047). All clean, no reading moved:
- Windows' own player (MediaSource.CreateFromUri, full screen): clean.
- FFmpeg source → system decoder (HEVC_ES passthrough), MediaPlayer backend: clean.
- Same, engine backend with the output forced to R10G10B10A2 (`engine-target rgb10`, the 11-18 trigger): clean.

The source description doesn't matter either: Windows' MP4 source hands the decoder 21 attributes (sequence
header, level, colour tags), the MSS only 8 (`video media type attrs` log lines), and both stay clean. The
console had taken an OS update since 11-18 (dev-mode sign-out on 11-23), so the likeliest reading is that the
update fixed it; the 11-18 OS build wasn't recorded. The display-depth output policy is unchanged.
