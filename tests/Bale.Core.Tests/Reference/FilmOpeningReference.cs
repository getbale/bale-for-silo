using System.Globalization;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using FFmpegInteropX;

namespace Bale.Core.Tests.Reference;

/// <summary>What the player opened a film with before Rust: its calls in their order, without the opening itself.</summary>
/// <param name="question">The same facts that Rust is asked with.</param>
/// <param name="tuning">The attempt's debug overrides; null is a release build.</param>
internal sealed class FilmOpeningReference(FilmOpeningQuestion question, TitleFiles files, int? catalogAudio, DebugFfmpegInputTuning? tuning)
{
    private readonly FilmAttemptFacts _attempt = question.Attempt;
    private readonly FilmConsoleFacts _console = question.Console;
    private PlaybackRouteDecision _route = null!;
    private Rav1gRouteDecision? _rav1g;
    private bool _rav1gRoute;
    private EngineOutputDecision? _engineOutput;

    internal sealed record Result(PlaybackRouteDecision Route, string RouteWords, PlaybackStartWindow Window, string? Refused = null,
        SourceResult? Source = null, uint EngineCode = 0, string[]? EngineLines = null);

    internal sealed record SourceResult(string? DecoderLine, string[] SettingsLines, string? Refused = null, MediaSourceConfig? Config = null,
        string[]? Lines = null, Rav1gRouteDecision? Av1 = null, bool Rav1g = false, bool SoftwareVideo = false, bool OpensAtStart = false,
        bool AudioSwitchInPlace = false, FilmOwnDecoders? OwnDecoders = null, int? BufferMs = null, FilmGuard? Guard = null);

    internal Result Open()
    {
        _route = Playback.PlaybackRoutePolicy.Decide(question.Plan, question.IsHls, _attempt.FfmpegEnabled, _attempt.ForceFfmpeg,
            sdrOutput: !_attempt.HasHdrOutput, files: files, hlsThroughFfmpeg: _attempt.HlsThroughFfmpeg,
            hardwareDecode: _attempt.HardwareDecode, display: question.Display,
            sdrDownscale: !_attempt.SdrDownscaleDeclined && Playback.ConsoleToneMapPolicy.SdrDownscaleWrapperSupported(_console.Wrapper)
                && ConsoleToneMapRuntime.SupportsSdrDownscale,
            softwareDecode: _attempt.SoftwareDecode,
            softwareStage: Playback.ConsoleToneMapPolicy.SoftwareStageWrapperSupported(_console.Wrapper) && ConsoleToneMapRuntime.IsAvailable,
            hardwareOnlyAbove1080p: _attempt.HardwareOnlyAbove1080p);
        var result = new Result(_route, RouteText(), Window());
        try { Validate(); }
        catch (InvalidDataException refused) { return result with { Refused = refused.Message }; }
        SourceResult? source = null;
        if (_route.UseFfmpeg)
        {
            source = Source();
            if (source.Refused is not null) return result with { Source = source };
        }
        var (code, lines) = Logged(EngineTarget);
        return result with { Source = source, EngineCode = code, EngineLines = lines };
    }

    private PlaybackStartWindow Window()
    {
        var resumes = tuning?.OpenAt switch { DebugOpenAt.Window => true, DebugOpenAt.Exact => false, _ => question.Resumes };
        return resumes ? PlaybackStartWindow.Resume(question.Place) : PlaybackStartWindow.Exact(question.Place);
    }

    private void Validate()
    {
        if (_route.ConsoleToneMap && !_route.UseFfmpeg)
            throw new InvalidDataException("An HDR original on SDR requires the FFmpeg tone-map route.");
        if (_route.DolbyVision7BaseLayer)
        {
            if (!_route.UseFfmpeg) throw new InvalidDataException("DV7 requires FFmpeg base-layer decoding.");
            Playback.DolbyVision7Policy.ValidatePlan(question.Plan);
        }
        if (question.IsHls && !_route.UseFfmpeg) throw new InvalidDataException("HLS requires the FFmpeg route.");
        if (question.IsProgressive && !_route.UseFfmpeg)
            throw new InvalidDataException("A progressive remux requires the FFmpeg route.");
    }

