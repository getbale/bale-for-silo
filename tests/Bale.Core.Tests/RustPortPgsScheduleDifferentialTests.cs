using Bale.Core.Playback;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public class RustPortPgsScheduleDifferentialTests
{
    private static double NextDoubleCase(Random rng) => rng.Next(12) switch
    {
        0 => double.NaN,
        1 => double.PositiveInfinity,
        2 => double.NegativeInfinity,
        3 => -0.0,
        4 => 0.0,
        5 => -rng.NextDouble() * 100.0,
        6 => rng.Next(0, 60),
        _ => rng.NextDouble() * 10_000.0 - 50.0,
    };

    private static void AssertBitExact(double expected, double actual) =>
        Assert.Equal(BitConverter.DoubleToInt64Bits(expected), BitConverter.DoubleToInt64Bits(actual));

    [Fact]
    public void PgsRangeMatchesReferenceOnRandomizedInputs()
    {
        var rng = new Random(20261209);
        for (var i = 0; i < 2_000; i++)
        {
            var src = NextDoubleCase(rng);
            var rust = PgsSubtitleRange.At(src);
            var reference = PgsSubtitleRangeReference.At(src);
            AssertBitExact(reference.Start, rust.Start);
            AssertBitExact(reference.End, rust.End);

            var probe = NextDoubleCase(rng);
            Assert.Equal(reference.Contains(probe), rust.Contains(probe));

            double? duration = rng.Next(3) == 0 ? null : NextDoubleCase(rng);
            Assert.Equal(reference.NeedsRefresh(probe, duration), rust.NeedsRefresh(probe, duration));
        }
    }

    [Fact]
    public void PgsRefreshPlanMatchesReferenceOnRandomizedInputs()
    {
        var rng = new Random(20261210);
        var sawCancelOnly = false;
        var sawPrefetch = false;
        var sawClearAndFetch = false;
        var sawRetryGate = false;

        for (var i = 0; i < 3_000; i++)
        {
            var src = NextDoubleCase(rng);
            double? duration = rng.Next(3) == 0 ? null : NextDoubleCase(rng);
            PgsSubtitleRange? loaded = rng.Next(3) == 0 ? null : PgsSubtitleRange.At(NextDoubleCase(rng));
            PgsSubtitleRange? loading = rng.Next(3) == 0 ? null : PgsSubtitleRange.At(NextDoubleCase(rng));
            var loadedRef = loaded is null ? null : new PgsSubtitleRangeReference(loaded.Start, loaded.End);
            var loadingRef = loading is null ? null : new PgsSubtitleRangeReference(loading.Start, loading.End);

            var nowMs = rng.NextInt64(0, 100_000);
            var retryAfterMs = rng.Next(3) == 0 ? nowMs + rng.Next(1, 10_000) : nowMs - rng.Next(0, 10_000);

            var rust = PgsSubtitleSchedule.PlanRefresh(src, duration, loaded, loading, nowMs, retryAfterMs);
            var reference = PgsSubtitleScheduleReference.PlanRefresh(src, duration, loadedRef, loadingRef, nowMs, retryAfterMs);

            Assert.Equal(reference.CancelLoading, rust.CancelLoading);
            Assert.Equal(reference.ClearLoaded, rust.ClearLoaded);
            Assert.Equal(reference.StartFetch, rust.StartFetch);
            if (reference.FetchRange is null)
            {
                Assert.Null(rust.FetchRange);
            }
            else
            {
                Assert.NotNull(rust.FetchRange);
                AssertBitExact(reference.FetchRange.Start, rust.FetchRange!.Start);
                AssertBitExact(reference.FetchRange.End, rust.FetchRange.End);
            }

            if (rust.CancelLoading && !rust.StartFetch) sawCancelOnly = true;
            if (rust.StartFetch && !rust.ClearLoaded) sawPrefetch = true;
            if (rust.StartFetch && rust.ClearLoaded) sawClearAndFetch = true;
            if (!rust.StartFetch && nowMs < retryAfterMs) sawRetryGate = true;
        }

        Assert.True(sawCancelOnly);
        Assert.True(sawPrefetch);
        Assert.True(sawClearAndFetch);
        Assert.True(sawRetryGate);
    }

    [Fact]
    public void VideoDimensionAndRetryAfterMatchReference()
    {
        long?[] sizes = [null, long.MinValue, -1, 0, 1, 720, 1080, 3840, 16384, 16385, long.MaxValue];
        foreach (var size in sizes)
            Assert.Equal(PgsSubtitleScheduleReference.VideoDimension(size), PgsSubtitleSchedule.VideoDimension(size));

        long[] ticks = [0, 1, 123_456, long.MaxValue - 10_000, long.MaxValue];
        foreach (var now in ticks)
            Assert.Equal(PgsSubtitleScheduleReference.RetryAfterMs(now), PgsSubtitleSchedule.RetryAfterMs(now));
    }
}
