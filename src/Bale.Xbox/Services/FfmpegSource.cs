using System.Globalization;
using Bale.Core.Playback;
using Bale.Core.Settings;
using FFmpegInteropX;

namespace Bale.Xbox.Services;

internal static class FfmpegSource
{
#if DEBUG_SERVER
    internal static MediaSourceConfig Configuration(PlaybackRouteDecision route)
        => Configuration(route, new DebugFfmpegInputTuning());

    /// <param name="rav1g">This mount's AV1 decoder decision (Rav1gPolicy.Route); null or not rav1g is dav1d.</param>
    /// <param name="sdrWhiteNits">The attempt's captured SDR Brightness, the device setting; ffmpeg-tune white= wins.</param>
    internal static MediaSourceConfig Configuration(PlaybackRouteDecision route, DebugFfmpegInputTuning tuning,
        Rav1gRouteDecision? rav1g = null, int sdrWhiteNits = SdrBrightness.DefaultNits,
        DolbyDecoderRoute dolbyRoute = DolbyDecoderRoute.System)
#else
    /// <param name="rav1g">This mount's AV1 decoder decision (Rav1gPolicy.Route); null or not rav1g is dav1d.</param>
    /// <param name="sdrWhiteNits">The attempt's captured SDR Brightness, the device setting.</param>
    internal static MediaSourceConfig Configuration(PlaybackRouteDecision route, DolbyDecoderRoute dolbyRoute, Rav1gRouteDecision? rav1g = null,
        int sdrWhiteNits = SdrBrightness.DefaultNits)
#endif
    {
        // Debug captures only our safe Bale diagnostics; production keeps the native logger off.
        FfmpegLogging.Configure();
        // Software frames through the console stage (phase B), for the software fallback log lines.
        var stageWords = route.ConsoleToneMap ? "; console tone map" : route.ConsoleDownscale ? "; console downscale" : "";
#if DEBUG_SERVER
        // Debug software fallback past the release bounds (ffmpeg-tune swfallback=on, or decoder=software;
        // docs/software-decode.md): any H.264/HEVC/VP9 the console's decoder can't take decodes in FFmpeg software, for
        // measurements, through the route's stage (swfallback; decoder=software drops it). Release builds take only the
        // route's bounded fallback below and refuse the rest.
        if (!route.SoftwareFallback && tuning.SoftwareFallbackAdmits(route))
            Log.Info($"player: debug software fallback codec={route.VideoCodec} {route.VideoWidth}x{route.VideoHeight} (past the release bounds{stageWords})");
        else
#endif
        // A hardware codec's software route plays only as the route's bounded fallback (a claimed software envelope admits the
        // file; phase B: through the stage where one applies); otherwise the open fails and the replan withdraws the codec.
        if (!route.UseFfmpeg || (route.SoftwareVideo
            ? !SoftwareDecodePolicy.VideoCodecs.Contains(route.VideoCodec!) && !route.SoftwareFallback
            : route.VideoCodec is not null && !SoftwareDecodePolicy.SystemVideoCodecs.Contains(route.VideoCodec)))
            throw new InvalidDataException("The video codec cannot use the local fallback.");
        if (route.SoftwarePreferred)
            Log.Info($"player: software decode codec={route.VideoCodec} {route.VideoWidth}x{route.VideoHeight} (Hardware Decoding 4K Only{stageWords})");
        else if (route.SoftwareFallback)
            Log.Info($"player: software fallback codec={route.VideoCodec} {route.VideoWidth}x{route.VideoHeight} (past the hardware decoder{stageWords})");
        if (route.DolbyVision7BaseLayer && route.VideoCodec != "hevc")
            throw new InvalidDataException("DV7 base-layer playback requires HEVC.");
        var config = new MediaSourceConfig();
        // Exact seeks (docs/player-plan.md, 2026-11-16): upstream's fast seek jumps to the nearest
        // keyframe, 4.5-10 s off and often late, skipping content. The normal backward seek lands on
        // the target; Media Foundation and d3d11va start presenting there (console-verified 0.1.557).
        // Keep the existing fast-seek policy for software video: its earlier zero-copy route uploaded
        // every frame from the keyframe, and a 4K seek ran out of GPU memory (0x8007000E) on 0.1.558.
        config.General.FastSeek = route.SoftwareVideo;
        // The rav1g route owns AV1's tone map and downscale (rav1g's display pass, or the fork's stage on rav1g's frames):
        // an HDR AV1 original promised the console tone map (PlaybackClaims) plays only there, under its marked-output guard.
        var rav1gStage = rav1g is { Rav1g: true } && route.SoftwareVideo && route.VideoCodec == "av1";
        // H.264 joined the SDR downscale route on 2026-11-24 (route.rs); the fork's stage is codec-neutral. Software frames
        // take it from wrapper bale.80 (phase B; AV1 only on the rav1g route, which has its own stage).
        if (route.ConsoleStage && (route.VideoCodec is not ("hevc" or "vp9" or "h264") && !rav1gStage || !ConsoleToneMapRuntime.IsAvailable
                || route.SoftwareVideo && !rav1gStage && !ConsoleToneMapPolicy.SoftwareStageWrapperSupported(FfmpegWrapperVersion.Value)))
            throw new InvalidDataException("Console tone mapping is unavailable for this source.");
        // FFmpeg's HEVC decoder handles only nuh_layer_id 0 and does not apply the RPU.
        // d3d11va gets that base picture, never an opaque DV7 system-decoder bitstream. A software route's stage runs on
        // FFmpeg's software frames (phase B), so software stays forced there: Automatic could pick d3d11va instead.
        config.Video.VideoDecoderMode = route.SoftwareVideo ? VideoDecoderMode.ForceFFmpegSoftwareDecoder
            : route.RequiresD3D11 ? VideoDecoderMode.Automatic : VideoDecoderMode.ForceSystemDecoder;
        if (route.DolbyVision7BaseLayer && !route.ConsoleToneMap) config.Video.HdrSupport = HdrSupport.Enabled;
        // BT.2390, same defaults as the server. The SDR downscale route takes the same stage: the fork
        // runs bale_gpu's scale-only pass for BT.709 SDR larger than the output size (bale.39+). Since bale.80 the keys
        // run the stage on software frames too (swscale into a staging texture, then the same stage).
        if (route.ConsoleStage) config.FFmpegOptions["bale_tonemap"] = "1";
        // Stream-sized d3d11va decoder pools (fork bale.68+, in-band SPS since bale.79): the stream's DPB + 3 instead
        // of FFmpeg's 20 (4K HEVC 478 -> ~191-215 MiB). Release default since 2026-11-24 after the owner's long-play
        // check (30 min 4K HEVC HDR10, 0 missed, pool 8; a library MKV with in-band SPS: 9 surfaces). Unsupported codecs
        // and unreadable streams keep FFmpeg's pool inside the fork.
        if (!route.SoftwareVideo && route.VideoCodec is "hevc" or "h264" or "vp9")
            config.FFmpegOptions["bale_d3d11va_pool_from_stream"] = "1";
        var softwareVideo = route.SoftwareVideo;
#if DEBUG_SERVER
        if (rav1gStage) config.Video.VideoDecoderMode = VideoDecoderMode.ForceFFmpegSoftwareDecoder;
        // Choose the production mode first; default leaves it intact on every route.
        config.Video.VideoDecoderMode = DecoderMode(config.Video.VideoDecoderMode, tuning);
        softwareVideo = tuning.SoftwareVideo(softwareVideo);
#endif
        // AAC/MP3 use the winmd switches. The Dolby route is chosen once for the mount (docs/playback/audio-switch.md).
        config.Audio.SystemDecoderAAC = true;
        config.Audio.SystemDecoderMP3 = true;
        config.FFmpegOptions[FfmpegAudioSwitch.DolbySystemDecoderKey] = ((int)dolbyRoute).ToString(CultureInfo.InvariantCulture);
        var dolbyLevelMatch = dolbyRoute != DolbyDecoderRoute.System;
#if DEBUG_SERVER
        dolbyLevelMatch = tuning.DolbyLevelMatch ?? dolbyLevelMatch;
#endif
        if (dolbyLevelMatch) config.FFmpegOptions[FfmpegAudioSwitch.DolbyLevelMatchKey] = "1";
        Log.Info($"player: Dolby route = {dolbyRoute} (level match {(dolbyLevelMatch ? "on" : "off")})");
        config.Subtitles.AutoSelectForcedSubtitles = false;
        config.FFmpegOptions["rw_timeout"] = "10000000";
        ApplyDecodeTuning(config, SoftwareDecodeTuning.ForVideo(softwareVideo, route.VideoWidth, route.VideoHeight));
        // Software AV1 decodes on rav1g, the fork's GPU provider, on the rav1g route (owner, 2026-11-26: every build);
        // otherwise on dav1d on D3D11, whose grain is the GPU pass (owner, 2026-11-27: GPU grain only).
        // Other software codecs use the ordinary provider without AV1-specific grain options.
        if (rav1g is { Rav1g: true } && softwareVideo && route.VideoCodec == "av1")
        {
            ApplyRav1g(config, rav1g);
#if DEBUG_SERVER
            // Console-test knobs for the provider's feeder thread, rav1g's perf timings and parse depth (bale.52+), and
            // rav1g-tune display=off (the stage instead of rav1g's display pass): debug only, the route's keys above win otherwise.
            foreach (var (key, value) in DebugRav1gTuning.Options()) config.FFmpegOptions[key] = value;
#endif
        }
        else if (softwareVideo && route.VideoCodec == "av1")
        {
            ApplySoftwareVideo(config);
        }
#if DEBUG_SERVER
        if (tuning.Decoder is DebugFfmpegDecoder.System or DebugFfmpegDecoder.Software)
            config.FFmpegOptions.Remove("bale_tonemap");
        DebugFfmpegToneMap.Apply(config, tuning, FfmpegWrapperVersion.Value);
        DebugToneMapSwitches.ApplyOutput(config, FfmpegWrapperVersion.Value);
        DebugToneMapSwitches.ApplyRav1gDisplay(config);
        DebugFfmpegColorInfo.Apply(config, tuning, FfmpegWrapperVersion.Value);
        ApplyInputTuning(config, tuning, softwareVideo, route.VideoCodec);
        // ffmpeg-tune white= wins over the device setting for this attempt; default leaves the setting.
        if (tuning.SdrWhiteNits is { } white) sdrWhiteNits = white;
#endif
        // After every override that adds or removes the stage (bale_tonemap), in release builds as in debug ones.
        ApplySdrWhite(config, sdrWhiteNits);
        if (softwareVideo && route.VideoCodec == "av1") LogFilmGrainRequest(config);
        return config;
    }

