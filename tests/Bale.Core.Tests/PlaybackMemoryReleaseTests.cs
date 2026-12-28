using Bale.Core.Playback;

namespace Bale.Core.Tests;

public class PlaybackMemoryReleaseTests
{
    [Fact]
    public async Task NothingQueuedCompletesImmediately()
    {
        var release = new PlaybackMemoryRelease(() => throw new InvalidOperationException("not expected"));
        Assert.True(await release.WaitAsync(TimeSpan.Zero));
    }

    [Fact]
    public async Task QueuedPassesRunInOrderOffTheCallingThread()
    {
        var caller = Environment.CurrentManagedThreadId;
        var runs = new List<int>();
        var threads = new List<int>();
        var release = new PlaybackMemoryRelease(() =>
        {
            lock (runs)
            {
                runs.Add(runs.Count);
                threads.Add(Environment.CurrentManagedThreadId);
            }
            Thread.Sleep(20);
        });

        _ = release.Schedule();
        _ = release.Schedule();
        await release.Schedule();
        Assert.True(await release.WaitAsync(TimeSpan.FromSeconds(5)));
        Assert.Equal([0, 1, 2], runs);
        Assert.DoesNotContain(caller, threads);
    }

    [Fact]
    public async Task StartStopsWaitingAtTheLimitButThePassStillFinishes()
    {
        using var gate = new ManualResetEventSlim();
        var finished = false;
        var release = new PlaybackMemoryRelease(() => { gate.Wait(); finished = true; });
        var pass = release.Schedule();

        Assert.False(await release.WaitAsync(TimeSpan.FromMilliseconds(50)));
        Assert.False(finished);
        gate.Set();
        await pass;
        Assert.True(finished);
        Assert.True(await release.WaitAsync(TimeSpan.Zero));
    }

    [Fact]
    public async Task AFailingPassNeverFaultsTheQueue()
    {
        var calls = 0;
        var release = new PlaybackMemoryRelease(() =>
        {
            if (Interlocked.Increment(ref calls) == 1) throw new OutOfMemoryException("collect failed");
        });

        await release.Schedule();
        await release.Schedule();
        Assert.Equal(2, calls);
        Assert.True(await release.WaitAsync(TimeSpan.Zero));
    }

    [Fact]
    public void TheStartWaitIsBounded()
    {
        Assert.InRange(PlaybackMemoryRelease.StartWaitLimit, TimeSpan.FromSeconds(1), TimeSpan.FromSeconds(5));
    }

    /// <summary>When a film's end asks for it and a start waits for it is native/bale-app/src/player_flow's.</summary>
    [Fact]
    public void ThePageSchedulesAReleaseAndWaitsForItNoLongerThanAStartMay()
    {
        var page = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "PlayerPage.Host.cs"));
        Assert.Contains("case \"free_playback_memory\": _ = PlaybackMemoryRelease.Shared.Schedule(); break;", page);
        XboxSource.InOrder(XboxSource.Method(page, "private static Task<bool> FreeMemoryAsync()"), "UiResidency.EnterPlayback();",
            "PlaybackMemoryRelease.Shared.WaitAsync(PlaybackMemoryRelease.StartWaitLimit)");
    }
}
