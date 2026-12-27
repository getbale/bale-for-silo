using System.Net;
using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Settings;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>What the speed test and Reset answer; the lines are native/bale-core/src/connection_settings.rs's.</summary>
public class ConnectionSettingsTests
{
    private static readonly DateTimeOffset Now = new(2026, 11, 17, 20, 0, 0, TimeSpan.Zero);
    private static readonly ConnectionLearnedLimitV2 Limit = new(44_100, new(2026, 10, 17, 16, 21, 40, TimeSpan.Zero), null);

    [Fact]
    public void TestSpeedAnswersEachOutcome()
    {
        var measured = new ConnectionSpeedTestOutcome(new ConnectionSpeedResult(48_000, false, 30_000_000, 5_000));
        Assert.Equal(ConnectionSpeedNoticeKind.StopPlayback, ConnectionSpeedNotice.ForTest(true, measured, ConnectionSpeedReport.Accepted, Now)!.Kind);
        Assert.Equal(ConnectionSpeedNoticeKind.Failed, ConnectionSpeedNotice.ForTest(false, null, null, Now)!.Kind);
        Assert.Equal(ConnectionSpeedNoticeKind.Failed, ConnectionSpeedNotice.ForTest(false, new(null), null, Now)!.Kind);
        Assert.Null(ConnectionSpeedNotice.ForTest(false, measured, ConnectionSpeedReport.Accepted, Now));
        Assert.Equal(ConnectionSpeedNoticeKind.NotSaved, ConnectionSpeedNotice.ForTest(false, measured, ConnectionSpeedReport.Refused, Now)!.Kind);
        Assert.Equal(ConnectionSpeedNoticeKind.NotSaved, ConnectionSpeedNotice.ForTest(false, measured, ConnectionSpeedReport.TransportFailure, Now)!.Kind);

        // A 429 says when the next test may run.
        var held = ConnectionSpeedNotice.ForTest(false, new(null, TimeSpan.FromSeconds(30)), null, Now)!;
        Assert.Equal(new(ConnectionSpeedNoticeKind.TryAgain, Now.AddSeconds(30)), held);
    }

    [Fact]
    public void TheLimitsDayIsThisXboxs()
    {
        // 01:00 UTC on Oct 18 is still Oct 17 in New York.
        var limit = Limit with { ObservedAt = new(2026, 10, 18, 1, 0, 0, TimeSpan.Zero) };
        var newYork = TimeZoneInfo.CreateCustomTimeZone("test-ny", TimeSpan.FromHours(-4), "test", "test");
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
            BaleCoreConnection.WriteConnectionState(json, new() { LearnedLimit = limit }, newYork);
        var written = JsonDocument.Parse(stream.ToArray()).RootElement.GetProperty("learned_limit");
        Assert.Equal((10, 17), (written.GetProperty("observed_month").GetInt32(), written.GetProperty("observed_day").GetInt32()));
    }

    [Fact]
    public async Task ResetDropsTheLimitEvenBeforeTheNextRead()
    {
        var stub = new StubHandler().Enqueue(HttpStatusCode.NoContent, "");
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        client.Playback.Speed.Update(null, new() { LearnedLimit = Limit, AutoBudgetKbps = 35_280 });
        Assert.True(await client.Playback.ResetLearnedLimitAsync(CancellationToken.None));
        Assert.Equal(HttpMethod.Delete, stub.Requests[0].Method);
        Assert.Equal("/api/v2/playback/connection/learned-limit", stub.Requests[0].RequestUri!.AbsolutePath);
        Assert.Null(client.Playback.Speed.Connection!.LearnedLimit);
        Assert.Equal(35_280, client.Playback.Speed.Connection.AutoBudgetKbps);
    }

    [Fact]
    public async Task AFailedResetKeepsTheLimit()
    {
        var stub = new StubHandler().Enqueue(HttpStatusCode.InternalServerError, """{"detail":"No"}""");
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        client.Playback.Speed.Update(null, new() { LearnedLimit = Limit });
        Assert.False(await client.Playback.ResetLearnedLimitAsync(CancellationToken.None));
        Assert.Equal(Limit, client.Playback.Speed.Connection!.LearnedLimit);
    }
}