    /// <summary>
    /// The source opens where the mount plays (wrapper bale.146), before it gives its first picture. Otherwise the engine first
    /// reads and shows itself the film's beginning, and then jumps.
    /// </summary>
    internal static void ApplyStart(MediaSourceConfig config, PlaybackStartWindow start)
    {
        // Software video lands on a keyframe wherever it goes (Configuration): any before the place will do. 0 would mean unset.
        var from = config.General.FastSeek ? 0.001 : start.From;
        config.FFmpegOptions["bale_start_ms"] = Milliseconds(start.Place);
        config.FFmpegOptions["bale_start_from_ms"] = Milliseconds(from);
        config.FFmpegOptions["bale_start_to_ms"] = Milliseconds(start.To);

        static string Milliseconds(double seconds) => Math.Round(seconds * 1000).ToString("0", CultureInfo.InvariantCulture);
    }

#if DEBUG_SERVER
    /// <summary>ffmpeg-tune openat=, after <see cref="ApplyStart"/>. False: the player has to seek to its start.</summary>
    internal static bool ApplyOpenAt(MediaSourceConfig config, DebugOpenAt? way)
    {
        if (way == DebugOpenAt.Seek) config.FFmpegOptions["bale_start_mode"] = "1";
        if (way == DebugOpenAt.Off)
            foreach (var key in new[] { "bale_start_ms", "bale_start_from_ms", "bale_start_to_ms" }) config.FFmpegOptions.Remove(key);
        return way is not (DebugOpenAt.Seek or DebugOpenAt.Off);
    }
#endif