    private SourceResult Source()
    {
        var sdrDisplay = !_attempt.HasHdrOutput;
        var rav1g = _rav1g = Rav1gPolicy.Route(_attempt.Av1Decoder, _route, question.Plan, files, question.Display, sdrDisplay,
            _attempt.Rav1gWithdrawn, _console.Rav1gUsable);
        _rav1gRoute = rav1g.Rav1g;
        var softwareVideo = tuning?.SoftwareVideo(_route.SoftwareVideo) ?? _route.SoftwareVideo;
        _rav1gRoute &= softwareVideo;
        string? decoderLine = null;
        if (_rav1gRoute)
        {
            var output = rav1g.OutputWidth is { } width && rav1g.OutputHeight is { } height ? $"{width}x{height}" : "source";
            decoderLine = $"player: AV1 decoder rav1g buffer={rav1g.BufferMs} ms output={output} tonemap={rav1g.ToneMap}";
        }
        var result = new SourceResult(decoderLine, []) { Av1 = rav1g, Rav1g = _rav1gRoute, SoftwareVideo = softwareVideo };
        MediaSourceConfig? config = null;
        string? refused = null;
        var (_, settingsLines) = Logged(() =>
        {
            try { config = Configuration(); }
            catch (InvalidDataException ex) { refused = ex.Message; }
            return 0u;
        });
        result = result with { SettingsLines = settingsLines, Refused = refused, Config = config };
        if (config is null) return result;

        var stageOutput8Bit = false;
        var (opensAtStart, lines) = Logged(() =>
        {
            FfmpegSource.ApplyDisplaySize(config, _route, question.Display);
            _engineOutput = DecideEngineOutput(ConsoleToneMapRuntime.SupportsDitheredNv12);
            stageOutput8Bit = FfmpegSource.ApplyStageOutputDepth(config, _route, _engineOutput, _rav1gRoute && rav1g.DownscaleStage);
            if (!stageOutput8Bit && _engineOutput.StageOutputDepth == 8) _engineOutput = DecideEngineOutput(false);
            if (question.IsHls || question.IsProgressive) config.General.AutoExtendDuration = false;
            config.FFmpegOptions["bale_fast_seek_without_session"] = "1";
            var opens = ApplyStart(config);
            if (Playback.PlaybackOriginalAudioSelection.OpenOrdinal(question.Plan.Delivery, question.Plan.SelectedTracks?.Audio?.Index, catalogAudio)
                is { } audioOrdinal)
            {
                config.FFmpegOptions[Playback.PlaybackOriginalAudioSelection.OpenOrdinalKey] = audioOrdinal.ToString(CultureInfo.InvariantCulture);
                Log.Info($"player: open with audio ordinal={audioOrdinal} (catalog ordinal; the wrapper logs its stream)");
            }
            result = ChooseAudioDecoders(config, result);
            return opens;
        });
        return result with
        {
            OpensAtStart = opensAtStart, Lines = lines,
            BufferMs = SoftwareDecodeTuning.BufferTimeMs(softwareVideo, tuning?.BufferMs ?? (_rav1gRoute ? rav1g.BufferMs : null),
                _route.VideoWidth, _route.VideoHeight),
            Guard = Guard(rav1g, sdrDisplay, stageOutput8Bit),
        };
    }

    /// <summary>The release build's: an untouched debug build's without what only that one sets.</summary>
    private MediaSourceConfig Configuration()
    {
        var dolbyRoute = PlaybackDolbyRoute.Choose(_console.DolbyOutput);
        var debug = tuning ?? new DebugFfmpegInputTuning(DemuxOff: true);
        var config = FfmpegSource.Configuration(_route, debug, _rav1g, _attempt.SdrWhiteNits, debug.DolbyRoute ?? dolbyRoute);
        if (tuning is null && !(!_route.SoftwareVideo && _route.VideoCodec is "hevc" or "h264" or "vp9"))
            config.FFmpegOptions.Remove("bale_d3d11va_pool_from_stream");
        if (tuning is null)
        {
            config.FFmpegOptions.Remove("bale_rav1g_display_fixed_peak");
            config.FFmpegOptions.Remove("bale_rav1g_display_bilinear_chroma");
        }
        return config;
    }

