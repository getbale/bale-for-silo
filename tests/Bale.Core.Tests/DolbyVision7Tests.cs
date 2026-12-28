using System.Net;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using static Bale.Core.Tests.PlaybackTestSupport;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

public sealed class DolbyVision7Tests
{
    private static FileVersion Version(bool dualTrack = false) => new()
    {
        FileId = "file", CodecVideo = "hevc", Container = "mp4",
        VideoTracks = [new() { Codec = "hevc", DvProfile = 7, DvConfigPresent = true, DvBlPresent = true,
            DvElPresent = true, DvRpuPresent = true, BitDepth = 10, PixelFormat = "yuv420p10le",
            ColorTransfer = "smpte2084", ColorPrimaries = "bt2020", ColorSpace = "bt2020nc",
            Width = 1920, Height = 1080, FrameRate = "24" },
            .. dualTrack ? new VideoTrack[] { new() { Codec = "hevc", Width = 960, Height = 540 } } : []],
    };

    private static PlaybackStartRequestV3 SdrStart(bool dualTrack = false)
    {
        var detail = Title(new() { ContentId = "item", Type = "movie", Versions = [Version(dualTrack)] });
        return PlaybackStartBuilder.Build(detail, PlaybackSelection.Auto, "profile", "attempt", 40,
            ConsoleEvidence.Default with { DisplayHdrEvidence = "exact", OriginalDynamicRangeMappingSupported = true }, Identity);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task StartJsonDeclaresTheExactClientRecipeOnOriginalOnly(bool hdr)
    {
        var stub = new StubHandler().Enqueue(Capabilities).Enqueue(HttpStatusCode.Created, Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        var device = ConsoleEvidence.Default with { Hdr = new() { Hdr10 = hdr }, ProgressiveSupported = true };
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", 0, PlaybackSelection.Auto, device, Identity);
        await client.Playback.StartAsync(start, new Installation());
        using var json = JsonDocument.Parse(stub.RequestBodies[1]!);
        var body = json.RootElement;
        Assert.Single(body.GetProperty("client_features").EnumerateArray(), value => value.GetString() == "client_video_transformations_v1");
        var deliveries = body.GetProperty("client_playback_context").GetProperty("deliveries");
        var recipe = Assert.Single(deliveries.GetProperty("original_http").GetProperty("transformations").EnumerateArray());
        Assert.Equal(new[] { "executor", "name", "recipe_version", "validated_claims" }, recipe.EnumerateObject().Select(p => p.Name).Order());
        Assert.Equal("client_dv7_to_hdr10", recipe.GetProperty("name").GetString());
        Assert.Equal("client", recipe.GetProperty("executor").GetString());
        Assert.Equal("1", recipe.GetProperty("recipe_version").GetString());
        Assert.Equal(new[] { "dolby_vision_metadata_removed", "hdr10_base_layer_preserved", "enhancement_layer_discarded" },
            recipe.GetProperty("validated_claims").EnumerateArray().Select(value => value.GetString()));
        foreach (var delivery in new[] { "progressive", "hls" })
            Assert.Empty(deliveries.GetProperty(delivery).GetProperty("transformations").EnumerateArray());
        Assert.DoesNotContain("client_dv7_to_dv81", stub.RequestBodies[1]);
        Assert.Empty(start.ClientCapabilities.HdrDetails.DolbyVisionProfiles);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void SingleAndDualTrackDv7AreEligibleForSdrToneMapping(bool dualTrack)
    {
        var start = SdrStart(dualTrack);
        Assert.Contains(PlaybackProtocol.ClientManagedDynamicRangeClaim, start.ClientPlaybackContext.Deliveries["original_http"].ValidatedClaims);
        Assert.False(start.AllowAlternateVersions);
        var version = Version(dualTrack);
        var device = ConsoleEvidence.Default with { DisplayHdrEvidence = "exact", OriginalDynamicRangeMappingSupported = true };
        version.VideoTracks![0].DvProfile = 5;
        Assert.False(ManagesDynamicRange(version, device));
        version.VideoTracks[0].DvProfile = 7;
        version.VideoTracks[0].ColorPrimaries = "bt709";
        version.VideoTracks[0].ColorSpace = "bt709";
        Assert.False(ManagesDynamicRange(version, device)); // DV7 BL must be PQ BT.2020.
    }
}