    /// <summary>
    /// Settings › Playback › SDR Brightness (owner, 2026-11-24): the SDR white the console tone map maps HDR to on an SDR TV,
    /// the same for Bale's stage and rav1g's display pass (fork key <c>bale_tonemap_white_nits</c>, wrapper bale.77). Only on
    /// mounts that configure that tone map (<c>bale_tonemap</c>: the stage route, HDR or the SDR downscale, and the rav1g
    /// route when it tone-maps); the SDR downscale applies no curve, so there it changes nothing. Default, and any value
    /// outside the fork's 80-400 nits, leaves the key unset (the fork's 100 nits, as before), so it can never fail an open.
    /// Logs once per open that sends a white (the fork doesn't log it).
    /// </summary>
    internal static void ApplySdrWhite(MediaSourceConfig config, int nits)
    {
        if (nits == SdrBrightness.DefaultNits || nits is < SdrBrightness.MinimumNits or > SdrBrightness.MaximumNits
            || !config.FFmpegOptions.ContainsKey("bale_tonemap")) return;
        config.FFmpegOptions["bale_tonemap_white_nits"] = nits.ToString(CultureInfo.InvariantCulture);
        Log.Info($"player: tone map SDR white={nits} nits");
    }

    /// <summary>
    /// The dav1d path's grain is the GPU pass (owner, 2026-11-27: GPU grain only): the fork's private D3D11 staged upload
    /// and bale_gpu grain pass (fork mode 3, bale.60). The fork keeps CPU grain for a stream whose open-time probe fails.
    /// Neither needs D3D12 or public upload/zero-copy keys. Its capability claim and rav1g fallback stay capped at 1080p.
    /// </summary>
    internal static void ApplySoftwareVideo(MediaSourceConfig config)
    {
        config.FFmpegOptions["bale_film_grain_mode"] = SoftwareDecodeTuning.FilmGrainMode.ToString(CultureInfo.InvariantCulture);
    }

