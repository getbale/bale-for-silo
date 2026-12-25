using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>What the Rust range stream's block, cache and failure tests share.</summary>
internal static class RustRangeStreamTestSupport
{
    public const int BlockSize = 1024 * 1024;
    public static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(20);

    /// <summary>48 full blocks and a partial one: more than the 32-block cache holds.</summary>
    public static byte[] LargePayload { get; } = CreateLargePayload();

    private static byte[] CreateLargePayload()
    {
        var data = new byte[48 * BlockSize + 317];
        new Random(314159).NextBytes(data);
        return data;
    }

    /// <summary>With Bale's older reader, whose blocks these tests count (the engine's: <see cref="FilmReaderTests"/>).</summary>
    public static Task<RustRangeStream> OpenAsync(SiloClient client, int prefetchBlocks = RustRangeStream.DefaultPrefetchBlocks) =>
        client.Playback.OpenMedia(PlaybackMediaTestSupport.Plan()).OpenNativeStreamAsync(default, prefetchBlocks);

    /// <summary>The start of a block request; null for an open-ended one.</summary>
    public static long? BlockStart(string? range) =>
        range is not null && !range.EndsWith('-') ? long.Parse(range["bytes=".Length..range.IndexOf('-')]) : null;

    /// <summary>The blocks requested so far, in ascending order.</summary>
    public static long[] RequestedBlocks(LoopbackMediaServer server) =>
        server.Requests.Select(request => BlockStart(request.Range)).OfType<long>().Select(start => start / BlockSize).Order().ToArray();

    public static int BlockRequests(LoopbackMediaServer server, long block) => RequestedBlocks(server).Count(requested => requested == block);

    public static async Task EventuallyAsync(Func<bool> condition, string what)
    {
        var deadline = DateTime.UtcNow + WaitLimit;
        while (!condition())
        {
            Assert.True(DateTime.UtcNow < deadline, "timed out waiting for " + what);
            await Task.Delay(5);
        }
    }

    /// <summary>Time for a request that must not come to arrive anyway.</summary>
    public static Task SettleAsync() => Task.Delay(200);
}

/// <summary>
/// Holds the server's answers to block requests (all, or those <paramref name="holds"/> picks by block) and counts the open ones.
/// The first block's never waits: a stream opens with it.
/// </summary>
internal sealed class FetchGate(Func<long, bool>? holds = null)
{
    private readonly TaskCompletionSource _release = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private readonly Lock _lock = new();
    private int _held, _active, _maximum;

    public int Held { get { lock (_lock) return _held; } }
    /// <summary>The most block requests that waited for an answer at the same time.</summary>
    public int Maximum { get { lock (_lock) return _maximum; } }

    public void Release() => _release.TrySetResult();

    public async Task BeforeAnswer(string? range)
    {
        if (RustRangeStreamTestSupport.BlockStart(range) is not { } start || start == 0) return;
        var hold = holds?.Invoke(start / RustRangeStreamTestSupport.BlockSize) ?? true;
        lock (_lock)
        {
            _maximum = Math.Max(_maximum, ++_active);
            if (hold) _held++;
        }
        try { if (hold) await _release.Task; }
        finally { lock (_lock) { _active--; if (hold) _held--; } }
    }
}
