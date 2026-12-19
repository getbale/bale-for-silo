using static Bale.Core.Tests.RustRangeStreamTestSupport;
using static Bale.Core.Tests.RustRangeStreamTests;

namespace Bale.Core.Tests;

/// <summary>
/// The Rust range stream against wrong or failing answers, and a server that ignores ranges. The outage retry window is
/// tested in native/bale-core/src/range_stream.rs and retry_window.rs.
/// </summary>
public sealed class RustRangeStreamFaultTests
{
    /// <summary>Three full blocks.</summary>
    private static readonly byte[] Data = PlaybackMediaTestSupport.Data;

    [Fact]
    public async Task ACutBlockIsFetchedAgainWholeReusingItsBufferAndCountingItsBytes()
    {
        using var server = new LoopbackMediaServer(Data[..BlockSize])
        {
            // Request 1 is the open's probe, request 2 the block's first attempt.
            ChangeAnswer = (number, answer) => number == 2 ? answer with { Sent = 8192 } : answer,
        };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        var bytes = new byte[BlockSize];
        await stream.ReadExactlyAsync(bytes);
        Assert.True(Data.AsSpan(0, BlockSize).SequenceEqual(bytes));
        Assert.Equal(2, BlockRequests(server, 0));
        Assert.Equal(2, stream.BlockFetches);
        Assert.Equal(BlockSize + 8192, stream.DownloadedBytes);
        Assert.Equal(BlockSize, stream.BytesRead);
        Assert.Equal(1, stream.BlockAllocations);
        Assert.Equal(1, stream.BlockReuses);
    }

    [Fact]
    public async Task AReadFetchesAFailedPrefetchAgainWithADemandFetchsRetry()
    {
        using var server = new LoopbackMediaServer(Data);
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        // Speculation gets one attempt; the demand fetch then fails once and retries at once.
        server.Faults.Enqueue((BlockSize, MediaFault.Status500));
        server.Faults.Enqueue((BlockSize, MediaFault.Status500));
        await stream.ReadExactlyAsync(new byte[1]);
        await EventuallyAsync(() => server.Faults.Count == 1, "the failed prefetch");
        await SettleAsync();
        Assert.Equal(1, BlockRequests(server, 1));
        stream.Position = BlockSize;
        var bytes = new byte[100];
        await stream.ReadExactlyAsync(bytes);
        Assert.Equal(Data[BlockSize..(BlockSize + bytes.Length)], bytes);
        Assert.Equal(3, BlockRequests(server, 1));
    }

    [Fact]
    public async Task AWaitSpansAFailedPrefetchAndItsDemandFetchesAsOne()
    {
        var gate = new FetchGate(block => block == 1);
        using var server = new LoopbackMediaServer(Data) { BeforeAnswer = gate.BeforeAnswer };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        server.Faults.Enqueue((BlockSize, MediaFault.Status500));
        server.Faults.Enqueue((BlockSize, MediaFault.Status500));
        await stream.ReadExactlyAsync(new byte[1]);
        await EventuallyAsync(() => gate.Held == 1, "the prefetch");
        var (waits, time) = (stream.DemandWaits, stream.DemandWaitTime);
        stream.Position = BlockSize;
        var read = stream.ReadAsync(new byte[1].AsMemory()).AsTask();
        await EventuallyAsync(() => stream.DemandWaits == waits + 1, "the wait");
        gate.Release();
        Assert.Equal(1, await read.WaitAsync(WaitLimit));
        Assert.Equal(3, BlockRequests(server, 1));
        Assert.Equal(waits + 1, stream.DemandWaits);
        Assert.True(stream.DemandWaitTime > time);
    }

    [Theory]
    [InlineData("missing", null)]
    [InlineData("ignored-range", "bytes 1048576-2097151/3145728")]
    [InlineData("wrong-start", "bytes 1048577-2097151/3145728")]
    [InlineData("wrong-end", "bytes 1048576-2097150/3145728")]
    [InlineData("changed-length", "bytes 1048576-2097151/3145729")]
    [InlineData("wrong-unit", "items 1048576-2097151/3145728")]
    public async Task AnInvalidBlockContentRangeFailsTheReadAfterOneRetry(string kind, string? contentRange)
    {
        using var server = new LoopbackMediaServer(Data)
        {
            ChangeAnswer = (_, answer) => BlockStart(answer.Range) != BlockSize ? answer : answer with
            {
                Status = kind == "ignored-range" ? "200 OK" : answer.Status, ContentRange = contentRange,
            },
        };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        stream.Position = BlockSize;
        var error = await Assert.ThrowsAsync<IOException>(async () => await stream.ReadExactlyAsync(new byte[1]));
        Assert.Equal("The media server returned an invalid range response.", error.Message);
        Assert.Equal(2, BlockRequests(server, 1));
        Assert.Equal(BlockSize, stream.Position);
        Assert.Equal(0, stream.BytesRead);
        Assert.True(stream.LastReadFailed);
    }

