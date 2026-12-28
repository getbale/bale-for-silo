using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>What the attempt has settled for its film so far.</summary>
public sealed record FilmAttemptFacts(bool FfmpegEnabled, bool ForceFfmpeg, bool HlsThroughFfmpeg, bool HardwareOnlyAbove1080p,
    bool HasHdrOutput, IReadOnlyList<VideoDecodeCapability> HardwareDecode, IReadOnlyList<VideoDecodeCapability> SoftwareDecode,
    bool SdrDownscaleDeclined, string Av1Decoder, bool Rav1gWithdrawn, int SdrWhiteNits);

/// <summary>What the package's libraries can do on this console.</summary>
/// <param name="Wrapper">FFmpegInteropX's version.</param>
/// <param name="Stage">bale_gpu has the stage that maps HDR and scales down; the others are what it writes.</param>
/// <param name="DolbyOutput">bale_gpu_dolby_output's last answer.</param>
public sealed record FilmConsoleFacts(string Wrapper, bool Stage, bool StageP010, bool StageDownscale, bool StageSdrDownscale,
    bool StageDitheredNv12, bool Rav1gUsable, int? DolbyOutput);

/// <summary>What a film is opened with, asked before its reader opens (native/bale-core/src/film_opening).</summary>
/// <param name="FileId">The file that plays.</param>
/// <param name="Place">Where the mount plays from, in player seconds.</param>
/// <param name="Resumes">The place is where the viewer stopped, so that a keyframe near it will do.</param>
/// <param name="Overrides">Writes what the debug server's switches change. Null in release builds.</param>
public sealed record FilmOpeningQuestion(PlaybackPlan Plan, string? FileId, bool IsHls, bool IsProgressive, double Place, bool Resumes,
    bool Paused, FilmAttemptFacts Attempt, (int Width, int Height)? Display, int? DisplayBitsPerPixel, FilmConsoleFacts Console,
    Action<Utf8JsonWriter>? Overrides = null)
{
    public FilmOpening Ask(TitleFiles files) => files.Ask("film.opening", Write, BaleCoreJson.Default.FilmOpening);

    internal void Write(Utf8JsonWriter writer)
    {
        writer.Server("plan", Plan);
        writer.Text("file", FileId);
        writer.WriteString("stream", IsHls ? "hls" : IsProgressive ? "progressive" : "file");
        writer.WriteNumber("place", Place);
        writer.WriteBoolean("resumes", Resumes);
        writer.WriteBoolean("paused", Paused);
        writer.WriteStartObject("attempt");
        WriteAttempt(writer);
        writer.WriteEndObject();
        writer.WriteStartObject("display");
        writer.WriteNumber("width", Display?.Width ?? 0);
        writer.WriteNumber("height", Display?.Height ?? 0);
        writer.Number("bits_per_pixel", DisplayBitsPerPixel);
        writer.WriteEndObject();
        writer.WriteStartObject("console");
        WriteConsole(writer);
        writer.WriteEndObject();
        if (Overrides is null) return;
        writer.WriteStartObject("overrides");
        Overrides(writer);
        writer.WriteEndObject();
    }

    private void WriteAttempt(Utf8JsonWriter writer)
    {
        writer.WriteBoolean("ffmpeg_enabled", Attempt.FfmpegEnabled);
        writer.WriteBoolean("force_ffmpeg", Attempt.ForceFfmpeg);
        writer.WriteBoolean("hls_through_ffmpeg", Attempt.HlsThroughFfmpeg);
        writer.WriteBoolean("hardware_only_above_1080p", Attempt.HardwareOnlyAbove1080p);
        writer.WriteBoolean("has_hdr_output", Attempt.HasHdrOutput);
        writer.Records("hardware_decode", Attempt.HardwareDecode.Where(decode => decode.Hardware).ToArray(),
            BaleCoreJson.Default.VideoDecodeCapability);
        writer.Records("software_decode", Attempt.SoftwareDecode.Where(decode => !decode.Hardware).ToArray(),
            BaleCoreJson.Default.VideoDecodeCapability);
        writer.WriteBoolean("sdr_downscale_declined", Attempt.SdrDownscaleDeclined);
        writer.WriteString("av1_decoder", Attempt.Av1Decoder);
        writer.WriteBoolean("rav1g_withdrawn", Attempt.Rav1gWithdrawn);
        writer.WriteNumber("sdr_white_nits", Attempt.SdrWhiteNits);
    }

    private void WriteConsole(Utf8JsonWriter writer)
    {
        writer.WriteString("wrapper", Console.Wrapper);
        writer.WriteBoolean("stage", Console.Stage);
        writer.WriteBoolean("stage_p010", Console.StageP010);
        writer.WriteBoolean("stage_downscale", Console.StageDownscale);
        writer.WriteBoolean("stage_sdr_downscale", Console.StageSdrDownscale);
        writer.WriteBoolean("stage_dithered_nv12", Console.StageDitheredNv12);
        writer.WriteBoolean("rav1g_usable", Console.Rav1gUsable);
        writer.Number("dolby_output", Console.DolbyOutput);
    }
}

