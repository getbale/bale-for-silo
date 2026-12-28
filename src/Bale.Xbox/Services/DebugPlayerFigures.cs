#if DEBUG_SERVER
using System.Diagnostics;
using System.Globalization;
using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug server's statistics: the rows that the player read (native/bale-app/src/player_stats/debug_rows.rs), and those that only
/// .NET can fill in. UI thread only.
/// </summary>
internal sealed class DebugPlayerFigures
{
    private const string Unavailable = "unavailable";

    // Of the film that plays, from before it opens.
    private DebugStageGpuTiming? _stageGpu;
    private DebugToneMapPeak? _toneMapPeak;
    private DebugVideoMediaType? _mediaType;
    private TimeSpan? _cpuTime;
    private long? _cpuAt;
    private string? _cpuFailure;

    // The native sample observer, only with frame-log on.
    private NativeFrameDelivery? _frames;
    private ulong _framesOf;

    internal IReadOnlyList<(string Label, string Value)> Rows { get; private set; } = [];

    /// <summary>Another film is about to open.</summary>
    internal void FilmComes()
    {
        _stageGpu = DebugStageGpuTiming.Capture();
        _toneMapPeak = DebugToneMapPeak.Capture();
        _mediaType = null;
        (_cpuTime, _cpuAt, _cpuFailure) = (null, null, null);
    }

    // ---- The frames

    /// <param name="observer">bale_gpu's own, which is ours from here on.</param>
    internal void Observe(ulong film, nint observer)
    {
        DropFrames();
        _framesOf = film;
        _frames = new(observer, () => TimeSpan.FromSeconds(DebugFilm.Now(film)?.Position ?? 0), () => DebugFilm.Now(film)?.Network);
    }

    /// <summary>The observer goes before the film closes.</summary>
    internal void PictureGoes(ulong film)
    {
        if (_framesOf == film) DropFrames();
    }

    private void DropFrames()
    {
        _frames?.Dispose();
        (_frames, _framesOf) = (null, 0);
    }

    internal void NoteSeek(ulong film, bool runs)
    {
        if (_framesOf == film) _frames?.SetSeeking(runs);
    }

    internal string LateFrameTrace => _frames?.DescribeLateFrameTrace() ?? "frame trace unavailable (no software video observer)\n";

    internal void ResetLateFrameTrace() => _frames?.ResetLateFrameTrace();

    // ---- The rows

    /// <summary>Completes the player's rows. False: they are the same as before.</summary>
    /// <param name="read">player_host/debug.rs's <c>Figures</c>.</param>
    internal bool Take(JsonElement read)
    {
        var values = Values(read);
        var rows = new List<(string Label, string Value)>();
        foreach (var row in read.GetProperty("rows").EnumerateArray())
        {
            var label = row[0].GetString()!;
            rows.Add((label, row[1].GetString() ?? values.GetValueOrDefault(label, Unavailable)));
        }
        if (Rows.SequenceEqual(rows)) return false;
        Rows = rows;
        return true;
    }

    /// <summary>What only .NET knows, by the labels of the rows.</summary>
    private Dictionary<string, string> Values(JsonElement read)
    {
        var film = read.GetProperty("film").GetUInt64();
        var hasSource = read.GetProperty("has_source").GetBoolean();
        var frames = film == 0 ? null : _frames?.Read();
        var values = new Dictionary<string, string>
        {
            ["Xbox memory"] = DebugXboxMemory.Describe(),
            ["Late frames"] = frames is null ? Unavailable : string.Create(CultureInfo.InvariantCulture,
                $"{frames.LateFrames} · {frames.RecentLateFrames}/10s ({frames.RecentLateFramesPerSecond:0.0}/s)"),
            ["Delivered ahead"] = frames?.DeliveredAheadSeconds is { } ahead
                ? ahead.ToString("0.000", CultureInfo.InvariantCulture) + " s" : Unavailable,
        };
        if (film == 0) return values;
        values["CPU"] = ProcessCpu();
        string? line = null;
        values["Stage GPU"] = Logged(_stageGpu?.ReadRow(out line), line);
        line = null;
        values["Tone-map peak"] = Logged(_toneMapPeak?.ReadRow(out line), line);
        ReadMediaType(read, film, hasSource);
        values["Video media type (track)"] = _mediaType?.Track ?? Unavailable;
        values["Video media type (mss)"] = _mediaType?.Sample ?? Unavailable;
        return values;
    }

    private static string Logged(string? row, string? line)
    {
        if (line is not null) Log.Info(line);
        return row ?? Unavailable;
    }

    private void ReadMediaType(JsonElement read, ulong film, bool hasSource)
    {
        var hasOpened = read.GetProperty("has_opened").GetBoolean();
        if (!hasOpened && !hasSource) return;
        var figures = DebugFilm.Figures(film);
        if (hasOpened && _mediaType is null)
        {
            _mediaType = new(read.GetProperty("reader").GetString()!);
            _mediaType.Opened(figures);
        }
        if (hasSource && figures is not null) _mediaType?.Refresh(figures, read.GetProperty("has_started").GetBoolean());
    }

    private string ProcessCpu()
    {
        var now = Stopwatch.GetTimestamp();
        var value = DebugProcessCpu.Read(out var failure);
        if (failure is not null && failure != _cpuFailure) Log.Info("player: " + failure);
        _cpuFailure = failure;
        var wall = _cpuAt is { } previous ? Stopwatch.GetElapsedTime(previous, now) : TimeSpan.Zero;
        var usage = DebugFfmpegPlaytest.CpuUsage(_cpuTime, value, wall, Environment.ProcessorCount);
        (_cpuTime, _cpuAt) = (value, now);
        return failure is null ? usage : string.Create(CultureInfo.InvariantCulture, $"{failure} · {Environment.ProcessorCount} CPUs");
    }
}
#endif