    private bool ApplyStart(MediaSourceConfig config)
    {
        if (question.IsHls || question.IsProgressive || question.Place <= 0 || question.Paused) return false;
        FfmpegSource.ApplyStart(config, Window());
        return FfmpegSource.ApplyOpenAt(config, tuning?.OpenAt);
    }

    private SourceResult ChooseAudioDecoders(MediaSourceConfig config, SourceResult result)
    {
        var debug = tuning ?? new DebugFfmpegInputTuning();
        var inPlace = question.Plan.Delivery == "original_http";
        var dolbyUniformType = FfmpegAudioSwitch.ReleaseDolbyUniformType;
        if (inPlace && debug.AudioSwitchInPlaceOff)
        {
            inPlace = false;
            Log.Info("player: ffmpeg-tune switchinplace=off leaves bale_audio_switch_in_place unset (no feed switch)");
        }
        if (debug.DolbyUniformType is { } dolbyOverride)
        {
            dolbyUniformType = dolbyOverride;
            Log.Info($"player: ffmpeg-tune dolbytype={(dolbyOverride > 0 ? dolbyOverride.ToString(CultureInfo.InvariantCulture) : "off")}");
        }
        if (debug.PcmUniformTypeOff) Log.Info("player: ffmpeg-tune pcmtype=off leaves bale_pcm_uniform_type unset");
        if (debug.OpusDecoder) Log.Info("player: ffmpeg-tune opus=on sets bale_opus_decoder=1");
        if (debug.VorbisDecoder) Log.Info("player: ffmpeg-tune vorbis=on sets bale_vorbis_decoder=1");
        if (debug.DvdSubDecoder) Log.Info("player: ffmpeg-tune dvdsub=on sets bale_sub_dvd_decoder=1");
        if (debug.DvbSubDecoder) Log.Info("player: ffmpeg-tune dvbsub=on sets bale_sub_dvb_decoder=1");
        if (debug.AlacDecoder) Log.Info("player: ffmpeg-tune alac=on sets bale_alac_decoder=1");
        if (debug.Mp2Decoder) Log.Info("player: ffmpeg-tune mp2=on sets bale_mp2_decoder=1");
        if (debug.PcmDecoder) Log.Info("player: ffmpeg-tune pcm=on sets bale_pcm_decoder=1");
        if (debug.SwrConverter) Log.Info("player: ffmpeg-tune swr=on sets bale_swr=1");
        if (debug.FlacDecoderOff) Log.Info("player: ffmpeg-tune flac=off leaves bale_flac_decoder unset (FFmpeg's FLAC decoder)");
        if (debug.TrueHdDecoderOff) Log.Info("player: ffmpeg-tune truehd=off leaves bale_truehd_decoder unset (FFmpeg's TrueHD decoder)");
        if (inPlace)
        {
            config.FFmpegOptions[FfmpegAudioSwitch.InPlaceKey] = "1";
            if (dolbyUniformType > 0)
                config.FFmpegOptions[FfmpegAudioSwitch.DolbyUniformTypeKey] = dolbyUniformType.ToString(CultureInfo.InvariantCulture);
            if (!debug.PcmUniformTypeOff) config.FFmpegOptions[FfmpegAudioSwitch.PcmUniformTypeKey] = "1";
        }
        if (!debug.TrueHdDecoderOff) config.FFmpegOptions[FfmpegAudioSwitch.TrueHdDecoderKey] = "1";
        if (!debug.FlacDecoderOff) config.FFmpegOptions[FfmpegAudioSwitch.FlacDecoderKey] = "1";
        if (debug.SwrConverter) config.FFmpegOptions[FfmpegAudioSwitch.SwrConverterKey] = "1";
        if (debug.OpusDecoder) config.FFmpegOptions[FfmpegAudioSwitch.OpusDecoderKey] = "1";
        if (debug.VorbisDecoder) config.FFmpegOptions[FfmpegAudioSwitch.VorbisDecoderKey] = "1";
        if (debug.DvdSubDecoder) config.FFmpegOptions[FfmpegAudioSwitch.DvdSubDecoderKey] = "1";
        if (debug.DvbSubDecoder) config.FFmpegOptions[FfmpegAudioSwitch.DvbSubDecoderKey] = "1";
        if (debug.AlacDecoder) config.FFmpegOptions[FfmpegAudioSwitch.AlacDecoderKey] = "1";
        if (debug.Mp2Decoder) config.FFmpegOptions[FfmpegAudioSwitch.Mp2DecoderKey] = "1";
        if (debug.PcmDecoder) config.FFmpegOptions[FfmpegAudioSwitch.PcmDecoderKey] = "1";
        return result with
        {
            AudioSwitchInPlace = inPlace,
            OwnDecoders = new(!debug.TrueHdDecoderOff, !debug.FlacDecoderOff, debug.OpusDecoder, debug.VorbisDecoder, debug.AlacDecoder,
                debug.Mp2Decoder, debug.PcmDecoder),
        };
    }

