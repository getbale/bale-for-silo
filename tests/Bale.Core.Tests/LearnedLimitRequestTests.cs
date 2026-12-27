using System.Net;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Playback;
using Bale.Core.Settings;
using static Bale.Core.Tests.PlaybackTestSupport;
using static Bale.Core.Tests.SettingsTestSupport;

namespace Bale.Core.Tests;

/// <summary><c>learned_limit</c> on starts and replans (apple-protocol-parity.md, "Request fields").</summary>
public class LearnedLimitRequestTests
{
    private const string SpeedCapabilities = """
        {"installation_id":"installation","state":"available","allowed":true,"protocol_versions":[3],
         "features":["sequenced_progress_v1","buffering_quality_v1","connection_speed_v1"],"deliveries":["original_http","hls"],"revision":"1",
         "bandwidth_probe_url":"/api/v2/playback/bandwidth-probe","bandwidth_probe_max_age_seconds":604800}
        """;

    private static readonly PlaybackPlan Plan = new()
    {
        PlanId = "plan-0123456789", PlanAttemptKey = "v3:0123456789abcdef", Delivery = "original_http",
    };

    private static JsonElement Body(StubHandler stub, int index) => JsonDocument.Parse(stub.RequestBodies[index]!).RootElement;

    private static string? LearnedLimit(JsonElement body) =>
        body.TryGetProperty("learned_limit", out var value) ? value.GetString() : null;

    [Fact]
    public void OnlyNeverIgnoresAndOnlyWithTheFeature()
    {
        static string? Sent(string[] features, string mode, string? asked = null) => PlaybackReplan.Sent(
            PlaybackReplan.ForSeek(Start(), Plan, "plan-attempt", [], 1, 30) with { ClientFeatures = features, LearnedLimit = asked }, mode: mode).LearnedLimit;
        string[] with = ["playback_plan_v3", ConnectionSpeed.BufferingQualityFeature];
        Assert.Equal("ignore", Sent(with, "never"));
        Assert.Null(Sent(with, "ask"));
        Assert.Null(Sent(with, "always"));
        // An explicit choice (Restore quality's clear) wins over the mode.
        Assert.Equal("clear", Sent(with, "never", "clear"));
        // The server refuses the field without buffering_quality_v1.
        Assert.Null(Sent(["playback_plan_v3"], "never"));
        Assert.Null(Sent(["playback_plan_v3"], "always", "clear"));
    }

    [Theory]
    [InlineData(BufferingQualityMode.Never, "ignore")]
    [InlineData(BufferingQualityMode.Ask, null)]
    [InlineData(BufferingQualityMode.Always, null)]
    public async Task StartsAndReplansCarryTheModesLearnedLimit(BufferingQualityMode mode, string? expected)
    {
        var stub = new StubHandler().Enqueue(SpeedCapabilities).Enqueue(HttpStatusCode.Created, Decision).Enqueue(Decision).Enqueue(Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        PlayWith(client, mode);
        var start = Start();

        await client.Playback.StartAsync(start, new Installation());
        await client.Playback.ReplanAsync("session", PlaybackReplan.ForTrackChange(start, Plan, "plan-attempt", [], 1, 30, 1, null),
            new Installation());
        await client.Playback.ReplanAsync("session", PlaybackReplan.ForSeek(start, Plan, "plan-attempt", [], 2, 30), new Installation());

        Assert.Equal(expected, LearnedLimit(Body(stub, 1)));
        Assert.Equal(expected, LearnedLimit(Body(stub, 2)));
        Assert.Equal(expected, LearnedLimit(Body(stub, 3)));
    }

    [Fact]
    public async Task AStartWithoutBufferingQualitySendsNoLearnedLimit()
    {
        // A metered link (or a server without the feature) leaves buffering_quality_v1 out, so the field must go too.
        var stub = new StubHandler().Enqueue(SpeedCapabilities).Enqueue(HttpStatusCode.Created, Decision).Enqueue(Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        client.Playback.Speed.Metered = true;
        PlayWith(client, BufferingQualityMode.Never);
        var start = Start();

        await client.Playback.StartAsync(start, new Installation());
        await client.Playback.ReplanAsync("session", PlaybackReplan.ForSeek(start, Plan, "plan-attempt", [], 1, 30), new Installation());

        Assert.Null(LearnedLimit(Body(stub, 1)));
        Assert.Null(LearnedLimit(Body(stub, 2)));
    }

    [Fact]
    public async Task AnExplicitClearRidesOnTheReplan()
    {
        var stub = new StubHandler().Enqueue(SpeedCapabilities).Enqueue(HttpStatusCode.Created, Decision).Enqueue(Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        PlayWith(client, BufferingQualityMode.Always);
        var start = Start();
        await client.Playback.StartAsync(start, new Installation());

        var restore = PlaybackReplan.ForSeek(start, Plan, "plan-attempt", [], 1, 30) with { LearnedLimit = PlaybackProtocol.LearnedLimitClear };
        await client.Playback.ReplanAsync("session", restore, new Installation());

        Assert.Equal("clear", LearnedLimit(Body(stub, 2)));
    }
}
