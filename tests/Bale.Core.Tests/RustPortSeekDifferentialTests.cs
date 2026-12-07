using System.Runtime.InteropServices;
using Bale.Core.Api.Models;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public sealed class RustPortSeekDifferentialTests
{
    private static readonly double[] Edges =
    [
        double.NaN, BitConverter.Int64BitsToDouble(0x7ff8000000000001), double.PositiveInfinity,
        double.NegativeInfinity, -0.0, 0, -double.Epsilon, double.Epsilon, -1, 1, 0.000001, 0.000002,
        0.5, 1.5, 29.5, 30, 30.5, 100, -double.MaxValue, double.MaxValue,
        Math.BitDecrement(TimeSpan.MaxValue.TotalSeconds), TimeSpan.MaxValue.TotalSeconds,
        Math.BitIncrement(TimeSpan.MaxValue.TotalSeconds),
    ];

    [Fact]
    public void NativeLayoutsMatch()
    {
        Assert.Equal(16, Marshal.SizeOf<NativeOptionalSeconds>());
        Assert.Equal(8, Marshal.OffsetOf<NativeOptionalSeconds>(nameof(NativeOptionalSeconds.HasValue)).ToInt32());
        Assert.Equal(88, Marshal.SizeOf<NativeSeekPlan>());
        Assert.Equal(80, Marshal.OffsetOf<NativeSeekPlan>(nameof(NativeSeekPlan.Progressive)).ToInt32());
        Assert.Equal(81, Marshal.OffsetOf<NativeSeekPlan>(nameof(NativeSeekPlan.SeekAnywhere)).ToInt32());
    }

    [Fact]
    public void TimelineAndStartPositionsMatchBitForBit()
    {
        var random = new Random(504);
        foreach (var source in Edges)
        foreach (var player in Edges)
        foreach (var offset in Edges)
            CompareTimeline(new() { SourceStartSeconds = source, PlayerStartSeconds = player, TimelineOffsetSeconds = offset },
                source, player, offset, player, offset, source);

        for (var i = 0; i < 6000; i++)
        {
            var source = Number(random);
            var player = Number(random);
            var offset = Number(random);
            var position = Number(random);
            var requested = Optional(random);
            var overridePosition = Optional(random);
            TimelineV3? plan = Flag(random)
                ? new() { SourceStartSeconds = Optional(random), PlayerStartSeconds = Optional(random), TimelineOffsetSeconds = Optional(random) }
                : null;
            CompareTimeline(plan, source, player, offset, position, requested, overridePosition);
        }
    }

    [Fact]
    public void SeekTargetsValidationAndMountEligibilityMatch()
    {
        var random = new Random(505);
        foreach (var seconds in Edges)
        foreach (var duration in Edges)
        {
            CompareSeek(seconds, duration, duration, 0);
            CompareSeek(seconds, null, duration, duration);
        }

        for (var i = 0; i < 10000; i++)
        {
            var seconds = Number(random);
            var duration = Optional(random);
            var offset = Number(random);
            var landing = i % 3 == 0 ? seconds + Edges[random.Next(Edges.Length)] : Number(random);
            CompareSeek(seconds, duration, offset, landing);
            var isHls = Flag(random);
            var canSeek = Flag(random);
            var hlsProtocol = isHls ? (Flag(random) ? "hls" : "HLS") : "http";
            var plan = new PlaybackPlan
            {
                Delivery = i % 5 == 0 ? "SERVER_REMUX_PROGRESSIVE" : "original_http",
                Source = i % 7 == 0 ? null : new() { DurationSeconds = duration },
                Stream = i % 13 == 0 ? null : new() { Protocol = hlsProtocol },
                Timeline = i % 11 == 0 ? null : new()
                {
                    SourceStartSeconds = i % 9 == 0 ? seconds + 1 : Optional(random),
                    TimelineOffsetSeconds = i % 4 == 0 ? null : offset,
                    SeekWindowStartSeconds = i % 3 == 0 ? 0 : Optional(random),
                    SeekWindowEndSeconds = i % 3 == 0 ? 200 : Optional(random),
                    CanSeekAnywhere = Flag(random),
                },
            };
            Assert.Equal(new PlaybackSeekReference(seconds).CanSeekInMount(plan, isHls, canSeek),
                new PlaybackSeek(seconds).CanSeekInMount(plan, isHls, canSeek));
            Assert.Equal(PlaybackReplanSeekReference.StartsAt(plan, seconds), PlaybackReplanSeek.StartsAt(plan, seconds));
        }
    }

    [Fact]
    public void EarlyRejectionAndNullArgumentsMatch()
    {
        Assert.Null(new PlaybackSeek(double.NaN).PlayerPosition(null!, null));
        Assert.Throws<NullReferenceException>(() => new PlaybackSeek(0).PlayerPosition(null!, null));
        Assert.False(new PlaybackSeek(0).CanSeekInMount(null!, false, false));
        Assert.Throws<NullReferenceException>(() => new PlaybackSeek(0).CanSeekInMount(null!, false, true));
        Assert.Throws<ArgumentNullException>(() => PlaybackReplanSeek.StartsAt(null!, 0));
    }

    private static void CompareTimeline(TimelineV3? plan, double source, double player, double offset,
        double position, double? requested, double? overridePosition)
    {
        var expectedFrom = PlaybackTimelineReference.From(plan);
        var actualFrom = PlaybackTimeline.From(plan);
        SameBits(expectedFrom.SourceStartSeconds, actualFrom.SourceStartSeconds);
        SameBits(expectedFrom.PlayerStartSeconds, actualFrom.PlayerStartSeconds);
        SameBits(expectedFrom.TimelineOffsetSeconds, actualFrom.TimelineOffsetSeconds);

        var expected = new PlaybackTimelineReference(source, player, offset);
        var actual = new PlaybackTimeline(source, player, offset);
        SameBits(expected.SourceForPlayer(position), actual.SourceForPlayer(position));
        SameBits(expected.PlayerForSource(position), actual.PlayerForSource(position));
        SameBits(expected.PlayerStart(overridePosition), actual.PlayerStart(overridePosition));
        SameBits(expected.SourceStart(requested, overridePosition), actual.SourceStart(requested, overridePosition));
        var expectedShift = expected.StartingAt(position);
        var actualShift = actual.StartingAt(position);
        Assert.Equal(ReferenceEquals(expected, expectedShift), ReferenceEquals(actual, actualShift));
        SameBits(expectedShift.TimelineOffsetSeconds, actualShift.TimelineOffsetSeconds);
        SameBits(PlaybackStartPositionReference.Resolve(overridePosition, source, requested),
            PlaybackStartPosition.Resolve(overridePosition, source, requested));
    }

    private static void CompareSeek(double seconds, double? duration, double offset, double landing)
    {
        SameBits(new PlaybackSeekReference(seconds).PlayerPosition(new(0, 0, offset), duration),
            new PlaybackSeek(seconds).PlayerPosition(new(0, 0, offset), duration));
        SameBits(PlaybackSeekReference.SkipTarget(seconds, duration, false), PlaybackSeek.SkipTarget(seconds, duration, false));
        SameBits(PlaybackSeekReference.SkipTarget(seconds, duration, true), PlaybackSeek.SkipTarget(seconds, duration, true));
        Assert.Equal(PlaybackSeekPolicyReference.IsValidRequest(seconds, duration), PlaybackSeekPolicy.IsValidRequest(seconds, duration));
        Assert.Equal(PlaybackSeekPolicyReference.NeedsNativeSeek(landing, seconds), PlaybackSeekPolicy.NeedsNativeSeek(landing, seconds));
    }

    private static void SameBits(double? expected, double? actual) =>
        Assert.Equal(Bits(expected), Bits(actual));

    private static long? Bits(double? value) => value is { } v ? BitConverter.DoubleToInt64Bits(v) : null;

    private static bool Flag(Random random) => random.Next(2) == 0;

    private static double? Optional(Random random) => random.Next(5) == 0 ? null : Number(random);

    private static double Number(Random random) => random.Next(4) switch
    {
        0 => Edges[random.Next(Edges.Length)],
        1 => BitConverter.Int64BitsToDouble(random.NextInt64(long.MinValue, long.MaxValue)),
        _ => random.NextDouble() * 300 - 50,
    };
}
