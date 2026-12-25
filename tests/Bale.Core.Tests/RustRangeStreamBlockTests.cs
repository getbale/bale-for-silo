using Bale.Core.Playback;
using static Bale.Core.Tests.RustRangeStreamTestSupport;
using static Bale.Core.Tests.RustRangeStreamTests;

namespace Bale.Core.Tests;

/// <summary>The Rust range stream's blocks, prefetch, 32-block cache, counters and lifetime, over the loopback server.</summary>
public sealed class RustRangeStreamBlockTests
{
    /// <summary>Three full blocks.</summary>
    private static readonly byte[] Data = PlaybackMediaTestSupport.Data;

    private static async Task ReadFullBlocksAsync(RustRangeStream stream)
    {
        var bytes = new byte[BlockSize];
        for (var block = 0; block < LargePayload.Length / BlockSize; block++)
        {
            await stream.ReadExactlyAsync(bytes);
            Assert.True(LargePayload.AsSpan(block * BlockSize, bytes.Length).SequenceEqual(bytes), $"Block {block} differs from the source.");
        }
    }

    [Fact]
    public async Task SequentialReadsRequestEachAlignedBlockOnceWithCredentials()
    {
        using var server = new LoopbackMediaServer(Data);
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        // The opening request already brings the first block.
        Assert.Equal("bytes=0-1048575", Assert.Single(server.Requests).Range);
        Assert.Equal(Data.Length, stream.Length);
        Assert.True(stream.CanRead);
        Assert.True(stream.CanSeek);
        Assert.False(stream.CanWrite);
        using var output = new MemoryStream();
        await stream.CopyToAsync(output);
        Assert.True(output.ToArray().AsSpan().SequenceEqual(Data));
        Assert.Equal(Data.Length, stream.Position);
        Assert.Equal(0, await stream.ReadAsync(new byte[1].AsMemory()));
        var requests = server.Requests.ToArray();
        Assert.Equal(["bytes=0-1048575", "bytes=1048576-2097151", "bytes=2097152-3145727"],
            requests.OrderBy(request => BlockStart(request.Range)).Select(request => request.Range));
        Assert.All(requests, request =>
        {
            Assert.Equal("Bearer test-access", request.Headers.Single(header => header.Key == "authorization").Value);
            Assert.Equal("profile", request.Headers.Single(header => header.Key == "x-profile-id").Value);
        });
        Assert.Equal(3, stream.BlockFetches);
        Assert.Equal(Data.Length, stream.BytesRead);
    }

    [Fact]
    public async Task DownloadCountersLeaveOutCacheReads()
    {
        using var server = new LoopbackMediaServer(Data[..BlockSize]);
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        await stream.ReadExactlyAsync(new byte[BlockSize]);
        Assert.Equal(BlockSize, stream.DownloadedBytes);
        var downloadTime = stream.DownloadTime;
        Assert.True(downloadTime > TimeSpan.Zero);
        stream.Position = 0;
        await stream.ReadExactlyAsync(new byte[100]);
        Assert.Equal(BlockSize, stream.DownloadedBytes);
        Assert.Equal(downloadTime, stream.DownloadTime);
        Assert.Equal(BlockSize + 100, stream.BytesRead);
    }

    [Fact]
    public async Task AlternatingPositionsTenMiBApartDoNotRefetchCachedBlocks()
    {
        using var server = new LoopbackMediaServer(LargePayload);
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        var bytes = new byte[4096];
        for (var read = 0; read < 40; read++)
        {
            var position = read % 2 == 0 ? 37 : 10 * BlockSize + 73;
            stream.Position = position;
            await stream.ReadExactlyAsync(bytes);
            Assert.True(LargePayload.AsSpan(position, bytes.Length).SequenceEqual(bytes));
        }
        await EventuallyAsync(() => server.Requests.Count >= 6, "the prefetches");
        // Two demanded blocks and their prefetches, each once.
        Assert.Equal([0, 1, 2, 10, 11, 12], RequestedBlocks(server));
        Assert.Equal(40, stream.Reads);
        // The far block's first read waits, and the first block's may: the opening brings it.
        Assert.InRange(stream.CacheHits, 38, 39);
        Assert.Equal(4096, stream.SmallestRead);
        Assert.Equal(40 * bytes.Length, stream.BytesRead);
    }