    private static void LogFilmGrainRequest(MediaSourceConfig config)
    {
        // Log the final request after debug overrides; the fork reports the probe's actual outcome.
        var mode = config.FFmpegOptions.ContainsKey("bale_dav1d_export_film_grain") ? "off"
            : config.FFmpegOptions["bale_film_grain_mode"] switch
            {
                "3" => "gpu-d3d11",
                _ => "cpu",
            };
        Log.Info($"player: dav1d grain request={mode}");
    }

    /// <summary>
    /// The rav1g route (the fork's bale/design-rav1g-provider.md; owner, 2026-11-26: every build). Always configure dav1d's
    /// D3D11 output with GPU grain for the fork's in-open fallback (missing library, interface mismatch,
    /// unsupported stream), capped at 1080 lines by wrapper bale.59: a taller stream whose GPU open declines fails to the
    /// normal replan, never CPU dav1d at 4K. The stage keys downscale SDR or tone-map PQ/HLG on an SDR display; a dav1d
    /// fallback ignores those keys. No zero-copy registration or upload keys.
    /// </summary>
    internal static void ApplyRav1g(MediaSourceConfig config, Rav1gRouteDecision rav1g)
    {
        ApplySoftwareVideo(config);
        config.FFmpegOptions["bale_av1_fallback_max_height"] = "1080";
        config.FFmpegOptions["bale_av1_decoder"] = "1";
        // Decode-ahead from Rav1gPolicy.Route (8, as dav1d above 1080p: since fork bale.46 the buffer no longer competes
        // with rav1g's pool). Debug ApplyInputTuning runs after this, so ffmpeg-tune ahead= still wins.
        if (rav1g.DecodeAheadFrames is { } ahead)
            config.FFmpegOptions["bale_decode_ahead_frames"] = ahead.ToString(CultureInfo.InvariantCulture);
        // Player-side texture cap (fork bale.56), from the frame rate (Rav1gPolicy.Route); debug rav1g-tune outtex= overrides it.
        if (rav1g.OutputTextures is { } textures)
            config.FFmpegOptions["bale_gpu_output_textures"] = textures.ToString(CultureInfo.InvariantCulture);
        if (rav1g.ToneMap) config.FFmpegOptions["bale_tonemap"] = "1";
        if (rav1g.OutputWidth is { } width && rav1g.OutputHeight is { } height)
        {
            config.FFmpegOptions["bale_tonemap_output_width"] = width.ToString(CultureInfo.InvariantCulture);
            config.FFmpegOptions["bale_tonemap_output_height"] = height.ToString(CultureInfo.InvariantCulture);
        }
        // rav1g's display output (fork bale.74, rav1g interface 2): rav1g writes the display-size, tone-mapped image where
        // the stage would run; the fork's default (unset) is the stage, so the rav1g route asks for it (owner, 2026-11-24:
        // the default, after 0% missed at 4K60 60M SDR and HDR10 vs the stage's 3-5% / 12-13%). Debug rav1g-tune
        // display=off restores the stage for A/B.
        config.FFmpegOptions["bale_rav1g_display"] = "1";
    }

