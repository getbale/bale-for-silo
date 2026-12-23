using System.Net;
using Bale.Core.Api.Models;
using Bale.Core.Playback;
using static Bale.Core.Tests.RustRangeStreamTestSupport;
using Account = Bale.Core.Auth.Account;
using TokenPair = Bale.Core.Auth.TokenPair;

namespace Bale.Core.Tests;

/// <summary>
/// Slice 7 of the Rust port (docs/rust-port.md): the Rust range stream over a real loopback HTTP server, since
/// the Rust side can't use an in-memory .NET handler. Blocks, cache and counters: <see cref="RustRangeStreamBlockTests"/>;
/// wrong answers and servers without ranges: <see cref="RustRangeStreamFaultTests"/>.
/// </summary>
public sealed class RustRangeStreamTests
{
    private static readonly byte[] Payload = Enumerable.Range(0, 9 * 1024 * 1024 + 12345).Select(i => (byte)(i * 31 % 251)).ToArray();

    internal static SiloClient Client(LoopbackMediaServer server, long expiresIn = 3600)
    {
        var client = new SiloClient(server.Uri, PlaybackTestSupport.Identity);
        client.SignIn(new TokenPair { AccessToken = "test-access", RefreshToken = "test-refresh", ExpiresIn = expiresIn,
                User = new Account { Id = "account" } },
            profileId: "profile", profileToken: "test-profile-proof");
        return client;
    }

    private static PlaybackPlan Plan() => PlaybackMediaTestSupport.Plan();

    /// <summary>Reads the same random seek/read sequence and checks every byte against the payload.</summary>
    private static void ReadRandomly(Stream stream, int seed, byte[] payload)
    {
        var random = new Random(seed);
        var buffer = new byte[3 * 1024 * 1024];
        for (var step = 0; step < 120; step++)
        {
            if (random.Next(4) == 0) stream.Position = random.NextInt64(0, payload.Length + 10);
            var size = random.Next(4) switch { 0 => random.Next(1, 64), 1 => 64 * 1024, 2 => random.Next(1, 1_500_000), _ => buffer.Length };
            var at = stream.Position;
            var count = stream.Read(buffer, 0, size);
            if (at >= payload.Length) Assert.Equal(0, count);
            else
            {
                Assert.InRange(count, 1, size);
                Assert.True(buffer.AsSpan(0, count).SequenceEqual(payload.AsSpan((int)at, count)), $"seed {seed} step {step} at {at}");
            }
        }
    }