    private FilmGuard? Guard(Rav1gRouteDecision rav1g, bool sdrDisplay, bool stageOutput8Bit)
    {
        var guardToneMap = _route.ConsoleStage;
        if (!_route.DolbyVision7BaseLayer && tuning is not null) guardToneMap = tuning.RequiresToneMapGuard(_route);
        if (_rav1gRoute) return new(Rav1g: new(rav1g.Source, sdrDisplay, !ConsoleToneMapRuntime.SupportsP010, stageOutput8Bit));
        return guardToneMap || _route.DolbyVision7BaseLayer
            ? new(Stage: new(guardToneMap, _route.DolbyVision7BaseLayer, !ConsoleToneMapRuntime.SupportsP010, stageOutput8Bit,
                _route.SoftwareVideo))
            : null;
    }

    private uint EngineTarget()
    {
        var output = _engineOutput ?? DecideEngineOutput(false);
        if (output.Frames == "unknown") Log.Info("player: engine output depth unknown; bgra kept");
        var (code, name) = (output.Code, output.Target);
        if (tuning is not null && DebugEngineTargetSwitch.Code is { } forced)
            (code, name) = (forced, DebugEngineTargetSwitch.Mode + " (debug engine-target)");
        var display = question.DisplayBitsPerPixel is { } bpp ? $"{bpp}bpp" : "unknown";
        Log.Info($"player: engine output={name} frames={output.Frames} display={display} reason={output.Reason}");
        return code;
    }

    private EngineOutputDecision DecideEngineOutput(bool stageNv12Dithered) =>
        EngineOutputPolicy.Decide(question.Plan, _route, files, ConsoleToneMapRuntime.SupportsP010, question.DisplayBitsPerPixel,
            tuning is null ? "display" : DebugOutputDepthSwitch.Mode, stageNv12Dithered,
            rav1gDownscale: _rav1gRoute && _rav1g is { DownscaleStage: true });

    private string RouteText()
    {
        var software = _route.SoftwareVideo && _route.VideoCodec != "av1";
        return _route.UseFfmpeg
            ? "ffmpeg " + (_route.ConsoleToneMap ? (software ? "software + console tone map" : "d3d11va + console tone map")
                : _route.ConsoleDownscale ? (software ? "software + console downscale" : "d3d11va + console downscale")
                : _route.DolbyVision7BaseLayer ? "DV7 base layer"
                : _route.SoftwareVideo ? "software decode" : _route.DolbyVisionBaseLayer ? "system decoder, DV8 base layer" : "system decoder passthrough")
            : "Windows reader (direct)";
    }

    private static (T Answer, string[] Lines) Logged<T>(Func<T> work)
    {
        var before = Log.Messages.Count;
        var answer = work();
        return (answer, Log.Messages.Skip(before).ToArray());
    }
}