    /// <summary>
    /// Wrapper patch 0022: decoded bitmaps of this one subtitle stream go to the overlay bound to the
    /// token (SubtitleOverlay.BindBitmaps) instead of becoming cues. Both options or neither.
    /// </summary>
    /// <summary>
    /// Hand MF display-sized SDR on the tone-map route: its video processor leaks driver state per open when
    /// it scales 4K SDR down itself (dies at ~23 opens); bale_gpu's linear-light area downscale ran 40/40
    /// (2026-11-17). A debug size override set by Configuration is kept.
    /// </summary>
    internal static void ApplyDisplaySize(MediaSourceConfig config, PlaybackRouteDecision route, (int Width, int Height)? display)
    {
        if (!route.ConsoleStage || display is not { } screen || config.FFmpegOptions.ContainsKey("bale_tonemap_output_width")
            || !config.FFmpegOptions.ContainsKey("bale_tonemap")
            || !ConsoleToneMapPolicy.DownscaleToDisplay(route.VideoWidth, route.VideoHeight, screen.Width, screen.Height)
            || !ConsoleToneMapPolicy.DownscaleWrapperSupported(FfmpegWrapperVersion.Value)
            || !ConsoleToneMapRuntime.SupportsDownscale) return;
        config.FFmpegOptions["bale_tonemap_output_width"] = screen.Width.ToString(CultureInfo.InvariantCulture);
        config.FFmpegOptions["bale_tonemap_output_height"] = screen.Height.ToString(CultureInfo.InvariantCulture);
        Log.Info($"player: tone map output fits {screen.Width}x{screen.Height} (video {route.VideoWidth}x{route.VideoHeight})");
    }

    /// <summary>
    /// Phase 2 of the bit-depth rule (AGENTS.md): on an 8-bit SDR display ask the fork's stage for dithered 8-bit NV12
    /// (<c>bale_tonemap_output_depth=8</c>, next to the output size keys) when the mount's EngineOutputPolicy decision
    /// says so; unset keeps today's P010. On the rav1g route the fork hands the same depth to rav1g's display pass, which
    /// dithers NV12 itself after grain and tone map (rav1g 0.7.0-alpha.1+; owner, 2026-11-26: AV1 follows the rule too).
    /// Older wrappers ignore the key and keep P010, which the guards still accept. Only when the stage is still configured
    /// (a debug decoder override may have removed it). Logs once per open.
    /// </summary>
    /// <param name="rav1gDownscale">The mount's rav1g route scales SDR down to the display (Rav1gRouteDecision.DownscaleStage):
    /// a stage route.rs does not mark (its tone map is the route's ConsoleToneMap).</param>
    /// <returns>True when 8-bit stage output was requested for this mount.</returns>
    internal static bool ApplyStageOutputDepth(MediaSourceConfig config, PlaybackRouteDecision route, EngineOutputDecision output,
        bool rav1gDownscale = false)
    {
        if (!route.ConsoleStage && !rav1gDownscale) return false;
        // bale_tonemap (the tone map, the console downscale), or the rav1g route's display-size output.
        var configured = config.FFmpegOptions.ContainsKey("bale_tonemap")
            || rav1gDownscale && config.FFmpegOptions.ContainsKey("bale_tonemap_output_width");
        var requested = output.StageOutputDepth == 8 && configured;
        if (requested) config.FFmpegOptions["bale_tonemap_output_depth"] = "8";
        else config.FFmpegOptions.Remove("bale_tonemap_output_depth");
        var reason = output.StageOutputDepth == 8 && !requested ? "stage not configured" : output.StageReason;
        Log.Info($"player: stage 8-bit output {(requested ? "requested" : "not requested")} ({reason})");
        return requested;
    }

    internal static void ApplySubtitleSink(MediaSourceConfig config, int? streamIndex, ulong token)
    {
        if (streamIndex is not { } index || token == 0) return;
        config.FFmpegOptions["bale_subtitle_stream"] = index.ToString(CultureInfo.InvariantCulture);
        config.FFmpegOptions["bale_subtitle_sink"] = token.ToString(CultureInfo.InvariantCulture);
    }

    /// <summary>
    /// Fork bale.84's caption tap (bale/README.md "In-band caption packet tap"): every packet of the playing H.264, HEVC
    /// or MPEG-2 video stream goes to the closed caption decoder registered under the token (ClosedCaptions.Register,
    /// 1..ClosedCaptions.MaxToken). A remount is a new media source and needs a new token (PlayerPage.Captions.cs
    /// StartCaptions gives each mount its own).
    /// </summary>
    internal static void ApplyCaptionSink(MediaSourceConfig config, ulong token)
    {
        if (token is 0 or > ClosedCaptions.MaxToken) return;
        config.FFmpegOptions["bale_cc_sink"] = token.ToString(CultureInfo.InvariantCulture);
    }

