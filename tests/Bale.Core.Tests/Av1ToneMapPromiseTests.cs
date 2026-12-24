using Bale.Core.Api.Models;
using Bale.Core.Playback;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// rav1g's display pass tone-maps AV1 HDR on the console (the rav1g route, every build since 2026-11-26), so the
/// original-file range promise covers AV1 only when the app says so (a usable rav1g.dll); HEVC/VP9 keep their
/// hardware-decode rule and AV1 Dolby Vision is never promised.
/// </summary>
public sealed class Av1ToneMapPromiseTests
{
    private static FileVersion Av1(int? dvProfile = null) => new()
    {
        FileId = "file", CodecVideo = "av1", Container = "mkv",
        VideoTracks = [new() { Codec = "av1", Profile = "main", BitDepth = 10, PixelFormat = "yuv420p10le",
            ColorTransfer = "smpte2084", ColorPrimaries = "bt2020", ColorSpace = "bt2020nc",
            Width = 3840, Height = 2024, FrameRate = "23.976", DvProfile = dvProfile,
            DvConfigPresent = dvProfile is not null, DvBlPresent = dvProfile is not null }],
    };

    private static DeviceCapabilities Device(bool av1Mapping) => ConsoleEvidence.Default with
    {
        DisplayHdrEvidence = "exact",
        OriginalDynamicRangeMappingSupported = true,
        VideoDecode = ConsoleEvidence.BuildVideoDecode(rav1g: true),
        Av1DynamicRangeMappingSupported = av1Mapping,
    };

    [Fact]
    public void Av1HdrIsPromisedOnlyWhenTheAppMapsAv1()
    {
        Assert.False(ManagesDynamicRange(Av1(), Device(false)));
        Assert.True(ManagesDynamicRange(Av1(), Device(true)));
    }

    [Fact]
    public void Av1NeedsTheGeneralMappingSwitchAndAnSdrDisplay()
    {
        Assert.False(ManagesDynamicRange(Av1(), Device(true) with { OriginalDynamicRangeMappingSupported = false }));
        Assert.False(ManagesDynamicRange(Av1(), Device(true) with { DisplayHdrEvidence = "unknown" }));
    }

    [Fact]
    public void Av1DolbyVisionIsNeverPromised()
        => Assert.False(ManagesDynamicRange(Av1(dvProfile: 10), Device(true)));

    [Fact]
    public void Av1AboveTheDecodeClaimIsNotPromised()
    {
        var device = Device(true) with { VideoDecode = ConsoleEvidence.BuildVideoDecode() };
        Assert.False(ManagesDynamicRange(Av1(), device));
    }
}
