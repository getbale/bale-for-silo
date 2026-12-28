using System.Runtime.InteropServices;
using Bale.Core.Playback;

namespace Bale.Core.Native;

/// <summary>Where a film is (film/shared.rs's <c>Moment</c>; the fields' order is the C ABI).</summary>
[StructLayout(LayoutKind.Sequential)]
public struct FilmMoment
{
    /// <summary>In player seconds, both. The duration is no number while it isn't known.</summary>
    public double Position;
    public double Duration;
    public double FramesPerSecond;
    public double FrameDelay;
    /// <summary>The engine's own counts, which begin anew after a seek or a pause.</summary>
    public ulong FramesRendered;
    public ulong FramesDropped;
    public ulong FramesCorrupted;
    public uint Width;
    public uint Height;
    /// <summary>A number of Windows' <c>MediaPlaybackState</c>.</summary>
    public int Runs;
    private int _isRav1g;
    /// <summary>rav1g decodes the film, which is known before the film has opened.</summary>
    public readonly bool IsRav1g => _isRav1g != 0;
}

/// <summary>Where a film's reader begins.</summary>
/// <param name="Place">In player seconds, as <paramref name="LookAhead"/>, up to which the reader fetches what the opening needs.</param>
public readonly record struct FilmStart(double Place, double LookAhead)
{
    /// <summary>The functions of a library that hands over the film's packets, and how far before the place it may begin.</summary>
    public nint Packets { get; init; }
    public double Tolerance { get; init; }
    /// <summary>How far ahead Bale's older reader fetches; null for the one that ships.</summary>
    public int? OlderReader { get; init; }
}

/// <summary>What opens a film once its reader is there (film/films.rs's <c>OpenRequest</c>).</summary>
/// <param name="Title">What the system's media controls show, with <paramref name="Subtitle"/> under it.</param>
/// <param name="SubtitleStream">The film's own stream of pictures for the subtitles, which go to <paramref name="SubtitleToken"/>.</param>
/// <param name="CaptionToken">Who takes the closed captions. 0: nobody.</param>
/// <param name="Begins">The second of the title at which the player's clock is 0.</param>
/// <param name="Tuning">What the debug server asked for. Debug builds always have one.</param>
public sealed record FilmRequest(string Title, string? Subtitle, int? SubtitleStream, ulong SubtitleToken, ulong CaptionToken,
    double Begins, FilmTuning? Tuning = null);

/// <param name="IsDebugFile">No catalog knows the file.</param>
/// <param name="FrameLog">A line for each frame and each of the engine's events.</param>
/// <param name="Decoder">This and the two after it: the overrides in words, for the log.</param>
/// <param name="IsNew">The log doesn't have them yet.</param>
public sealed record FilmTuning(bool IsDebugFile, bool ReopensForDolby, bool FrameLog, string Decoder, string ToneMap, string ColorInfo,
    bool IsNew, int? OlderReader);

/// <summary>What the reader of a file has counted: only counts, never where in the file or from whom.</summary>
/// <param name="SmallestRead"><see cref="long.MaxValue"/> before the first.</param>
/// <param name="DemandWaits">Reads that had to wait for the network.</param>
/// <param name="DownloadedBytes">With those read ahead and those skipped.</param>
/// <param name="DownloadTime">Of all requests together.</param>
/// <param name="BlockAllocations">This and the next: only Bale's older reader has them.</param>
/// <param name="BufferedBytes">Read ahead right now. This and the next three: only the reader that ships has them.</param>
/// <param name="LastReadFailed">The latest read, and none has succeeded since: FFmpeg takes that for the end of the file.</param>
/// <param name="GivesParts">The server gives any part of the file.</param>
public sealed record FileReads(long Reads, long BytesRead, long SmallestRead, long BlockFetches, long CacheHits, long PrefetchHits,
    long DemandWaits, TimeSpan DemandWaitTime, TimeSpan MaxDemandWaitTime, long DownloadedBytes, TimeSpan DownloadTime,
    long BlockAllocations, long BlockReuses, long BufferedBytes, long Http3Bytes, long Retries, long Reconnects, bool LastReadFailed,
    bool GivesParts)
{
    internal static FileReads From(in NativeFileReads reads, bool lastReadFailed, bool givesParts) => new((long)reads.Reads,
        (long)reads.BytesRead, reads.SmallestRead == ulong.MaxValue ? long.MaxValue : (long)reads.SmallestRead, (long)reads.BlockFetches,
        (long)reads.CacheHits, (long)reads.PrefetchHits, (long)reads.DemandWaits, TimeSpan.FromMicroseconds(reads.DemandWaitUs),
        TimeSpan.FromMicroseconds(reads.MaxDemandWaitUs), (long)reads.DownloadedBytes, TimeSpan.FromMicroseconds(reads.DownloadUs),
        (long)reads.BlockAllocations, (long)reads.BlockReuses, (long)reads.BufferedBytes, (long)reads.Http3Bytes, (long)reads.Retries,
        (long)reads.Reconnects, lastReadFailed, givesParts);
}

