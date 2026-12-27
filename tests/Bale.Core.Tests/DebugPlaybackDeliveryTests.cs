using System.Net;
using System.Text.Json;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

public class DebugPlaybackDeliveryTests
{
    [Fact]
    public void SwitchDefaultsToAutoAndRejectsInvalidValuesWithoutChangingIt()
    {
        var previous = DebugPlaybackDelivery.Mode;
        try
        {
            Assert.Equal("auto", previous);
            Assert.True(DebugPlaybackDelivery.TrySet("hls"));
            Assert.Equal("hls", DebugPlaybackDelivery.Mode);
            foreach (var invalid in new string?[] { null, "", "HLS", "off", "hls ", " hls", "hls&mode=auto" })
            {
                Assert.False(DebugPlaybackDelivery.TrySet(invalid));
                Assert.Equal("hls", DebugPlaybackDelivery.Mode);
            }
            Assert.True(DebugPlaybackDelivery.TrySet("auto"));
            Assert.Equal("auto", DebugPlaybackDelivery.Mode);
        }
        finally { DebugPlaybackDelivery.TrySet(previous); }
    }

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
        Assert.True(DebugPlaybackDelivery.TrySet("hls-h264"));
        DebugPlaybackDelivery.TrySet("auto");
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
    [InlineData("original_http", "auto", false)]
    [InlineData("server_remux_progressive", "auto", true)]
    [InlineData("server_remux_hls", "hls", false)]
    [InlineData("server_transcode_hls", "hls", true)]
    public async Task ExplicitStartOverIsZeroOnTheWireBeforeEveryDelivery(string delivery, string mode, bool suppressRewind)
    {
        var response = Decision.TrimEnd()[..^1] + ",\"playback_plan\":{\"delivery\":\"" + delivery + "\"}}";
        var stub = new StubHandler().Enqueue(Capabilities).Enqueue(HttpStatusCode.Created, response);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        var position = PlaybackStartPosition.ForStartRequest(0, 1560, suppressRewind ? 0 : PlaybackStartPosition.DefaultResumeRewindSeconds);
        var start = PlaybackStartBuilder.Forced(mode, Start(new(AudioIndex: 1), position));
        var decision = await client.Playback.StartAsync(start, new Installation());
        Assert.Equal(delivery, decision.PlaybackPlan!.Delivery);
        using var json = JsonDocument.Parse(stub.RequestBodies[1]!);
        var body = json.RootElement;
        Assert.Equal(0, body.GetProperty("start_position").GetDouble());
        Assert.Equal(1, body.GetProperty("audio_track_index").GetInt32());
        Assert.Equal(mode == "auto", body.GetProperty("client_playback_context").GetProperty("deliveries")
            .GetProperty("original_http").GetProperty("enabled").GetBoolean());
    }

    [Fact]
    public void SwitchAndEveryPlayerReferenceAreCompiledOutWithoutDebugServer()
    {
        var source = Read("DebugPlaybackDelivery.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER\n", source);
        Assert.EndsWith("#endif\n", source);
        Assert.DoesNotContain("Settings", source);
        Assert.DoesNotContain("Storage", source);
        var player = Read("PlayerPage.cs.txt");
        foreach (var marker in new[]
        {
            "public string DeliveryMode { get; } = DebugPlaybackDelivery.Mode;",
            "start = start with { Delivery = attempt.DeliveryMode };",
            "Log.Info(\"player: delivery forced=\" + attempt.DeliveryMode)",
        })
        {
            var index = player.IndexOf(marker, StringComparison.Ordinal);
            Assert.True(index >= 0);
            Assert.True(player.LastIndexOf("#if DEBUG_SERVER", index, StringComparison.Ordinal)
                > player.LastIndexOf("#endif", index, StringComparison.Ordinal));
        }
        Assert.Contains("await client.Playback.StartAsync(start, services.Installation, headStart, ct);", player);
        var server = Read("DebugServer.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", server);
        Assert.Contains("case (\"GET\", \"/delivery\"):", server);
        Assert.Contains("case (\"POST\", \"/delivery\"):", server);
        Assert.Contains("query.Count != 1 || !DebugPlaybackDelivery.TrySet(deliveryMode)", server);
        var duplicateGuard = server.Split('\n').Single(line => line.Contains("duplicateQueryKeys && path is", StringComparison.Ordinal));
        Assert.Contains("\"/delivery\"", duplicateGuard);
        var script = Read("bale-debug.sh");
        Assert.Contains("scripts/bale-debug.sh delivery [hls|hls-h264|progressive|auto]", script);
        Assert.Contains("\"$BASE/delivery\" --data-urlencode \"mode=$2\"", script);
        // The shipping configuration removes DEBUG_SERVER, even though CI's development MSIX
        // uses Configuration=Release with BaleDebugServer=true like the other diagnostic switches.
        Assert.Contains("<DefineConstants Condition=\"'$(BaleDebugServer)' == 'true'\">$(DefineConstants);DEBUG_SERVER</DefineConstants>",
            Read("Bale.Xbox.csproj.txt"));
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
