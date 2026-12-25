#if DEBUG_SERVER
using System.Globalization;
using Bale.Core.Playback;

namespace Bale.Xbox.Services;

internal enum DebugFfmpegDecoder { Auto, System, Software }

/// <summary>Where a direct play opens (wrapper bale.146), against the release rule: a resume in its window, any other start exactly.</summary>
internal enum DebugOpenAt
{
    /// <summary>In a resume's window, whatever the start.</summary>
    Window,
    Exact,
    /// <summary>Like the release, but only once the engine seeks to the start: the source first opens at 0.</summary>
    Seek,
    /// <summary>At 0, and the engine seeks exactly, as before bale.146.</summary>
    Off,
}

/// <summary>Memory-only overrides of release settings, captured per attempt and never applied to probes or native/HLS routes.</summary>
internal sealed record DebugFfmpegInputTuning(bool? ReadAhead = null, int? ReadSize = null, int? Prefetch = null, int? BufferMs = null,
    int? DecodeAheadFrames = null, int? Dav1dMaxFrameDelay = null, int? DecodeThreadPriority = null,
    int? DecoderUseMaxResolution = null, int? DecoderMaxDpbCount = null, DebugFilmGrain? FilmGrain = null, bool? HdrSupport = null,
    DebugFfmpegDecoder? Decoder = null, DebugToneMap? ToneMap = null, bool? ColorInfo = null, bool? FastSeek = null,
    bool? DecoderPoolFromStream = null, int? SdrWhiteNits = null, int? DecoderThreads = null, bool SoftwareFallback = false,
    bool D3d12Probe = false, bool AudioSwitchInPlaceOff = false, int? DolbyUniformType = null, bool PcmUniformTypeOff = false,
    bool TrueHdDecoderOff = false, bool FlacDecoderOff = false, bool SwrConverter = false, bool OpusDecoder = false, bool VorbisDecoder = false, bool DvdSubDecoder = false, bool DvbSubDecoder = false,
    bool AlacDecoder = false, bool Mp2Decoder = false, bool PcmDecoder = false, int? StartStack = null, bool CodecPar = false, DolbyDecoderRoute? DolbyRoute = null, bool? DolbyLevelMatch = null, bool DolbyReopenOff = false, bool DemuxShadow = false, bool DemuxPackets = false, bool DemuxPlay = false, bool DemuxOff = false, DebugOpenAt? OpenAt = null)
{
    internal const int MinimumReadSize = 16 * 1024;
    internal const int MaximumReadSize = 1024 * 1024;
    // The fork's bale_tonemap_white_nits range (wrapper bale.77, the same as SdrBrightness's): it rejects more than 400
    // and treats 1-79 as 80, so the override starts at 80.
    internal const int MinimumSdrWhiteNits = 80;
    internal const int MaximumSdrWhiteNits = 400;
    // Decoded 1080p P010 frames are ~6 MB each: 5 s at 24 fps is ~750 MB, the most worth trying on Xbox.
    internal const int MaximumBufferMs = 5000;
    // FFmpeg software decoder threads (MaxDecoderThreads), as the playtest-ffmpeg probe's threads=: 0 is the wrapper's
    // default, the logical CPU count (8 on the console: 4 cores with SMT; throughput stops growing beyond 4 threads).
    internal const int MaximumDecoderThreads = 16;
    // Keep the extra native packet queue below its 100 MB / 60 s defaults on Xbox.
    internal const long ReadAheadCapBytes = 64L * 1024 * 1024;
    internal static readonly TimeSpan ReadAheadCapDuration = TimeSpan.FromSeconds(30);
    internal const string Usage = "expected [decoder=auto|system|software|default] (debug-only FFmpeg route; auto=FFmpeg D3D11 or software fallback; default=production decoder; software also takes H.264/HEVC/VP9 past the hardware decoder) [switchinplace=on|off|default] (wrapper 2.1.0-bale.100: release sets bale_audio_switch_in_place=1 on direct plays of the original and a mid-play audio pick of the same format feeds the playing stream without a Media Foundation switch; off leaves the key unset and skips the feed; on=default=release) [dvdsub=on|off|default] (wrapper 2.1.0-bale.118: bale_sub_dvd_decoder=1, DVD subtitles decoded by bale_gpu instead of FFmpeg; off=default=release, key unset) [startstack=0..64|default] (wrapper 2.1.0-bale.126: bale_debug_start_stack=N, logs the caller stack of the first N source Starts and every stream switch; 0=default=unset) [demux=play|shadow|packets|off|default] (play: wrapper 2.1.0-bale.135 bale_demux=2, Matroska played from the Rust demuxer, libavformat on fallback; packets: wrapper 2.1.0-bale.130 packet shadow, bale_demux_packets=2000 after open and 200 after each seek; shadow: wrapper 2.1.0-bale.128: bale_demux=1, bale.129+ with bale_demux_formats=9 (Matroska + MPEG-TS), Rust demuxer shadow comparison with FFmpeg at open, logs only; default=play in debug builds; off=release, key unset) [dolbysys=on|off|auto|default] (on=Windows, off=FFmpeg, auto=Windows only for Atmos files, default=release endpoint policy) [dolbylevel=off|on|default] (off leaves bale_dolby_level_match unset; on sets it; default sets it for off/auto Dolby routes) [dolbyreopen=on|off|default] (release reopens the plan at the position on an unfed audio pick into AC-3/E-AC-3 on the system Dolby decoder instead of the Media Foundation switch; off skips the reopen, so the MF switch runs; on=default=release) [codecpar=on|off|default] (wrapper 2.1.0-bale.125: bale_codecpar=1, compares bale_gpu video codec parameters with FFmpeg at open, logs mismatches; off=default=release, key unset) [dvbsub=on|off|default] (wrapper 2.1.0-bale.124: bale_sub_dvb_decoder=1, DVB subtitles decoded by bale_gpu instead of FFmpeg (sink mode); off=default=release, key unset) [vorbis=on|off|default] (wrapper 2.1.0-bale.113: bale_vorbis_decoder=1, Vorbis decoded by bale_gpu instead of FFmpeg; off=default=release, key unset) [alac=on|off|default] (wrapper 2.1.0-bale.117: bale_alac_decoder=1, ALAC decoded by bale_gpu instead of FFmpeg; off=default=release, key unset) [mp2=on|off|default] (wrapper 2.1.0-bale.121: bale_mp2_decoder=1, MPEG audio Layer I/II decoded by bale_gpu instead of FFmpeg; off=default=release, key unset) [pcm=on|off|default] (wrapper 2.1.0-bale.122: bale_pcm_decoder=1, PCM, Blu-ray and DVD LPCM decoded by bale_gpu instead of FFmpeg; off=default=release, key unset) [opus=on|off|default] (wrapper 2.1.0-bale.112: bale_opus_decoder=1, Opus decoded by bale_gpu instead of FFmpeg; off=default=release, key unset) [swr=on|off|default] (wrapper 2.1.0-bale.111: bale_swr=1, decoded audio converted by bale_gpu instead of swresample; off=default=release, key unset) [flac=on|off|default] (wrapper 2.1.0-bale.110: release sets bale_flac_decoder=1, FLAC decoded by bale_gpu instead of FFmpeg; off leaves it unset (FFmpeg's decoder); on=default=release) [truehd=on|off|default] (wrapper 2.1.0-bale.108: release sets bale_truehd_decoder=1, Dolby TrueHD decoded by bale_gpu instead of FFmpeg; off leaves it unset (FFmpeg's decoder); on=default=release) [pcmtype=on|off|default] (wrapper 2.1.0-bale.104: release sets bale_pcm_uniform_type=1 on direct plays of the original; decoded audio output as float 48 kHz 7.1, so decoded audio picks feed without a Media Foundation switch; off leaves it unset; on=default=release) [dolbytype=1|2|3|off|default] (wrapper 2.1.0-bale.103: bale_dolby_uniform_type on direct plays of the original; 1 = AC-3 declared as E-AC-3, 2 = also at the largest Dolby channel count, so Dolby audio picks feed without a Media Foundation switch; release = 2; off leaves it unset; default=release) [d3d12probe=on|off|default] (wrapper 2.1.0-bale.82+, own 11_0 device since bale.83: log per hardware video stream whether D3D12 video decode supports it; decoding unchanged; off=default) [swfallback=on|off|default] (H.264/HEVC/VP9 the console's decoder can't take (size, H.264 High 10/4:2:2/4:4:4, HEVC RExt/12-bit, VP9 profile 1/3) decode in FFmpeg software even past the release bounds (the claimed envelopes; 4:2:2/4:4:4 up to 30 fps), which release refuses, through the route's console stage; off=default) [threads=0..16|default] (software video: FFmpeg decoder threads; 0=default=logical CPU count) [tonemap=off|bt2390|hable|default] (requires decoder=auto in the same tuning and wrapper 2.1.0-bale.25+) [colorinfo=on|off|default] (compressed system-video colour/HDR metadata; wrapper 2.1.0-bale.26+) [readahead=on|off|default] [readsize=16384..1048576|default] [prefetch=2..16|default] (Bale's older film reader, that many MiB ahead; default=the engine's reader) [buffer=0..5000|default] (MediaStreamSource.BufferTime ms) [ahead=0..64|default] [delay=0..64|default] [prio=0..2|default] (0=off, 1=above normal, 2=highest) [maxres=0|1|default] [dpb=0..16|default] (system video only; 0=unset) [hdr=on|off|default] (default=Automatic) [fastseek=on|off|default] (wrapper General.FastSeek; default=on, off=upstream backward seek) [openat=window|exact|seek|off|default] (wrapper 2.1.0-bale.146, where a direct play opens: window=a keyframe 5 s before to 3 s after its start, exact=the start itself, seek=the release's place but only at the engine's start seek, off=at 0 and an exact engine seek; default=release: window for a resume, exact otherwise) [pool=stream|ffmpeg|default] (d3d11va pool sized from the stream: HEVC 2.1.0-bale.68+, H.264/VP9 bale.69+; debug default on for HEVC only; ffmpeg = FFmpeg's pool) [white=80..400|default] (SDR white in nits for the console tone map and rav1g's display pass, wrapper 2.1.0-bale.77+; wins over the device's SDR Brightness; default = that setting) [grain=dav1d|d3d11|off|on|default] (software video only; default=GPU (d3d11), on/dav1d=dav1d, off=export-only; wrapper 2.1.0-bale.10+); software AV1 uses D3D11 CPU output; omitted keys keep their overrides; default restores the release setting (buffer=1000 for software video; software video: ahead=16, buffer=1000 ms, delay unset; above 1080p ahead=8, buffer=500 ms, delay=6; prio and threads unset; system video: maxres/dpb unset)";
    private static readonly object Gate = new();
    private static DebugFfmpegInputTuning _current = new();

    internal static DebugFfmpegInputTuning Current => Volatile.Read(ref _current);

    internal string DecoderOverride => Decoder switch
    {
        DebugFfmpegDecoder.Auto => "auto",
        DebugFfmpegDecoder.System => "system",
        DebugFfmpegDecoder.Software => "software",
        _ => "default",
    };

    // Explicit unsafe comparison modes must not promise local mapping to the server.
    internal DeviceCapabilities ToneMapCapabilities(DeviceCapabilities device) => device with
    {
        OriginalDynamicRangeMappingSupported = device.OriginalDynamicRangeMappingSupported
            && Decoder is not (DebugFfmpegDecoder.System or DebugFfmpegDecoder.Software) && ToneMap != DebugToneMap.Off,
        OriginalDolbyVision7BaseLayerSupported = device.OriginalDolbyVision7BaseLayerSupported
            && Decoder is not (DebugFfmpegDecoder.System or DebugFfmpegDecoder.Software) && HdrSupport != false
            && ToneMap is not (DebugToneMap.Bt2390 or DebugToneMap.Hable),
    };

    // Both stage routes (HDR tone map, SDR downscale) must deliver the fork's marked output.
    internal bool RequiresToneMapGuard(PlaybackRouteDecision route) => route.ConsoleStage
        && ToneMap != DebugToneMap.Off && Decoder is not (DebugFfmpegDecoder.System or DebugFfmpegDecoder.Software);

    internal string ToneMapOverride => DebugFfmpegToneMap.Name(ToneMap);

    internal string ColorInfoOverride => DebugFfmpegColorInfo.Name(ColorInfo);

    // Auto can fall back after starting; it must retain upstream defaults rather than pre-enable
    // AV1's software output, decode-ahead or delivery observer on a potential D3D11 provider.
    internal bool SoftwareVideo(bool productionSoftwareVideo) => Decoder switch
    {
        DebugFfmpegDecoder.Software => true,
        null => productionSoftwareVideo,
        _ => false,
    };

    /// <summary>
    /// The debug software fallback past the release bounds (docs/software-decode.md): the route sends H.264/HEVC/VP9 the
    /// console's hardware decoder can't take (size, depth, 4:2:2/4:4:4, H.264 High 10, HEVC RExt/12-bit, VP9 profile 1/3) to
    /// FFmpeg software, and release builds decode only what the route's bounded fallback admits
    /// (<see cref="PlaybackRouteDecision.SoftwareFallback"/>: the claimed envelopes, 4:2:2/4:4:4 up to 30 fps). swfallback=on
    /// decodes any such route, for measurements (4K60, 4:2:2 at 60 fps), through the route's console stage (tone map,
    /// downscale; phase B, wrapper bale.80+); decoder=software, which forces FFmpeg software anyway, takes it too but drops
    /// the stage.
    /// </summary>
    internal bool SoftwareFallbackAdmits(PlaybackRouteDecision route) =>
        (SoftwareFallback || Decoder == DebugFfmpegDecoder.Software)
        && route is { UseFfmpeg: true, SoftwareVideo: true, VideoCodec: { } codec }
        && SoftwareDecodePolicy.SoftwareFallbackVideoCodecs.Contains(codec);

    internal string Description => $"readahead={(ReadAhead is { } enabled ? enabled ? "on" : "off" : "default")} "
        + $"readsize={ReadSize?.ToString(CultureInfo.InvariantCulture) ?? "default"} "
        + $"prefetch={Prefetch?.ToString(CultureInfo.InvariantCulture) ?? "default"}"
        + (BufferMs is { } buffer ? $" buffer={buffer.ToString(CultureInfo.InvariantCulture)}" : "")
        + (DecodeAheadFrames is { } ahead ? $" ahead={ahead.ToString(CultureInfo.InvariantCulture)}" : "")
        + (Dav1dMaxFrameDelay is { } delay ? $" delay={delay.ToString(CultureInfo.InvariantCulture)}" : "")
        + (DecodeThreadPriority is { } priority ? $" prio={priority.ToString(CultureInfo.InvariantCulture)}" : "")
        + (DecoderUseMaxResolution is { } maxres ? $" maxres={maxres.ToString(CultureInfo.InvariantCulture)}" : "")
        + (DecoderMaxDpbCount is { } dpb ? $" dpb={dpb.ToString(CultureInfo.InvariantCulture)}" : "")
        + (HdrSupport is { } hdr ? $" hdr={(hdr ? "on" : "off")}" : "")
        + (FilmGrain is { } grain ? " grain=" + DebugFfmpegPlaytest.GrainName(grain) : "")
        + (Decoder is not null ? $" decoder={DecoderOverride}" : "")
        + (ToneMap is not null ? $" tonemap={ToneMapOverride}" : "")
        + (ColorInfo is not null ? $" colorinfo={ColorInfoOverride}" : "")
        + (FastSeek is { } fast ? $" fastseek={(fast ? "on" : "off")}" : "")
        + (OpenAt is { } open ? $" openat={open.ToString().ToLowerInvariant()}" : "")
        + (DecoderPoolFromStream is { } pool ? $" pool={(pool ? "stream" : "ffmpeg")}" : "")
        + (SdrWhiteNits is { } white ? $" white={white.ToString(CultureInfo.InvariantCulture)}" : "")
        + (DecoderThreads is { } threads ? $" threads={threads.ToString(CultureInfo.InvariantCulture)}" : "")
        + (SoftwareFallback ? " swfallback=on" : "")
        + (D3d12Probe ? " d3d12probe=on" : "")
        + (AudioSwitchInPlaceOff ? " switchinplace=off" : "")
        + (DolbyUniformType is { } dolby ? $" dolbytype={(dolby > 0 ? dolby.ToString(CultureInfo.InvariantCulture) : "off")}" : "")
        + (PcmUniformTypeOff ? " pcmtype=off" : "")
        + (TrueHdDecoderOff ? " truehd=off" : "")
        + (FlacDecoderOff ? " flac=off" : "")
        + (SwrConverter ? " swr=on" : "")
        + (OpusDecoder ? " opus=on" : "")
        + (VorbisDecoder ? " vorbis=on" : "")
        + (DvdSubDecoder ? " dvdsub=on" : "")
        + (DvbSubDecoder ? " dvbsub=on" : "")
        + (StartStack is { } stack ? $" startstack={stack.ToString(CultureInfo.InvariantCulture)}" : "")
        + (CodecPar ? " codecpar=on" : "")
        + (DolbyRoute switch
        {
            DolbyDecoderRoute.System => " dolbysys=on",
            DolbyDecoderRoute.FFmpeg => " dolbysys=off",
            DolbyDecoderRoute.SystemForAtmos => " dolbysys=auto",
            _ => "",
        })
        + (DolbyLevelMatch is { } levelMatch ? $" dolbylevel={(levelMatch ? "on" : "off")}" : "")
        + (DemuxPlay ? " demux=play" : DemuxOff ? " demux=off" : DemuxPackets ? " demux=packets" : DemuxShadow ? " demux=shadow" : "")
        + (DolbyReopenOff ? " dolbyreopen=off" : "")
        + (AlacDecoder ? " alac=on" : "")
        + (Mp2Decoder ? " mp2=on" : "")
        + (PcmDecoder ? " pcm=on" : "");

    internal static bool TrySet(IReadOnlyDictionary<string, string> options, out DebugFfmpegInputTuning tuning)
        => TrySet(options, out tuning, out _);

    internal static bool TrySet(IReadOnlyDictionary<string, string> options, out DebugFfmpegInputTuning tuning, out string? error)
    {
        lock (Gate)
        {
            tuning = _current;
            if (!TryUpdate(tuning, options, FfmpegWrapperVersion.Value, out var next, out error)) return false;
            Volatile.Write(ref _current, next);
            tuning = next;
            return true;
        }
    }

    // Pure update validation also exercises future supported wrapper versions in Linux tests.
    internal static bool TryUpdate(DebugFfmpegInputTuning current, IReadOnlyDictionary<string, string> options,
        string wrapperVersion, out DebugFfmpegInputTuning next, out string? error)
    {
        var valid = ParseUpdate(current, options, out next);
        error = valid ? DebugFfmpegToneMap.ValidationError(next, wrapperVersion)
            ?? DebugFfmpegColorInfo.ValidationError(next, wrapperVersion) : Usage;
        if (!valid || error is not null) { next = current; return false; }
        return true;
    }

    private static bool ParseUpdate(DebugFfmpegInputTuning current, IReadOnlyDictionary<string, string> options,
        out DebugFfmpegInputTuning next)
    {
        next = current;
        foreach (var (key, value) in options)
        {
            switch (key)
            {
                case "colorinfo":
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { ColorInfo = value == "default" ? null : value == "on" };
                    break;
                case "tonemap":
                    if (value is not ("off" or "bt2390" or "hable" or "default")) return false;
                    next = next with { ToneMap = value switch
                    {
                        "off" => DebugToneMap.Off,
                        "bt2390" => DebugToneMap.Bt2390,
                        "hable" => DebugToneMap.Hable,
                        _ => null,
                    } };
                    break;
                case "decoder":
                    if (value is not ("auto" or "system" or "software" or "default")) return false;
                    next = next with { Decoder = value switch
                    {
                        "auto" => DebugFfmpegDecoder.Auto,
                        "system" => DebugFfmpegDecoder.System,
                        "software" => DebugFfmpegDecoder.Software,
                        _ => null,
                    } };
                    break;
                case "fastseek":
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { FastSeek = value == "default" ? null : value == "on" };
                    break;
                case "openat":
                    if (value is not ("window" or "exact" or "seek" or "off" or "default")) return false;
                    next = next with { OpenAt = value == "default" ? null : Enum.Parse<DebugOpenAt>(value, ignoreCase: true) };
                    break;
                case "pool":
                    // d3d11va pool from the stream (HEVC bale.68+, H.264/VP9 bale.69+); ffmpeg = FFmpeg's pool.
                    if (value is not ("stream" or "ffmpeg" or "default")) return false;
                    next = next with { DecoderPoolFromStream = value == "default" ? null : value == "stream" };
                    break;
                case "white":
                    // SDR white for the console tone map (wrapper bale.77); default hands it back to the device's SDR Brightness.
                    if (!TryNumber(value, MinimumSdrWhiteNits, MaximumSdrWhiteNits, out var white)) return false;
                    next = next with { SdrWhiteNits = white };
                    break;
                case "readahead":
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { ReadAhead = value == "default" ? null : value == "on" };
                    break;
                case "readsize":
                    if (!TryNumber(value, MinimumReadSize, MaximumReadSize, out var readSize)) return false;
                    next = next with { ReadSize = readSize };
                    break;
                case "prefetch":
                    if (!TryNumber(value, RustRangeStream.DefaultPrefetchBlocks, RustRangeStream.MaximumPrefetchBlocks, out var prefetch)) return false;
                    next = next with { Prefetch = prefetch };
                    break;
                case "buffer":
                    if (!TryNumber(value, 0, MaximumBufferMs, out var bufferMs)) return false;
                    next = next with { BufferMs = bufferMs };
                    break;
                case "ahead":
                    if (!TryNumber(value, 0, 64, out var ahead)) return false;
                    next = next with { DecodeAheadFrames = ahead };
                    break;
                case "delay":
                    if (!TryNumber(value, 0, 64, out var delay)) return false;
                    next = next with { Dav1dMaxFrameDelay = delay };
                    break;
                case "prio":
                    if (!TryNumber(value, 0, 2, out var priority)) return false;
                    next = next with { DecodeThreadPriority = priority };
                    break;
                case "threads":
                    if (!TryNumber(value, 0, MaximumDecoderThreads, out var threads)) return false;
                    next = next with { DecoderThreads = threads };
                    break;
                case "d3d12probe":
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { D3d12Probe = value == "on" };
                    break;
                case "switchinplace":
                    // Release sets bale_audio_switch_in_place=1 on direct plays of the original; off leaves it unset and skips
                    // the feed switch (A/B against the plain Media Foundation switch); on and default are the release behaviour.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { AudioSwitchInPlaceOff = value == "off" };
                    break;
                case "dvdsub":
                    // Wrapper bale.118's bale_sub_dvd_decoder=1: DVD subtitles (SPU/VobSub) decoded by bale_gpu's own
                    // decoder (bale_sub_dvd ABI 1) instead of FFmpeg's. Release leaves it unset.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { DvdSubDecoder = value == "on" };
                    break;
                case "startstack":
                    // Wrapper bale.126's bale_debug_start_stack=N: logs the caller stack of the source's first N Start events
                    // and of every stream switch (module+offset). 0/default leaves it unset.
                    if (!TryNumber(value, 0, 64, out var stack)) return false;
                    next = next with { StartStack = stack is 0 ? null : stack };
                    break;
                case "demux":
                    // Wrapper bale.128's bale_demux=1: shadow mode, opens bale_gpu's Rust demuxer on a second view of the stream
                    // after FFmpeg's probe, compares format and tracks and logs mismatches ("Bale demux:"); playback unchanged.
                    // packets (wrapper bale.130): also the packet shadow, bale_demux_packets=2000 after open and the
                    // wrapper's default 200 after each seek.
                    // play (wrapper bale.135): bale_demux=2, the file is opened, read and seeked by bale_gpu's demuxer.
                    // The default in debug builds is play (owner, 2026-12-10); off = libavformat.
                    if (value is not ("play" or "shadow" or "packets" or "off" or "default")) return false;
                    next = next with { DemuxShadow = value is "shadow" or "packets", DemuxPackets = value == "packets", DemuxPlay = value == "play", DemuxOff = value == "off" };
                    break;
                case "dolbysys":
                    if (value is not ("on" or "off" or "auto" or "default")) return false;
                    next = next with
                    {
                        DolbyRoute = value switch
                        {
                            "on" => DolbyDecoderRoute.System,
                            "off" => DolbyDecoderRoute.FFmpeg,
                            "auto" => DolbyDecoderRoute.SystemForAtmos,
                            _ => null,
                        },
                    };
                    break;
                case "dolbylevel":
                    if (value is not ("off" or "on" or "default")) return false;
                    next = next with { DolbyLevelMatch = value == "default" ? null : value == "on" };
                    break;
                case "dolbyreopen":
                    // Release reopens on an unfed pick into Dolby on the system decoder (PlaybackDolbyReopen); off runs the
                    // Media Foundation switch instead (A/B); on/default = release.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { DolbyReopenOff = value == "off" };
                    break;
                case "codecpar":
                    // Wrapper bale.125's bale_codecpar=1: compares bale_gpu's video codec parameters with FFmpeg's at open and
                    // logs mismatches (shadow only, playback unchanged). Release leaves it unset.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { CodecPar = value == "on" };
                    break;
                case "dvbsub":
                    // Wrapper bale.124's bale_sub_dvb_decoder=1: DVB subtitles decoded by bale_gpu's own decoder
                    // (bale_sub_dvb ABI 1, sink mode) instead of FFmpeg's. Release leaves it unset.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { DvbSubDecoder = value == "on" };
                    break;
                case "alac":
                    // Wrapper bale.117's bale_alac_decoder=1: ALAC decoded by bale_gpu's own decoder (bale_alac ABI 1, alac)
                    // instead of FFmpeg's. Release leaves it unset.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { AlacDecoder = value == "on" };
                    break;
                case "mp2":
                    // Wrapper bale.121's bale_mp2_decoder=1: MPEG audio Layer I/II decoded by bale_gpu's own decoder
                    // (bale_mpa ABI 1, nanomp3-core) instead of FFmpeg's. Release leaves it unset.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { Mp2Decoder = value == "on" };
                    break;
                case "pcm":
                    // Wrapper bale.122's bale_pcm_decoder=1: PCM, Blu-ray LPCM and DVD LPCM decoded by bale_gpu's own decoder
                    // (bale_pcm ABI 1) instead of FFmpeg's. Release leaves it unset.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { PcmDecoder = value == "on" };
                    break;
                case "vorbis":
                    // Wrapper bale.113's bale_vorbis_decoder=1: Vorbis decoded by bale_gpu's own decoder (bale_vorbis ABI 1,
                    // lewton) instead of FFmpeg's. Release leaves it unset.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { VorbisDecoder = value == "on" };
                    break;
                case "opus":
                    // Wrapper bale.112's bale_opus_decoder=1: Opus decoded by bale_gpu's own decoder (bale_opus ABI 1,
                    // opus-pure) instead of FFmpeg's. Release leaves it unset.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { OpusDecoder = value == "on" };
                    break;
                case "swr":
                    // Wrapper bale.111's bale_swr=1: decoded audio is converted (format, channels, rate) by bale_gpu's
                    // bale_swr instead of swresample. Release leaves it unset.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { SwrConverter = value == "on" };
                    break;
                case "flac":
                    // Release sets wrapper bale.110's bale_flac_decoder=1 (FLAC decoded by bale_gpu's bale_flac, claxon,
                    // instead of FFmpeg's); off leaves it unset for an A/B against FFmpeg; on and default are the release behaviour.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { FlacDecoderOff = value == "off" };
                    break;
                case "truehd":
                    // Release sets wrapper bale.108's bale_truehd_decoder=1 (TrueHD decoded by bale_gpu's bale_truehd instead of
                    // FFmpeg's); off leaves it unset for an A/B against FFmpeg's decoder; on and default are the release behaviour.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { TrueHdDecoderOff = value == "off" };
                    break;
                case "pcmtype":
                    // Wrapper bale.104's bale_pcm_uniform_type=1 on direct plays of the original: decoded audio (DTS, TrueHD,
                    // FLAC, PCM) is always float 48 kHz 7.1, so decoded picks stay feed switches. Release sets it with the feed;
                    // off leaves it unset; on and default are the release behaviour.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { PcmUniformTypeOff = value == "off" };
                    break;
                case "dolbytype":
                    // Wrapper bale.103's bale_dolby_uniform_type on direct plays of the original: 1 declares AC-3 as E-AC-3,
                    // 2 also at the file's largest Dolby channel count, 3 as 2 but AC-3 when the file has no E-AC-3 track.
                    // Release sets 3 with the feed, so Dolby picks stay feed switches; off leaves it unset; default restores the release value.
                    if (value is not ("1" or "2" or "3" or "off" or "default")) return false;
                    next = next with { DolbyUniformType = value switch { "1" => 1, "2" => 2, "3" => 3, "off" => 0, _ => null } };
                    break;
                case "swfallback":
                    // off and default are the release behaviour: such routes are refused and the server transcodes.
                    if (value is not ("on" or "off" or "default")) return false;
                    next = next with { SoftwareFallback = value == "on" };
                    break;
                case "maxres":
                    if (!TryNumber(value, 0, 1, out var maxres)) return false;
                    next = next with { DecoderUseMaxResolution = maxres };
                    break;
                case "dpb":
                    if (!TryNumber(value, 0, 16, out var dpb)) return false;
                    next = next with { DecoderMaxDpbCount = dpb };
                    break;
                case "grain":
                    if (!DebugFfmpegPlaytest.TryParseGrain(value, out var grain, out _)) return false;
                    next = next with { FilmGrain = grain };
                    break;
                case "hdr":
                    if (!DebugFfmpegPlaytest.TryParseHdr(value, out var hdr, out _)) return false;
                    next = next with { HdrSupport = hdr };
                    break;
                default:
                    return false;
            }
        }
        return true;
    }

    internal static string ReadAheadText(bool enabled, long bytes, TimeSpan duration) => string.Create(CultureInfo.InvariantCulture,
        $"{(enabled ? "on" : "off")} · {bytes / (1024.0 * 1024):0.#} MiB / {duration.TotalSeconds:0.#} s");

    internal static string StreamReadsText(uint readSize, int? prefetch) => string.Create(CultureInfo.InvariantCulture,
        $"{readSize} B · {(prefetch is { } blocks ? $"older reader, prefetch={blocks}" : "engine")}");

    private static bool TryNumber(string value, int minimum, int maximum, out int? number)
    {
        number = null;
        if (value == "default") return true;
        if (!int.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out var parsed) || parsed < minimum || parsed > maximum)
            return false;
        number = parsed;
        return true;
    }
}
#endif
