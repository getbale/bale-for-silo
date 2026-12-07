using Bale.Core.Playback;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public class RustPortThroughputDifferentialTests
{
    [Fact]
    public void PlanThroughputMatchesReferenceOnRandomizedStreams()
    {
        var rng = new Random(20261207);
        var sources = new[] { new object(), new object(), new object() };
        var sawKbps = false;
        var sawNull = false;

        for (var trial = 0; trial < 200; trial++)
        {
            var rust = new PlanThroughput();
            var reference = new PlanThroughputReference();
            long nowMs = rng.NextInt64(-10_000, 100_000);
            var bytesPerSource = new long[sources.Length];

            for (var step = 0; step < 120; step++)
            {
                if (rng.Next(25) == 0)
                {
                    rust.Reset();
                    reference.Reset();
                }
                else
                {
                    var srcIdx = rng.Next(sources.Length);
                    var deltaMs = rng.Next(20) switch
                    {
                        0 => -rng.Next(1, 500),       // clock went back
                        1 => rng.Next(3_001, 10_000), // overlong window
                        2 => 0,                       // same tick
                        _ => rng.Next(50, 1_500),
                    };
                    nowMs += deltaMs;

                    var deltaBytes = rng.Next(10) switch
                    {
                        0 => -rng.Next(1, 100_000),       // counter went back
                        1 => 0,                           // idle window
                        2 => rng.NextInt64(1, 50_000_000),// high burst
                        _ => rng.Next(1, 500_000),
                    };
                    bytesPerSource[srcIdx] = Math.Max(0, bytesPerSource[srcIdx] + deltaBytes);

                    rust.Observe(sources[srcIdx], bytesPerSource[srcIdx], nowMs);
                    reference.Observe(sources[srcIdx], bytesPerSource[srcIdx], nowMs);
                }

                var kbps = rust.Kbps;
                Assert.Equal(reference.Kbps, kbps);
                Assert.Equal(reference.Bytes, rust.Bytes);
                if (kbps.HasValue) sawKbps = true;
                else sawNull = true;
            }
        }

        Assert.True(sawKbps);
        Assert.True(sawNull);
    }

    [Fact]
    public void SegmentThroughputMatchesReferenceOnRandomizedStreams()
    {
        var rng = new Random(20261208);
        var sources = new[] { new object(), new object(), new object() };
        var sawKbps = false;
        var sawNull = false;

        for (var trial = 0; trial < 200; trial++)
        {
            var rust = new SegmentThroughput();
            var reference = new SegmentThroughputReference();
            var bytesPerSource = new long[sources.Length];
            var ticksPerSource = new long[sources.Length];

            for (var step = 0; step < 120; step++)
            {
                if (rng.Next(25) == 0)
                {
                    rust.Reset();
                    reference.Reset();
                }
                else
                {
                    var srcIdx = rng.Next(sources.Length);
                    var deltaBytes = rng.Next(10) switch
                    {
                        0 => -rng.Next(1, 50_000),
                        1 => 0,
                        2 => rng.NextInt64(1, 50_000_000),
                        _ => rng.Next(1, 500_000),
                    };
                    var deltaTicks = rng.Next(10) switch
                    {
                        0 => -rng.Next(1, 500_000),
                        1 => rng.Next(1, 9), // sub-microsecond ticks
                        _ => rng.NextInt64(1, 5_000_000),
                    };
                    bytesPerSource[srcIdx] = Math.Max(0, bytesPerSource[srcIdx] + deltaBytes);
                    ticksPerSource[srcIdx] = Math.Max(0, ticksPerSource[srcIdx] + deltaTicks);

                    var time = TimeSpan.FromTicks(ticksPerSource[srcIdx]);
                    rust.Observe(sources[srcIdx], bytesPerSource[srcIdx], time);
                    reference.Observe(sources[srcIdx], bytesPerSource[srcIdx], time);
                }

                var kbps = rust.Kbps;
                Assert.Equal(reference.Kbps, kbps);
                Assert.Equal(reference.Bytes, rust.Bytes);
                Assert.Equal(reference.Time, rust.Time);
                if (kbps.HasValue) sawKbps = true;
                else sawNull = true;
            }
        }

        Assert.True(sawKbps);
        Assert.True(sawNull);
    }
}