    internal static void ApplyDecodeTuning(MediaSourceConfig config, SoftwareDecodeTuning tuning)
    {
        if (tuning.DecodeAheadFrames is { } ahead) config.FFmpegOptions["bale_decode_ahead_frames"] = ahead.ToString(CultureInfo.InvariantCulture);
        if (tuning.Dav1dMaxFrameDelay is { } delay) config.FFmpegOptions["bale_dav1d_max_frame_delay"] = delay.ToString(CultureInfo.InvariantCulture);
    }

#if DEBUG_SERVER
    internal static VideoDecoderMode DecoderMode(VideoDecoderMode production, DebugFfmpegInputTuning tuning) => tuning.Decoder switch
    {
        DebugFfmpegDecoder.Auto => VideoDecoderMode.Automatic,
        DebugFfmpegDecoder.System => VideoDecoderMode.ForceSystemDecoder,
        DebugFfmpegDecoder.Software => VideoDecoderMode.ForceFFmpegSoftwareDecoder,
        _ => production,
    };

    private static void ApplyInputTuning(MediaSourceConfig config, DebugFfmpegInputTuning tuning, bool softwareVideo, string? codec)
    {
        if (tuning.ReadAhead is { } enabled)
        {
            config.General.ReadAheadBufferEnabled = enabled;
            if (enabled)
            {
                config.General.ReadAheadBufferSize = DebugFfmpegInputTuning.ReadAheadCapBytes;
                config.General.ReadAheadBufferDuration = DebugFfmpegInputTuning.ReadAheadCapDuration;
            }
        }
        if (tuning.ReadSize is { } readSize) config.General.FileStreamReadSize = checked((uint)readSize);
        if (tuning.HdrSupport is { } hdr) config.Video.HdrSupport = hdr ? HdrSupport.Enabled : HdrSupport.Disabled;
        // Seek-landing A/B: off is upstream's backward seek (no nearest-keyframe fast seek).
        if (tuning.FastSeek is { } fastSeek) config.General.FastSeek = fastSeek;
        // ffmpeg-tune pool= overrides the release default (set in Configuration) for A/B; default = the same codecs:
        // HEVC (4K 20 -> 8 surfaces, -287 MiB), VP9 (4K 12 -> 11) and H.264 (1080p 20 -> 8), each with 0 missed frames.
        var pool = tuning.DecoderPoolFromStream ?? codec is "hevc" or "h264" or "vp9";
        config.FFmpegOptions["bale_d3d11va_pool_from_stream"] = pool ? "1" : "0";
        // Wrapper bale.82: logs "Bale d3d12va probe" per hardware video stream (D3D12 video decode support); decodes as before.
        if (tuning.D3d12Probe) config.FFmpegOptions["bale_d3d12va_probe"] = "1";
        // Wrapper bale.126: caller stacks of the source's first N Starts and of stream switches (debug).
        if (tuning.StartStack is { } stack) config.FFmpegOptions["bale_debug_start_stack"] = stack.ToString(CultureInfo.InvariantCulture);
        // Wrapper bale.125: shadow comparison of bale_gpu's video codec parameters against FFmpeg's (logs only).
        if (tuning.CodecPar) config.FFmpegOptions["bale_codecpar"] = "1";
        // Wrapper bale.128: shadow comparison of bale_gpu's Rust demuxer against FFmpeg's (logs only).
        // Wrapper bale.135: Matroska played from bale_gpu's Rust demuxer instead of libavformat (which takes over at open
        // when it can't). The default in debug builds (owner, 2026-12-10); release builds leave the key unset.
        if (!tuning.DemuxOff && !tuning.DemuxShadow)
        {
            config.FFmpegOptions["bale_demux"] = "2";
            config.FFmpegOptions["bale_demux_formats"] = "1";
        }
        if (tuning.DemuxShadow)
        {
            config.FFmpegOptions["bale_demux"] = "1";
            // Wrapper bale.129: formats mask 9 = Matroska + MPEG-TS (the wrapper's default 1 is Matroska only).
            config.FFmpegOptions["bale_demux_formats"] = "9";
            // Wrapper bale.130: packet shadow, FFmpeg's first 2000 packets after open compared (seek window: wrapper default 200).
            if (tuning.DemuxPackets) config.FFmpegOptions["bale_demux_packets"] = "2000";
        }
        if (softwareVideo)
        {
            ApplyDecodeTuning(config, new(tuning.DecodeAheadFrames, tuning.Dav1dMaxFrameDelay));
            if (tuning.DecodeThreadPriority is { } priority) config.FFmpegOptions["bale_decode_thread_priority"] = priority.ToString(CultureInfo.InvariantCulture);
            // FFmpeg's software decoder threads (frame + slice for H.264/HEVC/VP9, dav1d's pool for AV1); unset keeps the
            // wrapper's logical CPU count. A/B for the 4-core console (docs/software-decode.md).
            if (tuning.DecoderThreads is { } threads) config.Video.MaxDecoderThreads = (uint)threads;
            // Patch 0009: dav1d/gpu modes; off retains the independent export-only override.
            if (codec == "av1" && DebugFfmpegPlaytest.GrainOption(tuning.FilmGrain) is { } grain)
                config.FFmpegOptions[grain.Key] = grain.Value;
        }
        else if (config.Video.VideoDecoderMode == VideoDecoderMode.ForceSystemDecoder)
        {
            if (tuning.DecoderUseMaxResolution is { } maxres) config.FFmpegOptions["bale_decoder_use_max_resolution"] = maxres.ToString(CultureInfo.InvariantCulture);
            if (tuning.DecoderMaxDpbCount is { } dpb) config.FFmpegOptions["bale_decoder_max_dpb_count"] = dpb.ToString(CultureInfo.InvariantCulture);
        }
    }

