using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

[Collection("Player seek")]
public sealed class ConsoleToneMapTests
{
    private static DeviceCapabilities Device => ConsoleEvidence.Default with
    {
        DisplayHdrEvidence = "exact", OriginalDynamicRangeMappingSupported = true,
        VideoCodecs = ["h264", "hevc", "vp9", "av1"],
        VideoDecode = [.. ConsoleEvidence.Default.VideoDecode, new("vp9", "hardware", [], [], [8, 10], 3840, 2160, 60, null, true)],
    };

    private static FileVersion Version(string codec = "hevc", long? depth = 10, string? transfer = "smpte2084") => new()
    {
        FileId = "file", CodecVideo = codec, Container = "mp4",
        VideoTracks = [new() { Codec = codec, BitDepth = depth, ColorTransfer = transfer,
            ColorPrimaries = "bt2020", ColorSpace = "bt2020nc", Width = 1920, Height = 1080, FrameRate = "24" }],
    };

    private static ItemDetail Detail(params FileVersion[] versions) =>
        TitleTestSupport.Title(new() { ContentId = "item", Type = "movie", Versions = [.. versions], UserData = new() { LastFileId = "other" } });

    private static PlaybackStartRequestV3 Start(FileVersion version, DeviceCapabilities? device = null) =>
        PlaybackStartBuilder.Build(Detail(version), PlaybackSelection.Auto, "profile", "attempt", 25,
            device ?? Device, PlaybackTestSupport.Identity);

    private static bool Claimed(PlaybackStartRequestV3 start) => start.ClientPlaybackContext.Deliveries["original_http"]
        .ValidatedClaims.Contains(PlaybackProtocol.ClientManagedDynamicRangeClaim);

    [Theory]
    [InlineData("hevc", 10, "smpte2084", true)]
    [InlineData("h265", 10, "smpte2084", true)]
    [InlineData("hevc", 10, "arib-std-b67", true)]
    [InlineData("vp9", 10, "smpte2084", true)]
    [InlineData("vp9", 10, "arib-std-b67", true)]
    [InlineData("av1", 10, "smpte2084", false)]
    [InlineData("av1", 10, "arib-std-b67", false)]
    [InlineData("h264", 10, "smpte2084", false)]
    [InlineData("hevc", 8, "smpte2084", false)]
    [InlineData("hevc", 12, "smpte2084", false)]
    [InlineData("hevc", null, "smpte2084", false)]
    [InlineData("hevc", 10, null, false)]
    [InlineData("hevc", 10, "unknown", false)]
    [InlineData("hevc", 10, "bt709", false)]
    [InlineData("hevc", 10, "bt2020-10", false)]
    public void ClaimRequiresAnEligibleCodecDepthAndTransfer(string codec, int? depth, string? transfer, bool expected)
        => Assert.Equal(expected, Claimed(Start(Version(codec, depth, transfer))));

    [Fact]
    public void Hdr10PlusUsesPqAndDoesNotClaimNativeHdrSupport()
    {
        var version = Version();
        version.VideoTracks![0].Hdr10Plus = true;
        version.VideoTracks[0].VideoRangeType = "HDR10+";
        var start = Start(version);
        Assert.True(Claimed(start));
        Assert.False(start.ClientCapabilities.Hdr);
        Assert.False(start.ClientCapabilities.HdrDetails.Hdr10);
        Assert.False(start.ClientPlaybackContext.Output.HdrDetails.Hlg);
        Assert.False(start.AllowAlternateVersions);
        Assert.All(start.ClientPlaybackContext.Deliveries.Where(pair => pair.Key != "original_http"),
            pair => Assert.DoesNotContain(PlaybackProtocol.ClientManagedDynamicRangeClaim, pair.Value.ValidatedClaims));
        using var body = JsonDocument.Parse(JsonSerializer.Serialize(start, PlaybackJson.Default.PlaybackStartRequestV3));
        Assert.False(body.RootElement.GetProperty("allow_alternate_versions").GetBoolean());
        Assert.Contains(PlaybackProtocol.ClientManagedDynamicRangeClaim,
            body.RootElement.GetProperty("client_playback_context").GetProperty("deliveries").GetProperty("original_http")
                .GetProperty("validated_claims").EnumerateArray().Select(claim => claim.GetString()));
    }

    [Theory]
    [InlineData("smpte2084", "bt2020", "bt2020nc", true)]
    [InlineData("smpte2084", "bt709", "bt709", true)]
    [InlineData("arib-std-b67", "bt2020", "bt2020nc", true)]
    [InlineData("arib-std-b67", "bt709", "bt709", false)]
    [InlineData("smpte2084", null, "bt2020nc", false)]
    [InlineData("smpte2084", "bt2020", null, false)]
    [InlineData("smpte2084", "bt2020", "bt709", false)]
    public void ColourFactsMustMatchTheStage(string transfer, string? primaries, string? matrix, bool expected)
    {
        var version = Version(transfer: transfer);
        version.VideoTracks![0].ColorPrimaries = primaries;
        version.VideoTracks[0].ColorSpace = matrix;
        Assert.Equal(expected, Claimed(Start(version)));
    }

