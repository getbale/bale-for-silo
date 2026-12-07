using Bale.Core.Playback;

namespace Bale.Core.Tests.Reference;

// Unmodified C# originals of PgsSubtitleRange and PlayerPage.PgsSubtitles scheduling
// decisions before the Rust port, kept for differential testing.

internal sealed record PgsSubtitleRangeReference(double Start, double End)
{
    public const double LeadSeconds = 30, DurationSeconds = 180, RefreshSeconds = 45;

    public static PgsSubtitleRangeReference At(double sourceSeconds)
    {
        var start = Math.Max(0, double.IsFinite(sourceSeconds) ? sourceSeconds - LeadSeconds : 0);
        return new(start, start + DurationSeconds);
    }

    public bool Contains(double sourceSeconds) => sourceSeconds >= Start && sourceSeconds < End;

    public bool NeedsRefresh(double sourceSeconds, double? duration) => !Contains(sourceSeconds)
        || (sourceSeconds >= End - RefreshSeconds && !(duration is > 0 && End >= duration));
}

internal static class PgsSubtitleScheduleReference
{
    public static PgsSubtitleRefreshPlan PlanRefresh(
        double sourceSeconds,
        double? durationSeconds,
        PgsSubtitleRangeReference? loaded,
        PgsSubtitleRangeReference? loading,
        long nowMs,
        long retryAfterMs)
    {
        var cancelLoading = false;
        if (loading is not null)
        {
            if (loading.Contains(sourceSeconds)) return new(false, false, false, null);
            cancelLoading = true;
        }
        if (loaded is not null && !loaded.NeedsRefresh(sourceSeconds, durationSeconds))
            return new(cancelLoading, false, false, null);
        if (nowMs < retryAfterMs)
            return new(cancelLoading, false, false, null);

        var clearLoaded = loaded?.Contains(sourceSeconds) != true;
        var next = PgsSubtitleRangeReference.At(sourceSeconds);
        return new(cancelLoading, clearLoaded, true, new(next.Start, next.End));
    }

    public static uint VideoDimension(long? size) => size is > 0 and <= 16384 ? (uint)size.Value : 0;

    public static long RetryAfterMs(long nowMs) => nowMs + 10000;
}