    internal static void ValidateVideoDecoders(FFmpegMediaSource source, PlaybackRouteDecision route, DebugFfmpegInputTuning tuning,
        bool rav1g = false)
    {
        if (rav1g || tuning.Decoder is null || tuning.RequiresToneMapGuard(route) || route.DolbyVision7BaseLayer)
        {
            ValidateVideoDecoders(source, route, rav1g);
            return;
        }
        // Automatic's engine is provisional here (upstream VideoDecoderMode IDL). Permit D3D11
        // and its software fallback only for this captured debug request; stats refresh after start.
        var streams = source.VideoStreams;
        if ((route.VideoCodec is not null && streams.Count == 0) || streams.Any(video => tuning.Decoder switch
        {
            DebugFfmpegDecoder.Auto => video.DecoderEngine is not (DecoderEngine.FFmpegD3D11HardwareDecoder or DecoderEngine.FFmpegSoftwareDecoder),
            DebugFfmpegDecoder.System => video.DecoderEngine != DecoderEngine.SystemDecoder,
            DebugFfmpegDecoder.Software => video.DecoderEngine != DecoderEngine.FFmpegSoftwareDecoder,
            _ => true,
        }))
            throw new InvalidDataException("The video decoder violates the debug decoder override.");
    }
#endif

    /// <param name="rav1g">The mount took the rav1g route: its one AV1 stream on rav1g or the fork's dav1d fallback.</param>
    internal static void ValidateVideoDecoders(FFmpegMediaSource source, PlaybackRouteDecision route, bool rav1g = false)
    {
        if (rav1g)
        {
            // rav1g's provider reports the D3D11 engine (the wrapper's engine enum is frozen); its open-time fallback is
            // dav1d's software engine. Either is this route's one AV1 stream; anything else fails the open as before.
            var av1 = source.VideoStreams;
            if (av1.Count == 0 || av1.Any(video => SoftwareDecodePolicy.NormalizeCodec(video.CodecName) != "av1"
                    || video.DecoderEngine is not (DecoderEngine.FFmpegD3D11HardwareDecoder or DecoderEngine.FFmpegSoftwareDecoder)))
                throw new InvalidDataException("The rav1g route requires its AV1 stream on rav1g or dav1d.");
            return;
        }
        if (route.DolbyVision7BaseLayer)
        {
            var index = DolbyVision7Policy.BaseLayerTrackIndex(source.VideoStreams.Select(video => video.StreamIndex).ToArray(),
                source.VideoStreams.Count);
            var video = source.VideoStreams[index];
            // Fail before creating the item if FFmpeg preferred a separate EL or lost the BL.
            // Only this base stream is ever enabled; unused EL decoders may be unsupported.
            var engine = route.SoftwareVideo ? DecoderEngine.FFmpegSoftwareDecoder : DecoderEngine.FFmpegD3D11HardwareDecoder;
            if (SoftwareDecodePolicy.NormalizeCodec(video.CodecName) != "hevc"
                || video.DecoderEngine != engine
                || source.CurrentVideoStream?.StreamIndex != video.StreamIndex)
                throw new InvalidDataException("DV7 requires its HDR10 base layer through the selected decoder.");
            return;
        }
        // ForceSystemDecoder falls back to FFmpeg for codecs with no compressed provider in 2.1.0.
        // Check every stream before mounting/reading frames, including unexpected extra video tracks.
        // A software route with no video stream also fails, so the open failure replans to a transcode.
        if (route.ConsoleStage)
        {
            // The stage reads d3d11va frames, or on a software route (phase B, wrapper bale.80+) FFmpeg's software frames.
            var engine = route.SoftwareVideo ? DecoderEngine.FFmpegSoftwareDecoder : DecoderEngine.FFmpegD3D11HardwareDecoder;
            if (source.VideoStreams.Count == 0 || source.VideoStreams.Any(video => video.DecoderEngine != engine))
                throw new InvalidDataException(route.SoftwareVideo ? "The software stage requires FFmpeg software decoding."
                    : "The console stage requires d3d11va decoding.");
            return;
        }
        var streams = source.VideoStreams.Select(video => ((string?)video.CodecName,
            video.DecoderEngine == DecoderEngine.FFmpegSoftwareDecoder, video.DecoderEngine == DecoderEngine.SystemDecoder)).ToArray();
        if (!SoftwareDecodePolicy.VideoDecodersAllowed(route.SoftwareVideo, streams, route.VideoCodec))
            throw new InvalidDataException("The video decoder violates the local fallback policy.");
    }

