using System.Globalization;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// silo-server subtitle_stream.go: windowed=1 opts PGS into positioned extraction with source PTS.
/// Keep a lead-in for an in-progress display set, and refresh ahead of the tail. The window's full
/// history stays seekable in Rust; crossing either edge fetches again, including while paused.
/// Delegates window math and refresh decisions to Rust (<c>native/bale-core/src/pgs_schedule.rs</c>).
/// </summary>
public sealed record PgsSubtitleRange(double Start, double End)
{
    public const int MaxBytes = 16 * 1024 * 1024;
    public const double LeadSeconds = 30, DurationSeconds = 180, RefreshSeconds = 45;

    public static PgsSubtitleRange At(double sourceSeconds) => BaleCorePgsSchedule.RangeAt(sourceSeconds);

    public bool Contains(double sourceSeconds) => BaleCorePgsSchedule.RangeContains(Start, End, sourceSeconds);

    public bool NeedsRefresh(double sourceSeconds, double? duration) =>
        BaleCorePgsSchedule.RangeNeedsRefresh(Start, End, sourceSeconds, duration);

    public Uri RequestUri(Uri source)
    {
        // The artifact may already carry window parameters; retain its authenticated track identity,
        // replacing only the window. The resolver validates these keys before accepting the artifact.
        var query = source.Query.TrimStart('?').Split('&', StringSplitOptions.RemoveEmptyEntries)
            .Where(pair => pair.Split('=')[0] is not ("windowed" or "position" or "duration"));
        var builder = new UriBuilder(source)
        {
            Query = string.Join("&", query.Append("windowed=1")
                .Append("position=" + Start.ToString("0.###", CultureInfo.InvariantCulture))
                .Append("duration=" + (End - Start).ToString("0.###", CultureInfo.InvariantCulture))),
        };
        return builder.Uri;
    }
}

public readonly record struct PgsSubtitleRefreshPlan(
    bool CancelLoading,
    bool ClearLoaded,
    bool StartFetch,
    PgsSubtitleRange? FetchRange);

/// <summary>
/// Pure PGS window refresh scheduling and dimension/backoff rules, delegated to Rust
/// (<c>native/bale-core/src/pgs_schedule.rs</c>).
/// </summary>
public static class PgsSubtitleSchedule
{
    public static PgsSubtitleRefreshPlan PlanRefresh(
        double sourceSeconds,
        double? durationSeconds,
        PgsSubtitleRange? loaded,
        PgsSubtitleRange? loading,
        long nowMs,
        long retryAfterMs) =>
        BaleCorePgsSchedule.PlanRefresh(sourceSeconds, durationSeconds, loaded, loading, nowMs, retryAfterMs);

    public static uint VideoDimension(long? size) => BaleCorePgsSchedule.VideoDimension(size);

    public static long RetryAfterMs(long nowMs) => BaleCorePgsSchedule.RetryAfterMs(nowMs);
}
