using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// The whole answer to <see cref="FilmOpeningQuestion"/> (film_opening's <c>Opening</c>): the app reads the few parts of
/// <see cref="FilmOpening"/>, and the film in Rust acts on the rest.
/// </summary>
internal sealed record FullFilmOpening(PlaybackRouteDecision Route, string RouteWords, PlaybackStartWindow Window, string? Refused,
    FullEngineTarget Engine, FullSourcePlan? Source)
{
    private static readonly JsonSerializerOptions Json = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower, UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
        RespectRequiredConstructorParameters = true,
    };

    /// <summary>What <paramref name="question"/> gets for a title with these files.</summary>
    internal static FullFilmOpening Of(FilmOpeningQuestion question, TitleFiles files) =>
        files.Ask("film.opening", question.Write, BaleCoreJson.Default.JsonElement).Deserialize<FullFilmOpening>(Json)!;
}

/// <param name="Code">bale_gpu's number for the format of the engine's own surfaces.</param>
internal sealed record FullEngineTarget(uint Code, string[] Lines);

/// <param name="BufferMs">Null: as FFmpegInteropX has it.</param>
internal sealed record FullSourcePlan(string? DecoderLine, string[] SettingsLines, string[] Lines, string? Refused, FilmSettings Settings,
    Av1RouteDecision Av1, bool Rav1g, bool SoftwareVideo, bool OpensAtStart, bool AudioSwitchInPlace, FilmOwnDecoders OwnDecoders,
    int? BufferMs, FilmGuard? Guard);

/// <summary>What Bale changes of FFmpegInteropX's configuration; null leaves it as the wrapper has it.</summary>
/// <param name="Decoder">"automatic", "system" or "software".</param>
/// <param name="Options">Name and value of each, in the order to set them.</param>
internal sealed record FilmSettings(string Decoder, bool? Hdr, bool FastSeek, bool AutoExtendDuration, FilmReadAhead? ReadAhead,
    uint? ReadSize, uint? DecoderThreads, string[][] Options);

internal sealed record FilmReadAhead(bool Enabled, long Bytes, long Seconds);

/// <summary>The codecs that bale_gpu decodes on this mount instead of FFmpeg.</summary>
internal sealed record FilmOwnDecoders(bool Truehd, bool Flac, bool Opus, bool Vorbis, bool Alac, bool Mp2, bool Pcm);

/// <summary>What the decoded frames are checked for: one of the two.</summary>
internal sealed record FilmGuard(FilmRav1gGuard? Rav1g = null, FilmStageGuard? Stage = null);

internal sealed record FilmRav1gGuard(Av1SourceFacts Source, bool SdrDisplay, bool Nv12Only, bool Nv12Requested);

internal sealed record FilmStageGuard(bool ToneMap, bool BaseLayer, bool Nv12Only, bool Nv12Requested, bool SoftwareStage);

/// <summary>What a mount sets for rav1g, or with <see cref="Rav1g"/> false for dav1d (av1_decoder.rs).</summary>
internal sealed record Av1RouteDecision(bool Rav1g, int? BufferMs, int? OutputWidth, int? OutputHeight, bool ToneMap,
    Av1SourceFacts Source, int? DecodeAheadFrames, int? OutputTextures, bool DownscaleStage);

/// <summary>The planned file's bit depth and colour description, as Media Foundation numbers them.</summary>
internal sealed record Av1SourceFacts(long? BitDepth, uint? Primaries, uint? Transfer, uint? Matrix, double? FrameRate);

/// <summary>The way a film plays by itself, with only what a test wants to change of what decides it.</summary>
internal static class FilmRoutes
{
    /// <param name="softwareStage">The packaged bale_gpu runs its stage, also on FFmpeg's software frames.</param>
    /// <param name="display">Null: not known.</param>
    internal static PlaybackRouteDecision Decide(PlaybackPlan plan, bool isHls, bool ffmpegEnabled = true, bool forceFfmpeg = false,
        bool sdrOutput = false, TitleFiles? files = null, bool hlsThroughFfmpeg = false,
        IReadOnlyList<VideoDecodeCapability>? hardwareDecode = null, (int Width, int Height)? display = null, bool sdrDownscale = false,
        IReadOnlyList<VideoDecodeCapability>? softwareDecode = null, bool softwareStage = false, bool hardwareOnlyAbove1080p = false)
    {
        var attempt = FilmOpeningTestSupport.Usual with
        {
            FfmpegEnabled = ffmpegEnabled, ForceFfmpeg = forceFfmpeg, HlsThroughFfmpeg = hlsThroughFfmpeg,
            HardwareOnlyAbove1080p = hardwareOnlyAbove1080p, HasHdrOutput = !sdrOutput, HardwareDecode = hardwareDecode ?? [],
            SoftwareDecode = softwareDecode ?? [],
        };
        var console = FilmOpeningTestSupport.Package with { Stage = softwareStage, StageSdrDownscale = sdrDownscale };
        var question = new FilmOpeningQuestion(plan, plan.Source?.MediaFileId, isHls, false, 0, false, false, attempt, display, null, console);
        return FullFilmOpening.Of(question, files ?? TitleFiles.None).Route;
    }
}