    /// <param name="rav1g">The mount took the rav1g route: its provider reports the D3D11 engine (the wrapper's engine enum is
    /// frozen), so that engine is rav1g there; the open-time dav1d fallback reports FFmpeg software.</param>
    internal static string DecoderName(DecoderEngine engine, bool rav1g = false) => engine switch
    {
        DecoderEngine.SystemDecoder => "System Decoder",
        DecoderEngine.FFmpegSoftwareDecoder => "FFmpeg software",
        DecoderEngine.FFmpegD3D11HardwareDecoder => rav1g ? "rav1g" : "FFmpeg D3D11",
        _ => "unknown",
    };

    /// <summary>
    /// The wrapper reports every audio stream it decodes as FFmpeg software, also TrueHD and FLAC that bale_gpu's own
    /// decoders (bale_truehd, key bale_truehd_decoder; bale_flac, key bale_flac_decoder; bale_opus, key
    /// bale_opus_decoder; bale_vorbis, key bale_vorbis_decoder; bale_alac, key bale_alac_decoder; bale_mpa, key bale_mp2_decoder; bale_pcm, key bale_pcm_decoder) decode; name those after the
    /// decoder that runs.
    /// </summary>
    internal static string AudioDecoderName(DecoderEngine engine, string? codecName, bool trueHdDecoder, bool flacDecoder = false, bool opusDecoder = false, bool vorbisDecoder = false, bool alacDecoder = false, bool mp2Decoder = false, bool pcmDecoder = false) =>
        engine != DecoderEngine.FFmpegSoftwareDecoder ? DecoderName(engine)
        : trueHdDecoder && codecName?.Contains("truehd", StringComparison.OrdinalIgnoreCase) == true ? "MLP (Rust)"
        : flacDecoder && codecName?.Contains("flac", StringComparison.OrdinalIgnoreCase) == true ? "FLAC (Rust)"
        : opusDecoder && codecName?.Contains("opus", StringComparison.OrdinalIgnoreCase) == true ? "Opus (Rust)"
        : vorbisDecoder && codecName?.Contains("vorbis", StringComparison.OrdinalIgnoreCase) == true ? "Vorbis (Rust)"
        : alacDecoder && codecName?.Contains("alac", StringComparison.OrdinalIgnoreCase) == true ? "ALAC (Rust)"
        : mp2Decoder && codecName is not null && (codecName.Contains("mp2", StringComparison.OrdinalIgnoreCase) || codecName.Contains("mp1", StringComparison.OrdinalIgnoreCase)) ? "MPEG audio (Rust)"
        : pcmDecoder && codecName?.StartsWith("pcm_", StringComparison.OrdinalIgnoreCase) == true ? "PCM (Rust)"
        : DecoderName(engine);
}