    [Fact]
    public async Task AReadPrefetchesTheNextTwoBlocksWhichThenCountAsPrefetchHits()
    {
        var gate = new FetchGate();
        using var server = new LoopbackMediaServer(Data) { BeforeAnswer = gate.BeforeAnswer };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        var bytes = new byte[100];
        await stream.ReadExactlyAsync(bytes);
        Assert.Equal(Data[..bytes.Length], bytes);
        await EventuallyAsync(() => gate.Held == 2, "two prefetches at once");
        Assert.Equal([0, 1, 2], RequestedBlocks(server));
        gate.Release();
        await EventuallyAsync(() => stream.DownloadedBytes == Data.Length, "both prefetches");
        // The bytes are counted just before the block reaches the cache.
        await SettleAsync();
        foreach (var block in new[] { 1, 2 })
        {
            stream.Position = block * BlockSize;
            await stream.ReadExactlyAsync(bytes);
            Assert.Equal(Data[(block * BlockSize)..(block * BlockSize + bytes.Length)], bytes);
        }
        Assert.Equal(2, stream.PrefetchHits);
        Assert.Equal(Data.Length, stream.DownloadedBytes);
        Assert.Equal(3, server.Requests.Count);
    }

    [Theory]
    [InlineData(2)]
    [InlineData(4)]
    [InlineData(16)]
    public async Task ThePrefetchDepthSetsHowFarAheadBlocksAreFetchedThreeAtATime(int depth)
    {
        var gate = new FetchGate();
        using var server = new LoopbackMediaServer(LargePayload) { BeforeAnswer = gate.BeforeAnswer };
        using var client = Client(server);
        await using var stream = await OpenAsync(client, depth);
        Assert.Equal(depth, stream.PrefetchBlocks);
        await stream.ReadExactlyAsync(new byte[1]);
        var atOnce = Math.Min(depth, 3);
        await EventuallyAsync(() => gate.Held == atOnce, "the fetches at once");
        await SettleAsync();
        Assert.Equal(Enumerable.Range(0, atOnce + 1).Select(block => (long)block), RequestedBlocks(server)); // Deeper speculation is queued.
        gate.Release();
        await EventuallyAsync(() => stream.DownloadedBytes >= (depth + 1L) * BlockSize, "every prefetch");
        await SettleAsync();
        Assert.Equal(Enumerable.Range(0, depth + 1).Select(block => (long)block), RequestedBlocks(server));
        Assert.Equal(atOnce, gate.Maximum);
    }

    [Fact]
    public async Task ADemandedBlockWaitsForAFetchSlotBehindRunningPrefetches()
    {
        var gate = new FetchGate(block => block != 0);
        using var server = new LoopbackMediaServer(LargePayload) { BeforeAnswer = gate.BeforeAnswer };
        using var client = Client(server);
        await using var stream = await OpenAsync(client, 4);
        Assert.Equal(1, await stream.ReadAsync(new byte[1].AsMemory()).AsTask().WaitAsync(WaitLimit));
        await EventuallyAsync(() => gate.Held == 3, "three prefetches");
        stream.Position = 20 * BlockSize;
        var bytes = new byte[100];
        var read = stream.ReadAsync(bytes.AsMemory()).AsTask();
        await SettleAsync();
        Assert.Equal([0, 1, 2, 3], RequestedBlocks(server));
        gate.Release();
        Assert.Equal(bytes.Length, await read.WaitAsync(WaitLimit));
        Assert.True(LargePayload.AsSpan(20 * BlockSize, bytes.Length).SequenceEqual(bytes));
        await EventuallyAsync(() => RequestedBlocks(server).Length == 10, "every queued fetch");
        Assert.Equal([0, 1, 2, 3, 4, 20, 21, 22, 23, 24], RequestedBlocks(server));
        Assert.Equal(3, gate.Maximum);
    }

