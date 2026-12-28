using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using Xunit;

namespace Bale.Core.Tests;

public sealed class RustPortPlaybackInputDifferentialTests
{
    private static void AssertBitExact(double expected, double actual)
    {
        Assert.Equal(BitConverter.DoubleToInt64Bits(expected), BitConverter.DoubleToInt64Bits(actual));
    }

    private static void AssertBitExact(double? expected, double? actual)
    {
        Assert.Equal(expected.HasValue, actual.HasValue);
        if (expected.HasValue && actual.HasValue)
            AssertBitExact(expected.Value, actual.Value);
    }

    private static double NextWeirdDouble(Random rng) => rng.Next(12) switch
    {
        0 => double.NaN,
        1 => double.PositiveInfinity,
        2 => double.NegativeInfinity,
        3 => -0.0,
        4 => 0.0,
        5 => -rng.NextDouble() * 50.0,
        6 => rng.NextDouble() * 1e6,
        _ => rng.NextDouble() * 300.0,
    };

    private static double? NextWeirdNullableDouble(Random rng) => rng.Next(6) == 0 ? null : NextWeirdDouble(rng);

    [Fact]
    public void HoldScan_MatchesReference()
    {
        var rng = new Random(4203);
        (long delay, double rate)[] configs =
        [
            (250, 60.0),
            (0, 120.0),
            (500, 15.5),
            (100, 0.0),
            (250, -30.0),
        ];

        foreach (var (delay, rate) in configs)
        {
            var rust = new PlaybackHoldScan(delay, rate);
            var reference = new PlaybackHoldScanReference(delay, rate);
            long now = 1_000;

            for (var step = 0; step < 1_000; step++)
            {
                now += rng.Next(-50, 500);
                switch (rng.Next(6))
                {
                    case 0:
                        var forward = rng.Next(2) == 1;
                        reference.Press(forward, now);
                        rust.Press(forward, now);
                        break;
                    case 1:
                    case 2:
                    case 3:
                    case 4:
                        var origin = NextWeirdDouble(rng);
                        var dur = NextWeirdNullableDouble(rng);
                        AssertBitExact(reference.Tick(now, origin, dur), rust.Tick(now, origin, dur));
                        break;
                    default:
                        AssertBitExact(reference.Release(), rust.Release());
                        break;
                }

                Assert.Equal(reference.Held, rust.Held);
                Assert.Equal(reference.Direction, rust.Direction);
                AssertBitExact(reference.Target, rust.Target);
            }
        }
    }

    [Fact]
    public void RemoteKeys_Exhaustive0To255_MatchesReference()
    {
        for (var key = 0; key <= 255; key++)
        for (var keyDown = 0; keyDown <= 1; keyDown++)
        for (var firstDown = 0; firstDown <= 1; firstDown++)
        for (var clean = 0; clean <= 1; clean++)
        for (var modifier = 0; modifier <= 1; modifier++)
        {
            var expected = PlaybackRemoteKeysReference.Action(key, keyDown == 1, firstDown == 1, clean == 1, modifier == 1);
            var actual = PlaybackRemoteKeys.Action(key, keyDown == 1, firstDown == 1, clean == 1, modifier == 1);
            Assert.Equal(expected, actual);
        }
    }

    [Fact]
    public void Chapters_MatchesReference()
    {
        var rng = new Random(4204);

        for (var trial = 0; trial < 2_000; trial++)
        {
            var len = rng.Next(0, 12);
            var starts = new double?[len];
            for (var i = 0; i < len; i++)
            {
                starts[i] = rng.Next(14) switch
                {
                    0 => null,
                    1 => double.NaN,
                    2 => double.PositiveInfinity,
                    3 => double.NegativeInfinity,
                    4 => -0.0,
                    5 => 0.0,
                    6 => -rng.NextDouble() * 10.0,
                    7 when i > 0 => starts[rng.Next(i)], // duplicate
                    _ => Math.Round(rng.NextDouble() * 600.0, 3),
                };
            }

            var pos = NextWeirdDouble(rng);
            AssertBitExact(PlaybackChaptersReference.Target(starts, pos, true), PlaybackChapters.Target(starts, pos, true));
            AssertBitExact(PlaybackChaptersReference.Target(starts, pos, false), PlaybackChapters.Target(starts, pos, false));
        }
    }
}
