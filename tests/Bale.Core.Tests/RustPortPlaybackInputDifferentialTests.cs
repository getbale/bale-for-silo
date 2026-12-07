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
    public void ControlsState_MatchesReference()
    {
        var rng = new Random(4201);
        long[] hideAfters = [0, 1, 500, 5_000, -10, long.MaxValue / 4];

        foreach (var hideAfter in hideAfters)
        {
            var rust = new PlaybackControlsState(hideAfter);
            var reference = new PlaybackControlsStateReference(hideAfter);
            long now = 0;

            for (var step = 0; step < 1_000; step++)
            {
                now += rng.Next(-200, 3_000);
                switch (rng.Next(4))
                {
                    case 0:
                        rust.Show(now);
                        reference.Show(now);
                        break;
                    case 1:
                        rust.Input(now);
                        reference.Input(now);
                        break;
                    case 2:
                        rust.Hide();
                        reference.Hide();
                        break;
                    default:
                        var scrubbing = rng.Next(2) == 1;
                        Assert.Equal(reference.ShouldHide(now, scrubbing), rust.ShouldHide(now, scrubbing));
                        break;
                }

                Assert.Equal(reference.Visible, rust.Visible);
                Assert.Equal(reference.ShouldHide(now, false), rust.ShouldHide(now, false));
                Assert.Equal(reference.ShouldHide(now, true), rust.ShouldHide(now, true));
            }
        }
    }

    [Fact]
    public void Scrub_MatchesReference()
    {
        var rng = new Random(4202);
        var rust = new PlaybackScrub();
        var reference = new PlaybackScrubReference();

        for (var step = 0; step < 3_000; step++)
        {
            switch (rng.Next(5))
            {
                case 0:
                case 1:
                case 2:
                    var pos = NextWeirdDouble(rng);
                    var dur = NextWeirdNullableDouble(rng);
                    var forward = rng.Next(2) == 1;
                    AssertBitExact(reference.Nudge(pos, dur, forward), rust.Nudge(pos, dur, forward));
                    break;
                case 3:
                    AssertBitExact(reference.Commit(), rust.Commit());
                    break;
                default:
                    reference.Cancel();
                    rust.Cancel();
                    break;
            }

            Assert.Equal(reference.Active, rust.Active);
            AssertBitExact(reference.Preview, rust.Preview);
        }
    }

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

    [Fact]
    public void TransportDedup_MatchesReference()
    {
        var rng = new Random(4205);
        long[] windows = [0, 1, 500, 1_000, -5];

        foreach (var window in windows)
        {
            var rust = new PlaybackTransportDedup(window);
            var reference = new PlaybackTransportDedupReference(window);
            long now = 0;

            for (var step = 0; step < 1_000; step++)
            {
                now += rng.Next(-100, 800);
                if (rng.Next(2) == 0)
                    Assert.Equal(reference.AcceptKey(now), rust.AcceptKey(now));
                else
                    Assert.Equal(reference.AcceptSystem(now), rust.AcceptSystem(now));
            }
        }
    }
}