    [Fact]
    public async Task ThePrefetchDepthIsPerStream()
    {
        using var server = new LoopbackMediaServer(Data);
        using var client = Client(server);
        var media = client.Playback.OpenMedia(PlaybackMediaTestSupport.Plan());
        await using var tuned = await media.OpenNativeStreamAsync(default, 8);
        await using var baseline = await media.OpenNativeStreamAsync(default, 2);
        await using var engine = await media.OpenNativeStreamAsync(default);
        Assert.Equal(8, tuned.PrefetchBlocks);
        Assert.Equal(16, RustRangeStream.MaximumPrefetchBlocks);
        Assert.Equal(2, baseline.PrefetchBlocks);
        Assert.Null(engine.PrefetchBlocks);
    }

    [Theory]
    [InlineData(-1)]
    [InlineData(0)]
    [InlineData(1)]
    [InlineData(17)]
    [InlineData(int.MaxValue)]
    public async Task AnInvalidPrefetchDepthIsRejectedBeforeAnyRequest(int depth)
    {
        using var server = new LoopbackMediaServer(Data);
        using var client = Client(server);
        var error = await Assert.ThrowsAsync<ArgumentOutOfRangeException>(() => OpenAsync(client, depth));
        Assert.Equal("prefetchBlocks", error.ParamName);
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task DemandWaitsMeasureUnfinishedFetchesButNotCacheHitsEmptyReadsOrTheEnd()
    {
        var gate = new FetchGate();
        using var server = new LoopbackMediaServer(Data[..(BlockSize + 32768)]) { BeforeAnswer = gate.BeforeAnswer };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        Assert.Equal(0, stream.DemandWaits);
        Assert.Equal(TimeSpan.Zero, stream.DemandWaitTime);
        Assert.Equal(TimeSpan.Zero, stream.MaxDemandWaitTime);
        stream.Position = BlockSize;
        var read = stream.ReadAsync(new byte[100].AsMemory()).AsTask();
        await EventuallyAsync(() => stream.DemandWaits == 1, "the wait");
        Assert.Equal(TimeSpan.Zero, stream.DemandWaitTime); // Counted at once, timed when it ends.
        gate.Release();
        Assert.Equal(100, await read.WaitAsync(WaitLimit));
        var total = stream.DemandWaitTime;
        Assert.True(total > TimeSpan.Zero);
        Assert.Equal(total, stream.MaxDemandWaitTime);
        stream.Position = BlockSize;
        await stream.ReadExactlyAsync(new byte[100]);
        Assert.Equal(0, await stream.ReadAsync(Memory<byte>.Empty));
        stream.Position = stream.Length;
        Assert.Equal(0, await stream.ReadAsync(new byte[1].AsMemory()));
        Assert.Equal(1, stream.DemandWaits);
        Assert.Equal(total, stream.DemandWaitTime);
        Assert.Equal(total, stream.MaxDemandWaitTime);
    }

    [Fact]
    public async Task JoiningAnUnfinishedPrefetchIsOneWaitOnTheSameFetchAndNoPrefetchHit()
    {
        var first = new FetchGate(block => block == 1);
        var second = new FetchGate(block => block == 2);
        using var server = new LoopbackMediaServer(Data)
        {
            BeforeAnswer = range => Task.WhenAll(first.BeforeAnswer(range), second.BeforeAnswer(range)),
        };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        stream.Position = BlockSize;
        var read = stream.ReadAsync(new byte[1].AsMemory()).AsTask();
        await EventuallyAsync(() => first.Held == 1 && second.Held == 1 && stream.DemandWaits == 1, "the demanded block and its prefetch");
        first.Release();
        Assert.Equal(1, await read.WaitAsync(WaitLimit));
        var firstWait = stream.DemandWaitTime;
        Assert.True(firstWait > TimeSpan.Zero);
        stream.Position = 2 * BlockSize;
        read = stream.ReadAsync(new byte[1].AsMemory()).AsTask();
        await EventuallyAsync(() => stream.DemandWaits == 2, "the second wait");
        second.Release();
        Assert.Equal(1, await read.WaitAsync(WaitLimit));
        Assert.Equal(1, BlockRequests(server, 2));
        Assert.Equal(0, stream.PrefetchHits);
        Assert.Equal(2, stream.DemandWaits);
        Assert.True(stream.DemandWaitTime > firstWait);
        Assert.InRange(stream.MaxDemandWaitTime, firstWait, stream.DemandWaitTime);
    }

    [Fact]
    public async Task AFarSeekFetchesNothingUntilTheReadThenItsAlignedBlock()
    {
        using var server = new LoopbackMediaServer(Data);
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        stream.Position = 2 * BlockSize + 17;
        await SettleAsync();
        Assert.Single(server.Requests);
        var bytes = new byte[4096];
        Assert.Equal(bytes.Length, await stream.ReadAsync(bytes.AsMemory()));
        Assert.Equal(Data[(2 * BlockSize + 17)..(2 * BlockSize + 17 + bytes.Length)], bytes);
        Assert.Equal(["bytes=0-1048575", "bytes=2097152-3145727"], server.Requests.Select(request => request.Range));
    }

    [Fact]
    public async Task SeeksInsideCachedBlocksReadWithoutAnotherFetch()
    {
        using var server = new LoopbackMediaServer(Data);
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        var bytes = new byte[100];
        stream.ReadExactly(bytes);
        foreach (var skip in new[] { 1, 256 * 1024 })
        {
            var position = stream.Position + skip;
            Assert.Equal(position, stream.Seek(skip, SeekOrigin.Current));
            await stream.ReadExactlyAsync(bytes);
            Assert.Equal(Data[(int)position..((int)position + bytes.Length)], bytes);
        }
        Assert.Equal(10, stream.Seek(10, SeekOrigin.Begin));
        Assert.Equal(100, stream.Read(bytes, 0, bytes.Length));
        Assert.Equal(Data[10..110], bytes);
        Assert.Equal(Data.Length - 100, stream.Seek(-100, SeekOrigin.End));
        stream.ReadExactly(bytes);
        Assert.Equal(Data[^100..], bytes);
        await EventuallyAsync(() => server.Requests.Count >= 3, "the prefetches");
        Assert.Equal([0, 1, 2], RequestedBlocks(server));
    }

    [Fact]
    public async Task AReadSpansCachedBlocksAndTheLastPartialBlock()
    {
        var payload = Data[..(2 * BlockSize + 123)];
        using var server = new LoopbackMediaServer(payload);
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        await stream.ReadExactlyAsync(new byte[payload.Length]);
        await SettleAsync(); // The last bytes are read just before their block reaches the cache.
        stream.Position = BlockSize - 17;
        var bytes = new byte[BlockSize + 200];
        Assert.Equal(BlockSize + 140, await stream.ReadAsync(bytes.AsMemory()));
        Assert.True(payload.AsSpan(BlockSize - 17).SequenceEqual(bytes.AsSpan(0, BlockSize + 140)));
        Assert.Equal(payload.Length, stream.Position);
        Assert.Equal(0, await stream.ReadAsync(new byte[1].AsMemory()));
        Assert.Equal([0, 1, 2], RequestedBlocks(server));
        Assert.Contains($"bytes={2 * BlockSize}-{payload.Length - 1}", server.Requests.Select(request => request.Range));
    }

    [Fact]
    public async Task AReadReturnsTheBytesItHasWithoutWaitingForTheNextBlock()
    {
        var gate = new FetchGate(block => block > 0);
        using var server = new LoopbackMediaServer(Data) { BeforeAnswer = gate.BeforeAnswer };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        stream.Position = BlockSize - 17;
        var bytes = new byte[100];
        Assert.Equal(17, await stream.ReadAsync(bytes.AsMemory()).AsTask().WaitAsync(WaitLimit));
        Assert.Equal(Data[(BlockSize - 17)..BlockSize], bytes[..17]);
        gate.Release();
    }

    [Theory]
    [InlineData(RustRangeStream.DefaultPrefetchBlocks)]
    [InlineData(RustRangeStream.MaximumPrefetchBlocks)]
    public async Task SequentialReadsReuseEvictedBuffersSoAllocationsStayBounded(int depth)
    {
        using var server = new LoopbackMediaServer(LargePayload);
        using var client = Client(server);
        await using var stream = await OpenAsync(client, depth);
        for (var pass = 0; pass < 2; pass++)
        {
            stream.Position = 0;
            await ReadFullBlocksAsync(stream);
        }
        // The 32 cached blocks plus headroom for running fetches and the reader.
        Assert.InRange(stream.BlockAllocations, 1, 32 + depth + 4);
        Assert.True(stream.BlockReuses > 0);
        // The partial tail keeps its own length after full blocks were reused.
        await stream.ReadExactlyAsync(new byte[1]);
        await SettleAsync();
        var tailStart = LargePayload.Length / BlockSize * BlockSize;
        stream.Position = tailStart - 17;
        var bytes = new byte[BlockSize];
        var count = await stream.ReadAsync(bytes.AsMemory());
        Assert.Equal(LargePayload.Length - tailStart + 17, count);
        Assert.True(LargePayload.AsSpan(tailStart - 17).SequenceEqual(bytes.AsSpan(0, count)));
        Assert.Equal(0, await stream.ReadAsync(bytes.AsMemory()));
    }

    [Fact]
    public async Task AlternatingFarApartPositionsStayExactWhileTheCacheThrashes()
    {
        using var server = new LoopbackMediaServer(LargePayload);
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        var bytes = new byte[4096];
        for (var read = 0; read < 96; read++)
        {
            var position = (read / 2 % 24 + (read % 2 == 0 ? 0 : 24)) * BlockSize + 73;
            stream.Position = position;
            await stream.ReadExactlyAsync(bytes);
            Assert.True(LargePayload.AsSpan(position, bytes.Length).SequenceEqual(bytes));
        }
        Assert.True(BlockRequests(server, 0) > 1);
        Assert.True(stream.BlockReuses > 0);
    }

    [Fact]
    public async Task TheLeastRecentlyUsedBlocksLeaveTheCacheAfterThirtyTwo()
    {
        using var server = new LoopbackMediaServer(LargePayload);
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        async Task ReadAt(int block)
        {
            stream.Position = block * BlockSize;
            var bytes = new byte[100];
            await stream.ReadExactlyAsync(bytes);
            Assert.True(LargePayload.AsSpan(block * BlockSize, bytes.Length).SequenceEqual(bytes));
        }
        for (var block = 0; block <= 34; block++)
        {
            await ReadAt(block);
            if (block == 20) await ReadAt(0); // Used again: younger than blocks 1 to 5, which go first.
        }
        // Blocks 0 to 36 with the prefetches: five more than the cache holds.
        await EventuallyAsync(() => stream.DownloadedBytes == 37L * BlockSize, "the last prefetches");
        await SettleAsync();
        await ReadAt(0);
        await ReadAt(34);
        Assert.Equal(1, BlockRequests(server, 0));
        Assert.Equal(1, BlockRequests(server, 34));
        await ReadAt(1);
        Assert.Equal(2, BlockRequests(server, 1));
    }

    [Fact]
    public async Task EmptyReadsAndReadsPastTheEndFetchNothing()
    {
        using var server = new LoopbackMediaServer(Data);
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        stream.Position = Data.Length + 1L;
        Assert.Equal(0, await stream.ReadAsync(new byte[1].AsMemory()));
        stream.Position = BlockSize;
        Assert.Equal(0, await stream.ReadAsync(Memory<byte>.Empty));
        using var canceled = new CancellationTokenSource();
        canceled.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(async () => await stream.ReadExactlyAsync(new byte[1], canceled.Token));
        Assert.Equal(BlockSize, stream.Position);
        await SettleAsync();
        Assert.Single(server.Requests);
        Assert.Throws<ArgumentOutOfRangeException>(() => stream.Position = -1);
        Assert.Throws<ArgumentOutOfRangeException>(() => stream.Seek(-1, SeekOrigin.Begin));
        Assert.Throws<NotSupportedException>(() => stream.SetLength(0));
        Assert.Throws<NotSupportedException>(() => stream.Write([1], 0, 1));
    }

    [Fact]
    public async Task DisposingWithThreeFetchesRunningEndsTheReadAndStartsNoQueuedFetch()
    {
        var gate = new FetchGate();
        using var server = new LoopbackMediaServer(LargePayload) { BeforeAnswer = gate.BeforeAnswer };
        using var client = Client(server);
        var stream = await OpenAsync(client, 4);
        await stream.ReadExactlyAsync(new byte[1]);
        await EventuallyAsync(() => gate.Held == 3, "three fetches at once");
        stream.Position = BlockSize;
        var read = stream.ReadAsync(new byte[100].AsMemory()).AsTask();
        stream.Dispose();
        await Assert.ThrowsAsync<ObjectDisposedException>(() => read.WaitAsync(WaitLimit));
        gate.Release();
        await EventuallyAsync(() => gate.Held == 0, "the running fetches' answers");
        await SettleAsync();
        Assert.Equal([0, 1, 2, 3], RequestedBlocks(server));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task ADisposedStreamRejectsReadsAndSeeks(bool ignoresRanges)
    {
        using var server = new LoopbackMediaServer(Data) { IgnoreRanges = ignoresRanges };
        using var client = Client(server);
        var stream = await OpenAsync(client);
        stream.Dispose();
        stream.Dispose();
        Assert.False(stream.CanRead);
        Assert.False(stream.CanSeek);
        await Assert.ThrowsAsync<ObjectDisposedException>(async () => await stream.ReadExactlyAsync(new byte[1]));
        Assert.Throws<ObjectDisposedException>(() => stream.Position = 0);
        Assert.Single(server.Requests);
    }

    /// <summary>
    /// The stream sends the headers captured for its own profile until it closes. Another profile's identity never reaches
    /// its requests, and neither a header check nor a 401 can bring it in.
    /// </summary>
    [Fact]
    public async Task AProfileChangeNeverReachesAnOpenStreamsRequests()
    {
        using var server = new LoopbackMediaServer(LargePayload);
        using var client = Client(server);
        var media = client.Playback.OpenMedia(PlaybackMediaTestSupport.Plan());
        await using var stream = await media.OpenNativeStreamAsync(default, RustRangeStream.DefaultPrefetchBlocks);
        client.UseProfile("other-profile");
        await stream.CheckHeadersAsync(default);
        stream.Position = BlockSize;
        await stream.ReadExactlyAsync(new byte[1]);
        server.AcceptedBearer = server.RefreshedBearer = "rotated-access";
        stream.Position = 20 * BlockSize;
        await Assert.ThrowsAsync<HttpRequestException>(async () => await stream.ReadExactlyAsync(new byte[1]));
        Assert.All(server.Requests.Where(request => request.Range is not null), request =>
        {
            Assert.Equal("profile", request.Headers.Single(header => header.Key == "x-profile-id").Value);
            Assert.Equal("test-profile-proof", request.Headers.Single(header => header.Key == "x-profile-token").Value);
            Assert.Equal("Bearer test-access", request.Headers.Single(header => header.Key == "authorization").Value);
        });
        // The old profile's media can't be opened again either.
        var requests = BlockRequests(server, 0);
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => media.OpenNativeStreamAsync(default));
        Assert.Equal(requests, BlockRequests(server, 0));
    }
}
