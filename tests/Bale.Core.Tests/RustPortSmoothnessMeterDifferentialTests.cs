using Bale.Core.Playback;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public sealed class RustPortSmoothnessMeterDifferentialTests
{
    [Fact]
    public void RandomEventStreamsMatchReference()
    {
        var rng = new Random(15001);
        var events = Enum.GetValues<PlaybackSmoothnessEvent>();
        double?[] fpsSamples = [null, 0, -1, double.NaN, double.PositiveInfinity, 23.976, 24, 29.97, 30, 59.94, 60];

        for (int stream = 0; stream < 200; stream++)
        {
            var reference = new PlaybackSmoothnessMeterReference();
            var actual = new PlaybackSmoothnessMeter();
            var refStalls = new List<PlaybackStall>();
            var actStalls = new List<PlaybackStall>();
            reference.StallCompleted += refStalls.Add;
            actual.StallCompleted += actStalls.Add;

            double t = 0;
            double pos = 0;
            ulong dropped = 0;

            for (int step = 0; step < 150; step++)
            {
                t += rng.Next(10) == 0 ? -0.5 : rng.NextDouble() * 3.0;
                double timeArg = rng.Next(40) == 0 ? double.NaN : t;

                switch (rng.Next(6))
                {
                    case 0:
                    case 1:
                        var ev = events[rng.Next(events.Length)];
                        bool net = rng.Next(2) == 0;
                        reference.Observe(ev, timeArg, net);
                        actual.Observe(ev, timeArg, net);
                        break;
                    case 2:
                        dropped = rng.Next(5) == 0 ? (ulong)rng.Next(0, 5) : dropped + (ulong)rng.Next(0, 10);
                        reference.ObserveDropped(dropped);
                        actual.ObserveDropped(dropped);
                        break;
                    case 3:
                        pos = rng.Next(8) == 0 ? rng.NextDouble() * 1000 : pos + rng.NextDouble() * 2.5 - 0.3;
                        double posArg = rng.Next(30) == 0 ? double.NaN : pos;
                        reference.ObservePosition(posArg);
                        actual.ObservePosition(posArg);
                        break;
                    case 4:
                        bool nw = rng.Next(2) == 0;
                        reference.NoteNetworkWait(nw);
                        actual.NoteNetworkWait(nw);
                        break;
                    case 5:
                        if (rng.Next(4) == 0)
                        {
                            reference.BeginMount(timeArg);
                            actual.BeginMount(timeArg);
                        }
                        break;
                }

                Assert.Equal(refStalls, actStalls);

                var fps = fpsSamples[rng.Next(fpsSamples.Length)];
                var readTime = rng.Next(30) == 0 ? double.NaN : t + rng.NextDouble() * 2.0;
                var expectedSnap = reference.Read(readTime, fps);
                var actualSnap = actual.Read(readTime, fps);
                Assert.Equal(expectedSnap, actualSnap);
            }
        }
    }
}