/// <summary>What the reader of a film that only goes forward has counted.</summary>
/// <param name="Faulted">Its connection broke for good.</param>
/// <param name="Completed">It has all of the film.</param>
/// <param name="EndedWithoutMedia">The playlist's segments from the start to its end held no media.</param>
/// <param name="Transfer">The bytes of an HLS film's segments, and only the time while they arrived.</param>
public sealed record ForwardReads(long DownloadedBytes, TimeSpan DownloadTime, long BufferedBytes, bool Faulted, bool Completed,
    bool EndedWithoutMedia, (long Bytes, TimeSpan Time) Transfer)
{
    internal static ForwardReads From(in NativeForwardReads reads) => new((long)reads.DownloadedBytes,
        TimeSpan.FromMicroseconds(reads.DownloadUs), (long)reads.BufferedBytes, reads.Faulted != 0, reads.Completed != 0,
        reads.NoMedia != 0, ((long)reads.TransferBytes, TimeSpan.FromMicroseconds(reads.TransferUs)));
}

/// <summary>range_stream.rs's <c>RangeStats</c>.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct NativeFileReads
{
    public ulong Reads, BytesRead, SmallestRead, BlockFetches, CacheHits, PrefetchHits, DemandWaits, DemandWaitUs, MaxDemandWaitUs,
        DownloadedBytes, DownloadUs, BlockAllocations, BlockReuses, BufferedBytes, Http3Bytes, Retries, Reconnects;
}

/// <summary>progressive_stream.rs's <c>ProgressiveStats</c>.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct NativeForwardReads
{
    public ulong DownloadedBytes, DownloadUs, BufferedBytes, Position, Faulted, Completed, NoMedia, TransferBytes, TransferUs;
}

/// <summary>A film's streams and who decodes them (film/figures.rs).</summary>
/// <param name="Packets">What the library that hands over the packets says of itself, if it reads the film.</param>
/// <param name="Verdict">The last one on rav1g's pictures.</param>
/// <param name="GpuEngine">Whether those came from the graphics processor.</param>
public sealed record FilmFigures(FilmVideoFigures? Video, FilmAudioFigures? Audio, string? Packets, string? Verdict, bool? GpuEngine)
{
    // Only debug builds have the rest: what FFmpegInteropX was set to, and the picture's format as its source describes it
    // with the first sample and as the item's track.
    public string? ReadAhead { get; init; }
    public string? StreamReads { get; init; }
    public string? HdrSupport { get; init; }
    public string? DecoderMode { get; init; }
    public FilmFormat? SampleFormat { get; init; }
    public FilmFormat? TrackFormat { get; init; }
}

/// <param name="Decoder">For people, like the audio's.</param>
/// <param name="Engine">FFmpegInteropX's number for it, and <paramref name="Hardware"/> its number for what the console has.</param>
public sealed record FilmVideoFigures(string Codec, string Decoder, int Engine, int Hardware, int Width, int Height, double FramesPerSecond);

public sealed record FilmAudioFigures(string Codec, string Decoder, int Channels);

/// <summary>A format in Media Foundation's terms (film/media_type.rs).</summary>
/// <param name="Properties">Pairs of a name and an object with one value, whose name is its type.</param>
public sealed record FilmFormat(string Subtype, uint Width, uint Height, System.Text.Json.JsonElement[][] Properties)
{
    /// <summary>The properties as Windows' own classes give them.</summary>
    public Dictionary<Guid, object> Values()
    {
        var values = new Dictionary<Guid, object>();
        foreach (var pair in Properties)
            foreach (var value in pair[1].EnumerateObject())
                values[pair[0].GetGuid()] = value.Name switch
                {
                    "uint32" => value.Value.GetUInt32(),
                    "uint64" => ulong.Parse(value.Value.GetString()!, System.Globalization.CultureInfo.InvariantCulture),
                    "double" => value.Value.GetDouble(),
                    "guid" => value.Value.GetGuid(),
                    "blob" => Convert.FromHexString(value.Value.GetString()!),
                    "text" => value.Value.GetString()!,
                    // A type without a name here.
                    _ => value.Value.GetInt32(),
                };
        return values;
    }
}