    [Theory]
    [InlineData("missing", null)]
    [InlineData("wrong-start", "bytes 1-3145727/3145728")]
    [InlineData("wrong-unit", "items 0-3145727/3145728")]
    [InlineData("unknown-total", "bytes 0-3145727/*")]
    public async Task AnOpenWithoutAUsableContentRangeIsRejected(string _, string? contentRange)
    {
        using var server = new LoopbackMediaServer(Data) { ChangeAnswer = (_, answer) => answer with { ContentRange = contentRange } };
        using var client = Client(server);
        await Assert.ThrowsAsync<InvalidDataException>(() => OpenAsync(client));
        Assert.Single(server.Requests);
    }

    [Fact]
    public async Task AFullAnswerWithoutALengthIsRejected()
    {
        using var server = new LoopbackMediaServer(Data)
        {
            IgnoreRanges = true, ChangeAnswer = (_, answer) => answer with { ContentLength = null },
        };
        using var client = Client(server);
        await Assert.ThrowsAsync<InvalidDataException>(() => OpenAsync(client));
        Assert.Single(server.Requests);
    }

    [Fact]
    public async Task TheLengthIsContentRangesTotalNotTheBodysLength()
    {
        using var server = new LoopbackMediaServer(Data)
        {
            ChangeAnswer = (_, answer) => answer with { ContentRange = $"bytes 0-{Data.Length - 1}/{Data.Length + 1000}" },
        };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        Assert.Equal(Data.Length + 1000, stream.Length);
    }

    [Fact]
    public async Task AServerThatIgnoresRangesIsReadFromOneBody()
    {
        using var server = new LoopbackMediaServer(Data) { IgnoreRanges = true };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        Assert.False(stream.SupportsRanges);
        Assert.Equal(Data.Length, stream.Length);
        using var output = new MemoryStream();
        await stream.CopyToAsync(output);
        Assert.True(output.ToArray().AsSpan().SequenceEqual(Data));
        Assert.Single(server.Requests);
        Assert.Equal(0, stream.BlockFetches);
    }

    [Theory]
    [InlineData(1)]
    [InlineData(256 * 1024)]
    public async Task WithoutRangesASmallForwardSeekSkipsInTheSameBody(int skip)
    {
        using var server = new LoopbackMediaServer(Data) { IgnoreRanges = true };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        var bytes = new byte[1024];
        await stream.ReadExactlyAsync(bytes);
        stream.Seek(skip, SeekOrigin.Current);
        await stream.ReadExactlyAsync(bytes);
        Assert.Equal(Data[(1024 + skip)..(2048 + skip)], bytes);
        Assert.Single(server.Requests);
        // Skipped bytes were downloaded, not read; a sequential body has no demand waits.
        Assert.Equal(2048 + skip, stream.DownloadedBytes);
        Assert.Equal(2048, stream.BytesRead);
        Assert.Equal(0, stream.DemandWaits);
        Assert.Equal(TimeSpan.Zero, stream.DemandWaitTime);
        Assert.Equal(TimeSpan.Zero, stream.MaxDemandWaitTime);
    }

    [Fact]
    public async Task WithoutRangesAFarOrBackwardSeekReopensFromZero()
    {
        using var server = new LoopbackMediaServer(Data) { IgnoreRanges = true };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        var bytes = new byte[100];
        foreach (var position in new[] { 2 * BlockSize, 10 })
        {
            stream.Position = position;
            await stream.ReadExactlyAsync(bytes);
            Assert.Equal(Data[position..(position + bytes.Length)], bytes);
        }
        Assert.Equal(["bytes=0-", "bytes=0-", "bytes=0-"], server.Requests.Select(request => request.Range));
    }

    [Theory]
    [InlineData(0)]
    [InlineData(32 * 1024)] // The body is cut while skipping to the position.
    public async Task WithoutRangesACutBodyIsReopenedOnce(int position)
    {
        using var server = new LoopbackMediaServer(Data)
        {
            IgnoreRanges = true, ChangeAnswer = (number, answer) => number == 1 ? answer with { Sent = 8192 } : answer,
        };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        stream.Position = position;
        using var output = new MemoryStream();
        await stream.CopyToAsync(output, 8192);
        Assert.True(output.ToArray().AsSpan().SequenceEqual(Data.AsSpan(position)));
        Assert.Equal(["bytes=0-", "bytes=0-"], server.Requests.Select(request => request.Range));
    }

    [Fact]
    public async Task WithoutRangesASecondCutFailsTheReadWithoutAReconnectLoop()
    {
        using var server = new LoopbackMediaServer(Data)
        {
            IgnoreRanges = true, ChangeAnswer = (number, answer) => answer with { Sent = number == 1 ? 8192 : 0 },
        };
        using var client = Client(server);
        await using var stream = await OpenAsync(client);
        var bytes = new byte[8192];
        await stream.ReadExactlyAsync(bytes);
        await Assert.ThrowsAnyAsync<IOException>(async () => await stream.ReadExactlyAsync(bytes));
        Assert.Equal(2, server.Requests.Count);
        Assert.Equal(8192, stream.Position);
        Assert.True(stream.LastReadFailed);
    }
}