    [Theory]
    [InlineData(5, 0, "smpte2084", true, false)]
    [InlineData(8, 1, "smpte2084", true, true)]
    [InlineData(8, 4, "arib-std-b67", true, true)]
    [InlineData(8, 2, "bt709", true, false)]
    [InlineData(8, 0, "smpte2084", true, false)]
    [InlineData(8, null, "smpte2084", true, false)]
    [InlineData(8, 4, "smpte2084", true, false)]
    [InlineData(8, 1, "arib-std-b67", true, false)]
    [InlineData(8, 1, "smpte2084", false, false)]
    [InlineData(7, 1, "smpte2084", true, true)]
    [InlineData(7, 0, "smpte2084", true, true)]
    [InlineData(7, null, "smpte2084", true, true)]
    [InlineData(7, 4, "arib-std-b67", true, false)]
    [InlineData(7, 1, "smpte2084", false, false)]
    [InlineData(9, 1, "smpte2084", true, false)]
    [InlineData(null, 1, "smpte2084", true, false)]
    public void DolbyVisionRequiresACompatibleBaseLayer(int? profile, int? compatibility, string transfer, bool baseLayer, bool expected)
    {
        var version = Version(transfer: transfer);
        var track = version.VideoTracks![0];
        track.DolbyVision = "Dolby Vision";
        track.DvConfigPresent = true;
        track.DvBlCompatIdPresent = true;
        track.DvProfile = profile;
        track.DvBlCompatId = compatibility;
        track.DvBlPresent = baseLayer;
        Assert.Equal(expected, Claimed(Start(version)));
        track.Codec = "vp9";
        Assert.False(Claimed(Start(version)));
    }

    [Fact]
    public void MissingInventoryAndInsufficientHardwareEvidenceFailClosed()
    {
        var version = Version();
        version.VideoTracks = null;
        Assert.False(Claimed(Start(version)));
        version.VideoTracks = [];
        Assert.False(Claimed(Start(version)));
        version.VideoTracks = [.. Version().VideoTracks!, .. Version().VideoTracks!];
        Assert.False(Claimed(Start(version)));
        Assert.False(Claimed(Start(Version(), Device with { VideoDecode = [] })));
        Assert.False(Claimed(Start(Version(), Device with { VideoDecode = [Device.VideoDecode[0]] })));
        version = Version();
        version.VideoTracks![0].Width = 7680;
        Assert.False(Claimed(Start(version)));
        Assert.False(Claimed(PlaybackStartBuilder.Build("file", "profile", "attempt", null,
            PlaybackSelection.Auto, Device, PlaybackTestSupport.Identity)));
    }

    [Fact]
    public void ClaimsFollowTheResolvedVersionIncludingExplicitPicks()
    {
        var hdr = Version();
        var av1 = Version("av1");
        av1.FileId = "other";
        var detail = Detail(hdr, av1);
        PlaybackStartRequestV3 Build(PlaybackSelection selection) => PlaybackStartBuilder.Build(detail,
            selection, "profile", "attempt", null, Device, PlaybackTestSupport.Identity);
        // The last-played file names only the edition; Auto resolves to the HDR file (server order).
        Assert.True(Claimed(Build(PlaybackSelection.Auto)));
        Assert.True(Claimed(Build(new("file"))));
        Assert.False(Claimed(Build(new("other"))));
    }

    [Theory]
    [InlineData("yuv420p10le", true)]
    [InlineData("p010le", true)]
    [InlineData("yuv422p10le", false)]
    [InlineData("yuv444p10le", false)]
    public void KnownPixelFormatsMustFitP010HardwareDecoding(string format, bool expected)
    {
        var version = Version();
        version.VideoTracks![0].PixelFormat = format;
        Assert.Equal(expected, Claimed(Start(version)));
    }

    [Fact]
    public void DolbyVisionPresenceFactsCannotBeMissingOrContradictory()
    {
        var version = Version();
        var track = version.VideoTracks![0];
        track.DvProfile = 8;
        track.DvBlCompatId = 1;
        track.DvBlPresent = true;
        track.DvConfigPresent = true;
        track.DvBlCompatIdPresent = true;
        Assert.True(Claimed(Start(version)));
        track.DvConfigPresent = null;
        Assert.False(Claimed(Start(version)));
        track.DvConfigPresent = true;
        track.DvBlCompatIdPresent = null;
        Assert.False(Claimed(Start(version)));
        track.DvBlCompatIdPresent = true;
        track.DvElPresent = true;
        Assert.False(Claimed(Start(version)));
        // Both profile 7 MEL and FEL discard enhancement pixels and use the HDR10 base.
        track.DvProfile = 7;
        foreach (var enhancement in new[] { "mel", "fel" })
        {
            track.DvEnhancementLayer = enhancement;
            Assert.True(Claimed(Start(version)));
        }
    }
}
