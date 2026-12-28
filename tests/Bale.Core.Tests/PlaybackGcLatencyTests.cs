using System.Runtime;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

public class PlaybackGcLatencyTests
{
    [Theory]
    [InlineData(GCLatencyMode.Batch)]
    [InlineData(GCLatencyMode.Interactive)]
    [InlineData(GCLatencyMode.SustainedLowLatency)]
    public void FirstAcquireCapturesTheCurrentModeAndSetsSustained(GCLatencyMode original)
    {
        var mode = GCLatencyMode.Interactive;
        var changes = new List<GCLatencyMode>();
        var latency = new PlaybackGcLatency(() => mode, value => { mode = value; changes.Add(value); });
        Assert.False(latency.IsHeld);
        Assert.Equal(GCLatencyMode.Interactive, latency.OriginalMode);
        Assert.Empty(changes);
        mode = original;

        using var lease = latency.Acquire();
        Assert.True(latency.IsHeld);
        Assert.Equal(original, latency.OriginalMode);
        Assert.Equal(GCLatencyMode.SustainedLowLatency, mode);
        Assert.Equal([GCLatencyMode.SustainedLowLatency], changes);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void OverlappingPagesKeepSustainedUntilTheLastLeaseReleases(bool releaseOldPageFirst)
    {
        var mode = GCLatencyMode.Interactive;
        var changes = new List<GCLatencyMode>();
        var latency = new PlaybackGcLatency(() => mode, value => { mode = value; changes.Add(value); });
        var oldPage = latency.Acquire();
        var newPage = latency.Acquire();
        Assert.Equal([GCLatencyMode.SustainedLowLatency], changes);
        Assert.Equal(GCLatencyMode.Interactive, latency.OriginalMode);

        (releaseOldPageFirst ? oldPage : newPage).Dispose();
        Assert.True(latency.IsHeld);
        Assert.Equal(GCLatencyMode.SustainedLowLatency, mode);
        Assert.Single(changes);

        (releaseOldPageFirst ? newPage : oldPage).Dispose();
        Assert.False(latency.IsHeld);
        Assert.Equal(GCLatencyMode.Interactive, mode);
        Assert.Equal([GCLatencyMode.SustainedLowLatency, GCLatencyMode.Interactive], changes);
    }

    [Fact]
    public void LastReleaseRestoresTheCapturedModeEvenAfterADebugOverride()
    {
        var mode = GCLatencyMode.Batch;
        var latency = new PlaybackGcLatency(() => mode, value => mode = value);
        var lease = latency.Acquire();
        mode = GCLatencyMode.Interactive;
        Assert.Equal(GCLatencyMode.Batch, latency.OriginalMode);

        lease.Dispose();
        Assert.Equal(GCLatencyMode.Batch, mode);
        Assert.Equal(GCLatencyMode.Batch, latency.OriginalMode);
        Assert.False(latency.IsHeld);
    }

    [Fact]
    public void DoubleDisposeCannotReleaseAnotherPagesLease()
    {
        var mode = GCLatencyMode.Interactive;
        var changes = new List<GCLatencyMode>();
        var latency = new PlaybackGcLatency(() => mode, value => { mode = value; changes.Add(value); });
        var oldPage = latency.Acquire();
        var newPage = latency.Acquire();

        oldPage.Dispose();
        oldPage.Dispose();
        Assert.True(latency.IsHeld);
        Assert.Equal(GCLatencyMode.SustainedLowLatency, mode);
        Assert.Single(changes);

        newPage.Dispose();
        oldPage.Dispose();
        newPage.Dispose();
        Assert.False(latency.IsHeld);
        Assert.Equal(GCLatencyMode.Interactive, mode);
        Assert.Equal([GCLatencyMode.SustainedLowLatency, GCLatencyMode.Interactive], changes);
    }

    [Fact]
    public void EachNewGroupOfLeasesCapturesTheCurrentModeAgain()
    {
        var mode = GCLatencyMode.Interactive;
        var latency = new PlaybackGcLatency(() => mode, value => mode = value);
        latency.Acquire().Dispose();
        mode = GCLatencyMode.Batch;

        var lease = latency.Acquire();
        Assert.Equal(GCLatencyMode.Batch, latency.OriginalMode);
        Assert.Equal(GCLatencyMode.SustainedLowLatency, mode);
        lease.Dispose();
        Assert.Equal(GCLatencyMode.Batch, mode);
        Assert.False(latency.IsHeld);
    }

    [Theory]
    [InlineData(true, false)]
    [InlineData(false, true)]
    [InlineData(true, true)]
    public void SetFailuresNeverEscapeAcquireOrDispose(bool failAcquire, bool failRestore)
    {
        var mode = GCLatencyMode.Interactive;
        var changes = new List<GCLatencyMode>();
        var latency = new PlaybackGcLatency(() => mode, value =>
        {
            changes.Add(value);
            if (value == GCLatencyMode.SustainedLowLatency ? failAcquire : failRestore)
                throw new InvalidOperationException("GC mode unavailable.");
            mode = value;
        });

        var lease = latency.Acquire();
        Assert.True(latency.IsHeld);
        Assert.Equal(GCLatencyMode.Interactive, latency.OriginalMode);
        lease.Dispose();
        lease.Dispose();
        Assert.False(latency.IsHeld);
        Assert.Equal([GCLatencyMode.SustainedLowLatency, GCLatencyMode.Interactive], changes);
    }

    [Fact]
    public void ConcurrentAcquiresAndRepeatedDisposalsOnlyChangeModeAtTheBoundaries()
    {
        var mode = GCLatencyMode.Interactive;
        var changes = new List<GCLatencyMode>();
        var latency = new PlaybackGcLatency(() => mode, value => { mode = value; changes.Add(value); });
        var leases = new IDisposable[64];
        Parallel.For(0, leases.Length, i => leases[i] = latency.Acquire());
        Assert.True(latency.IsHeld);
        Assert.Equal(GCLatencyMode.Interactive, latency.OriginalMode);
        Assert.Equal([GCLatencyMode.SustainedLowLatency], changes);

        Parallel.For(0, leases.Length * 4, i => leases[i % leases.Length].Dispose());
        Assert.False(latency.IsHeld);
        Assert.Equal(GCLatencyMode.Interactive, mode);
        Assert.Equal([GCLatencyMode.SustainedLowLatency, GCLatencyMode.Interactive], changes);
    }

    /// <summary>When the player takes it and gives it back is native/bale-app/src/player_flow's.</summary>
    [Fact]
    public void ThePageHoldsOneLeaseInEveryBuildUntilItsPlayerIsOver()
    {
        var page = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "PlayerPage.Host.cs"));
        const string takes = "case \"take_gc_lease\": _gcLatency ??= PlaybackGcLatency.Shared.Acquire(); break;";
        Assert.Contains(takes, page[..page.IndexOf("#if DEBUG_SERVER", StringComparison.Ordinal)]);
        Assert.Equal(1, page.Split("PlaybackGcLatency.Shared.Acquire()").Length - 1);
        Assert.Contains("case \"end_gc_lease\": End(ref _gcLatency); break;", page);
        Assert.Contains("End(ref _gcLatency);", XboxSource.Method(page, "private void Over()"));
    }
}