    [Fact]
    public async Task RandomReadsMatchThePayload()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        for (var seed = 0; seed < 3; seed++)
        {
            await using var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
            Assert.True(rust.SupportsRanges);
            Assert.Equal(Payload.Length, rust.Length);
            ReadRandomly(rust, seed, Payload);
        }
    }

    [Fact]
    public async Task PacedSequentialReadsFetchEachBlockOnceMostlyAhead()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        var blocks = (Payload.Length + (1 << 20) - 1) >> 20;
        await using var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        var buffer = new byte[64 * 1024];
        long total = 0;
        int count;
        while ((count = rust.Read(buffer, 0, buffer.Length)) > 0)
        {
            Assert.True(buffer.AsSpan(0, count).SequenceEqual(Payload.AsSpan((int)total, count)));
            total += count;
            // Playback consumes far slower than memcpy: give speculation time to land.
            Thread.Sleep(2);
        }
        Assert.Equal(blocks, rust.BlockFetches);
        Assert.Equal(Payload.Length, rust.BytesRead);
        Assert.True(rust.CacheHits > 0);
        Assert.True(rust.PrefetchHits > blocks / 2, $"prefetch hits {rust.PrefetchHits}");
    }

    /// <summary>
    /// Block fetches must reuse pooled connections. On the console a fresh connection per block (TCP and
    /// TLS handshakes, then slow start) cut Rust's per-block rate ~10x and multiplied stream waits.
    /// </summary>
    [Fact]
    public async Task BlockFetchesReuseConnections()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        await using (var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default))
        {
            var buffer = new byte[64 * 1024];
            while (rust.Read(buffer, 0, buffer.Length) > 0) { }
            Assert.Equal(10, rust.BlockFetches);
        }
        // One per worker; the opening request's is the first.
        Assert.InRange(server.Connections, 1, 3);
    }

    [Fact]
    public async Task AServerWithoutRangesGetsTheSequentialReader()
    {
        using var server = new LoopbackMediaServer(Payload[..(2 * 1024 * 1024)]) { IgnoreRanges = true };
        using var client = Client(server);
        await using var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        Assert.False(rust.SupportsRanges);
        ReadRandomly(rust, 7, Payload[..(2 * 1024 * 1024)]);
    }

    [Fact]
    public async Task ADemandBlockFailingOnceIsRetried()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        await using var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        server.Faults.Enqueue((4 << 20, MediaFault.Status500));
        server.Faults.Enqueue((5 << 20, MediaFault.Truncate));
        rust.Position = 4 << 20;
        var buffer = new byte[2 << 20];
        var count = rust.Read(buffer, 0, buffer.Length);
        Assert.True(buffer.AsSpan(0, count).SequenceEqual(Payload.AsSpan(4 << 20, count)));
        rust.Position = 5 << 20;
        count = rust.Read(buffer, 0, buffer.Length);
        Assert.True(buffer.AsSpan(0, count).SequenceEqual(Payload.AsSpan(5 << 20, count)));
    }

    [Fact]
    public async Task ABlockFailingTwiceRidesOutTheOutageButAWrongRangeFailsTheRead()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        await using var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        server.Faults.Enqueue((6 << 20, MediaFault.Status500));
        server.Faults.Enqueue((6 << 20, MediaFault.Status500));
        rust.Position = 6 << 20;
        // retry_window.rs (silo-android bb59172f8): after the immediate retry, a transient failure waits 1 s and
        // tries again while the outage's window lasts. The window's own limits are Rust tests.
        var started = System.Diagnostics.Stopwatch.StartNew();
        var buffer = new byte[100];
        var count = await Task.Run(() => rust.Read(buffer, 0, buffer.Length));
        Assert.True(buffer.AsSpan(0, count).SequenceEqual(Payload.AsSpan(6 << 20, count)));
        Assert.InRange(started.ElapsedMilliseconds, 900, 10_000);
        // A fresh stream, at a block the first one never fetches: its prefetch of blocks 7 and 8 can
        // still be in flight and would take faults queued for them. A wrong range is not transient.
        await using var fresh = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        server.Faults.Enqueue((3 << 20, MediaFault.WrongRange));
        server.Faults.Enqueue((3 << 20, MediaFault.WrongRange));
        fresh.Position = 3 << 20;
        await Assert.ThrowsAsync<IOException>(() => Task.Run(() => fresh.Read(new byte[100], 0, 100)));
    }

    [Fact]
    public async Task DisposingWakesAStalledRead()
    {
        using var server = new LoopbackMediaServer(Payload) { StallBlockRequests = true };
        using var client = Client(server);
        var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        rust.Position = 1 << 20;
        var read = Task.Run(() => rust.Read(new byte[100], 0, 100));
        await Task.Delay(300);
        Assert.False(read.IsCompleted);
        rust.Dispose();
        var error = await Assert.ThrowsAnyAsync<Exception>(() => read.WaitAsync(TimeSpan.FromSeconds(5)));
        Assert.IsType<ObjectDisposedException>(error);
    }

    [Fact]
    public async Task StoppingTheReadsWakesAStalledReadAndFailsLaterOnes()
    {
        using var server = new LoopbackMediaServer(Payload) { StallBlockRequests = true };
        using var client = Client(server);
        var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        rust.Position = 1 << 20;
        var read = Task.Run(() => rust.Read(new byte[100], 0, 100));
        await Task.Delay(300);
        Assert.False(read.IsCompleted);
        rust.StopReading();
        await Assert.ThrowsAsync<ObjectDisposedException>(() => read.WaitAsync(TimeSpan.FromSeconds(5)));
        await Assert.ThrowsAsync<ObjectDisposedException>(() =>
            Task.Run(() => rust.Read(new byte[100], 0, 100)).WaitAsync(TimeSpan.FromSeconds(5)));
        rust.StopReading();
        rust.Dispose();
        rust.StopReading();
    }

    [Fact]
    public async Task EveryRequestSendsTheClientsIdentityAndCredentialHeaders()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        await using (var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default))
        {
            rust.ReadByte();
            await EventuallyAsync(() => server.Requests.Count >= 2, "the opening request and a prefetch");
        }
        Assert.All(server.Requests, request =>
        {
            string Value(string name) => request.Headers.Single(header => header.Key == name).Value;
            Assert.Equal("Bearer test-access", Value("authorization"));
            Assert.Equal("profile", Value("x-profile-id"));
            Assert.Equal("test-profile-proof", Value("x-profile-token"));
            Assert.Equal(PlaybackTestSupport.Identity.DeviceId, Value("x-silo-device-id"));
            Assert.Equal(PlaybackTestSupport.Identity.ClientName, Value("x-silo-client"));
            // Kiota's own user agent, as the client's API requests send it.
            Assert.StartsWith("kiota-dotnet/", Value("user-agent"), StringComparison.Ordinal);
        });
    }

    [Fact]
    public async Task A401MidStreamRefreshesOnceAndRetries()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        await using var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default, prefetchBlocks: 4);
        Assert.Equal(1, rust.Read(new byte[1], 0, 1));
        // The server revokes the bearer; the refresh endpoint hands out its replacement.
        server.AcceptedBearer = server.RefreshedBearer = "rotated-access";
        rust.Position = 5 << 20;
        var buffer = new byte[2 << 20];
        var count = rust.Read(buffer, 0, buffer.Length);
        Assert.True(buffer.AsSpan(0, count).SequenceEqual(Payload.AsSpan(5 << 20, count)));
        // The demand fetch and its prefetches all met the 401; one refresh served them.
        Assert.Equal(1, server.Refreshes);
        Assert.Equal("rotated-access", client.AccessToken);
        Assert.True(server.Rejections >= 1);
    }

    [Fact]
    public async Task A401AfterTheRefreshFailsTheRead()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        await using var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        server.AcceptedBearer = "nothing-the-refresh-returns";
        server.RefreshedBearer = "rotated-access";
        rust.Position = 3 << 20;
        var error = await Assert.ThrowsAsync<HttpRequestException>(() => Task.Run(() => rust.Read(new byte[100], 0, 100))
            .WaitAsync(TimeSpan.FromSeconds(10)));
        Assert.Equal(HttpStatusCode.Unauthorized, error.StatusCode);
        Assert.True(server.Refreshes >= 1);
    }

    [Fact]
    public async Task A401AtOpenRefreshesAndRetries()
    {
        using var server = new LoopbackMediaServer(Payload) { AcceptedBearer = "rotated-access", RefreshedBearer = "rotated-access" };
        using var client = Client(server);
        await using var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        Assert.Equal(Payload.Length, rust.Length);
        Assert.Equal(Payload[0], rust.ReadByte());
        Assert.Equal(1, server.Refreshes);
    }

    [Fact]
    public async Task TheHeaderCheckHandsOverATokenRefreshedAheadOfExpiry()
    {
        using var server = new LoopbackMediaServer(Payload) { RefreshedBearer = "first-refresh", RefreshExpiresIn = 60 };
        // Inside the session's two-minute refresh margin: opening refreshes once.
        using var client = Client(server, expiresIn: 60);
        await using var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        Assert.Equal(1, server.Refreshes);
        server.AcceptedBearer = server.RefreshedBearer = "second-refresh";
        await rust.CheckHeadersAsync(default);
        Assert.Equal(2, server.Refreshes);
        rust.Position = 4 << 20;
        Assert.Equal(Payload[4 << 20], rust.ReadByte());
        Assert.Equal(0, server.Rejections);
    }

    [Fact]
    public async Task ARefreshForStaleHeadersIsIgnored()
    {
        using var server = new LoopbackMediaServer(Payload) { RefreshedBearer = "first-refresh", RefreshExpiresIn = 60 };
        using var client = Client(server, expiresIn: 60);
        await using var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        server.RefreshedBearer = "second-refresh";
        await rust.CheckHeadersAsync(default);
        var refreshes = server.Refreshes;
        // Generation 0's headers were already replaced: a late callback for them must not refresh again.
        await rust.RefreshAfterRejectionAsync(0);
        Assert.Equal(refreshes, server.Refreshes);
    }

    private static (string? Attempt, long Ms)[] RequestsFor(LoopbackMediaServer server, string range) =>
        server.Requests.Where(r => r.Range == range)
            .Select(r => (r.Headers.Where(h => h.Key == "retry-attempt").Select(h => h.Value).FirstOrDefault(), r.Ms)).ToArray();

    /// <summary>
    /// Busy answers (429/503/504) are retried as Kiota's RetryHandler retries the API requests': after
    /// Retry-After, with Retry-Attempt numbered from 1. The last block, so no prefetch shares the script.
    /// </summary>
    [Fact]
    public async Task BusyAnswersAreRetriedAfterRetryAfter()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        await using var stream = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        server.ScriptedBlockReplies.Enqueue("429 Too Many Requests\r\nRetry-After: 1");
        server.ScriptedBlockReplies.Enqueue("503 Service Unavailable\r\nRetry-After: 0");
        stream.Position = 9 << 20;
        var buffer = new byte[100];
        Assert.Equal(100, await Task.Run(() => stream.Read(buffer, 0, 100)));
        Assert.True(buffer.AsSpan().SequenceEqual(Payload.AsSpan(9 << 20, 100)));
        var requests = RequestsFor(server, $"bytes={9 << 20}-{Payload.Length - 1}");
        Assert.Equal([null, "1", "2"], requests.Select(r => r.Attempt));
        // At least the second it asks for. How much later depends on the machine's load; http.rs's own test has the wait itself.
        Assert.True(requests[1].Ms - requests[0].Ms >= 900);
    }

    /// <summary>After three retries the read fails, without the stream's own demand retry.</summary>
    [Fact]
    public async Task ARequestStillBusyAfterThreeRetriesFailsTheRead()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        await using var stream = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        for (var i = 0; i < 6; i++) server.ScriptedBlockReplies.Enqueue("504 Gateway Timeout\r\nRetry-After: 0");
        stream.Position = 9 << 20;
        var error = await Assert.ThrowsAsync<HttpRequestException>(() => Task.Run(() => stream.Read(new byte[100], 0, 100)));
        Assert.Equal(HttpStatusCode.ServiceUnavailable, error.StatusCode);
        Assert.Equal([null, "1", "2", "3"], RequestsFor(server, $"bytes={9 << 20}-{Payload.Length - 1}").Select(r => r.Attempt));
    }

    [Fact]
    public async Task DisposingCutsARetryWaitShort()
    {
        using var server = new LoopbackMediaServer(Payload);
        using var client = Client(server);
        var rust = await client.Playback.OpenMedia(Plan()).OpenNativeStreamAsync(default);
        server.ScriptedBlockReplies.Enqueue("503 Service Unavailable\r\nRetry-After: 60");
        rust.Position = 9 << 20;
        var read = Task.Run(() => rust.Read(new byte[100], 0, 100));
        await Task.Delay(500);
        Assert.False(read.IsCompleted);
        rust.Dispose();
        Assert.IsType<ObjectDisposedException>(await Assert.ThrowsAnyAsync<Exception>(() => read.WaitAsync(TimeSpan.FromSeconds(5))));
    }
}
