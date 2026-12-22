using System.Collections.Concurrent;
using System.Diagnostics;
using Bale.Core.Api.Models;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>PlaybackClient.RunSpeedTestAsync against a loopback server; the arithmetic is in ConnectionSpeedMeterTests.</summary>
public sealed class SpeedTestDownloadTests
{
    private const string Path = "/api/v2/playback/bandwidth-probe";
    private static readonly byte[] Probe = new byte[ConnectionSpeedMeter.QuickBytes];

    private static SiloClient Client(LoopbackMediaServer server)
    {
        var client = new SiloClient(server.Uri, PlaybackTestSupport.Identity);
        client.SignIn(new TokenPair { AccessToken = "test-access", RefreshToken = "test-refresh", ExpiresIn = 3600,
                User = new Account { Id = "account" } },
            profileId: "profile", profileToken: "test-profile-proof");
        return client;
    }

    private static Task<ConnectionSpeedTestOutcome> RunAsync(SiloClient client, LoopbackMediaServer server, CancellationToken ct = default) =>
        client.Playback.RunSpeedTestAsync(new(new Uri(server.Uri, Path + "?token=a"), null, true, TimeSpan.FromDays(7)),
            ConnectionSpeedTestMode.Quick, ct);

    [Fact]
    public async Task ARefusedTokenIsRenewedAndTheProbeMeasured()
    {
        using var server = new LoopbackMediaServer([]) { AcceptedBearer = "refreshed-access" };
        server.Files[Path] = () => Probe;
        using var client = Client(server);
        var outcome = await RunAsync(client, server);
        Assert.NotNull(outcome.Result);
        Assert.InRange(outcome.Result.Kbps, 10_000, ConnectionSpeedMeter.MaxKbps);
        Assert.NotEmpty(outcome.WindowKbps);
        Assert.Null(outcome.RetryAfter);
        Assert.Equal(1, server.Refreshes);
        Assert.Equal(1, server.Rejections);
        Assert.Equal(Path + "?token=a&size=100000000", Assert.Single(server.FileRequests));
        var sent = server.Requests.Last().Headers.ToDictionary(pair => pair.Key, pair => pair.Value);
        Assert.Equal("Bearer refreshed-access", sent["authorization"]);
        Assert.Equal("test-profile-proof", sent["x-profile-token"]);
        Assert.Equal("identity", sent["accept-encoding"]);
        Assert.Equal("no-store, no-cache", sent["cache-control"]);
    }

    [Theory]
    [InlineData("429 Too Many Requests\r\nRetry-After: 7", 7)]
    [InlineData("429 Too Many Requests\r\nRetry-After: 0", 1)]
    [InlineData("429 Too Many Requests", 30)]
    [InlineData("503 Service Unavailable\r\nRetry-After: 7", null)]
    [InlineData("404 Not Found", null)]
    public async Task ARefusalMeasuresNothingAndA429HoldsTheNextTest(string reply, int? heldSeconds)
    {
        using var server = new LoopbackMediaServer([]);
        server.FileReplies[Path] = new ConcurrentQueue<string>([reply]);
        using var client = Client(server);
        var clock = Stopwatch.StartNew();
        var outcome = await RunAsync(client, server);
        Assert.Null(outcome.Result);
        Assert.Equal(heldSeconds, (int?)outcome.RetryAfter?.TotalSeconds);
        Assert.Single(server.Requests);
        Assert.InRange(clock.Elapsed, TimeSpan.Zero, TimeSpan.FromSeconds(5));
    }

    [Fact]
    public async Task ACancelledTestEndsAtOnce()
    {
        using var server = new LoopbackMediaServer([]);
        server.StallFiles.Add(Path);
        using var client = Client(server);
        using var cancel = new CancellationTokenSource(TimeSpan.FromMilliseconds(300));
        var clock = Stopwatch.StartNew();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => RunAsync(client, server, cancel.Token));
        Assert.InRange(clock.Elapsed, TimeSpan.Zero, TimeSpan.FromSeconds(5));
    }
}