/// <summary>What the opener does; every line of text is for the log.</summary>
/// <param name="Refused">Why the film can't be opened at all. No reader is opened for it.</param>
/// <param name="Source">Null: Windows' own reader plays the file.</param>
public sealed record FilmOpening(PlaybackRouteDecision Route, string RouteWords, PlaybackStartWindow Window, string? Refused,
    FilmEngineTarget Engine, FilmSourcePlan? Source);

/// <param name="Code">bale_gpu's number for the format of the engine's own surfaces.</param>
public sealed record FilmEngineTarget(uint Code, string[] Lines);

/// <summary>How FFmpegInteropX opens the film, and what is expected of it.</summary>
/// <param name="Refused">Why these settings can't play the film, once its reader is open.</param>
/// <param name="Av1">Also of a film that isn't AV1.</param>
/// <param name="Rav1g">rav1g decodes the film, or dav1d if the open can't have rav1g.</param>
/// <param name="OpensAtStart">Nobody has to seek to the start.</param>
/// <param name="BufferMs">Null: as FFmpegInteropX has it.</param>
public sealed record FilmSourcePlan(string? DecoderLine, string[] SettingsLines, string[] Lines, string? Refused, FilmSettings Settings,
    Rav1gRouteDecision Av1, bool Rav1g, bool SoftwareVideo, bool OpensAtStart, bool AudioSwitchInPlace, FilmOwnDecoders OwnDecoders,
    int? BufferMs, FilmGuard? Guard);

/// <summary>What Bale changes of FFmpegInteropX's configuration; null leaves it as the wrapper has it.</summary>
/// <param name="Decoder">"automatic", "system" or "software".</param>
/// <param name="Options">Name and value of each, in the order to set them.</param>
public sealed record FilmSettings(string Decoder, bool? Hdr, bool FastSeek, bool AutoExtendDuration, FilmReadAhead? ReadAhead,
    uint? ReadSize, uint? DecoderThreads, string[][] Options);

public sealed record FilmReadAhead(bool Enabled, long Bytes, long Seconds);

/// <summary>The codecs that bale_gpu decodes on this mount instead of FFmpeg.</summary>
public sealed record FilmOwnDecoders(bool Truehd, bool Flac, bool Opus, bool Vorbis, bool Alac, bool Mp2, bool Pcm);

/// <summary>What the decoded frames are checked for: one of the two.</summary>
public sealed record FilmGuard(FilmRav1gGuard? Rav1g = null, FilmStageGuard? Stage = null);

public sealed record FilmRav1gGuard(Av1SourceFacts Source, bool SdrDisplay, bool Nv12Only, bool Nv12Requested);

public sealed record FilmStageGuard(bool ToneMap, bool BaseLayer, bool Nv12Only, bool Nv12Requested, bool SoftwareStage);
