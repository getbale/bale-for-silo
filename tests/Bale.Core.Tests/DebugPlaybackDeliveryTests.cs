using System.Net;
using System.Text.Json;
using Bale.Core.Playback;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>What the debug server's <c>delivery</c> makes of a start (native/bale-core/src/player_session/delivery_choice.rs).</summary>
public class DebugPlaybackDeliveryTests
{
    [Fact]
    public void HlsDisablesOnlyOtherDeliveriesAndAutoLeavesTheRequestUntouched()
    {
        var start = Start(new(AudioIndex: 1), 0);
        // Progressive is disabled today, but must not become an escape from a forced HLS attempt.
        start = start with
        {
            ClientPlaybackContext = start.ClientPlaybackContext with
            {
                Deliveries = start.ClientPlaybackContext.Deliveries.ToDictionary(pair => pair.Key, pair => pair.Key == "progressive"
                    ? pair.Value with { Enabled = true, SupportedOnDevice = true } : pair.Value),
            },
        };
        var forced = PlaybackStartBuilder.Forced("hls", start);
        PlaybackProbe.AssertSame(start, forced with { ClientPlaybackContext = start.ClientPlaybackContext });
        PlaybackProbe.AssertSame(start.ClientPlaybackContext, forced.ClientPlaybackContext with { Deliveries = start.ClientPlaybackContext.Deliveries });
        foreach (var pair in start.ClientPlaybackContext.Deliveries)
        {
            var actual = forced.ClientPlaybackContext.Deliveries[pair.Key];
            if (pair.Key == "hls") PlaybackProbe.AssertSame(pair.Value, actual);
            else PlaybackProbe.AssertSame(pair.Value with { Enabled = false, SupportedOnDevice = false }, actual);
        }
        Assert.True(start.ClientPlaybackContext.Deliveries["original_http"].Enabled);
        Assert.True(start.ClientPlaybackContext.Deliveries["progressive"].Enabled);
        PlaybackProbe.AssertSame(start, PlaybackStartBuilder.Forced("auto", start));
        // Recovery/reanchor reuse the captured context even after the in-memory switch is reset.
        Assert.False(forced.ClientPlaybackContext.Deliveries["original_http"].Enabled);
    }

    [Fact]
    public void HlsH264IsHlsWithoutAnyHevcClaim()
    {
        var start = Start(new(AudioIndex: 1), 0);
        Assert.Contains("hevc", start.ClientCapabilities.CodecsVideo);
        Assert.Contains(start.ClientCapabilities.VideoDecode, decode => decode.Codec == "hevc");
        var hls = PlaybackStartBuilder.Forced("hls", start);
        var forced = PlaybackStartBuilder.Forced("hls-h264", start);
        Assert.DoesNotContain("hevc", forced.ClientCapabilities.CodecsVideo);
        Assert.DoesNotContain("hevc", forced.ClientCapabilities.CodecsVideoHardware);
        Assert.DoesNotContain(forced.ClientCapabilities.VideoDecode, decode => decode.Codec == "hevc");
        Assert.Equal(start.ClientCapabilities.VideoDecode.Count(decode => decode.Codec != "hevc"), forced.ClientCapabilities.VideoDecode.Count);
        foreach (var (key, delivery) in forced.ClientPlaybackContext.Deliveries)
        {
            Assert.DoesNotContain("hevc", delivery.VideoCodecs);
            Assert.Equal(hls.ClientPlaybackContext.Deliveries[key].Enabled, delivery.Enabled);
        }
    }

    [Theory]
    [InlineData("original_http", "auto")]
    [InlineData("server_remux_progressive", "auto")]
    [InlineData("server_remux_hls", "hls")]
    [InlineData("server_transcode_hls", "hls")]
    public async Task ExplicitStartOverIsZeroOnTheWireBeforeEveryDelivery(string delivery, string mode)
    {
        var response = Decision.TrimEnd()[..^1] + ",\"playback_plan\":{\"delivery\":\"" + delivery + "\"}}";
        var stub = new StubHandler().Enqueue(Capabilities).Enqueue(HttpStatusCode.Created, response);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        var start = PlaybackStartBuilder.Forced(mode, Start(new(AudioIndex: 1), 0));
        var decision = await client.Playback.StartAsync(start, new Installation());
        Assert.Equal(delivery, decision.PlaybackPlan!.Delivery);
        using var json = JsonDocument.Parse(stub.RequestBodies[1]!);
        var body = json.RootElement;
        Assert.Equal(0, body.GetProperty("start_position").GetDouble());
        Assert.Equal(1, body.GetProperty("audio_track_index").GetInt32());
        Assert.Equal(mode == "auto", body.GetProperty("client_playback_context").GetProperty("deliveries")
            .GetProperty("original_http").GetProperty("enabled").GetBoolean());
    }
}
