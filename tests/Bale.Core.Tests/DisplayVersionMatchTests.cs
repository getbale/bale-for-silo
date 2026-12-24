using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// Display resolution matching for Auto (docs/player-plan.md) with what the console claims to play; the rules themselves are
/// native/bale-core/src/formatting/tests/display_match.rs. Every case passes its match; none sets DisplayVersionMatch.Current,
/// which other test classes read in parallel.
/// </summary>
public class DisplayVersionMatchTests
{
    [Fact]
    public void TheBaselineClaimsWorkAsTheClaimList()
    {
        // The claims a console sends when its decoder probe fails; probed claims are covered in
        // HardwareDecodeClaimsTests.
        var claims = ConsoleEvidence.Default.VideoDecode;
        var hevc = new[] { Version("4k", "hevc", 3840, 2160, bitDepth: 10), Version("1080", "hevc", 1920, 1080, bitDepth: 10) };
        // The baseline stops at 1080p, so even a 4K display plays the 1080p file as it is
        // rather than a transcoded 4K one; a title with only a 4K file still gets that file.
        Assert.Equal("1080", AutosFile(hevc, new(1080, claims)));
        Assert.Equal("1080", AutosFile(hevc, new(2160, claims)));
        Assert.Equal("4k", AutosFile(hevc[..1], new(2160, claims)));

        var av1 = new[]
        {
            Version("av1-60", "av1", 1920, 1080, bitDepth: 10, bitrate: 5, frameRate: "60000/1001", profile: "Main"),
            Version("h264", "h264", 1920, 1080, bitDepth: 8, bitrate: 1, profile: "High"),
            Version("av1-high", "av1", 1920, 1080, bitDepth: 10, bitrate: 9, profile: "High"),
        };
        Assert.Equal("av1-60", AutosFile(av1, new(1080, claims)));
        // Without software video (Xbox One), AV1 loses to a version the system decoders take.
        var hardware = SoftwareDecodePolicy.WithoutSoftwareVideo(ConsoleEvidence.Default).VideoDecode;
        Assert.Equal("h264", AutosFile(av1, new(1080, hardware)));
        // rav1g's AV1 entry (owner, 2026-11-26): up to 2160p60 at the 40 Mbps soft ceiling, so a 4K display counts 4K AV1
        // versions at or under 40 Mbps; a faster one is passed over like any version the claims don't admit.
        var rav1g = ConsoleEvidence.BuildVideoDecode(rav1g: true);
        var av14K = new[]
        {
            Version("4k60-50m", "av1", 3840, 2160, bitDepth: 10, bitrate: 50_000, frameRate: "60", profile: "Main"),
            Version("4k60", "av1", 3840, 2160, bitDepth: 10, bitrate: 30_000, frameRate: "60", profile: "Main"),
            Version("4k24", "av1", 3840, 2160, bitDepth: 10, bitrate: 20_000, frameRate: "24000/1001", profile: "Main"),
        };
        Assert.Equal("4k60", AutosFile(av14K, new(2160, rav1g)));
        // dav1d alone (no usable rav1g.dll) admits none of them on a 4K display: Auto keeps the server's first.
        Assert.Equal("4k60-50m", AutosFile(av14K, new(2160, ConsoleEvidence.BuildVideoDecode())));
    }

    [Fact]
    public void TheDisplayHeightIsItsLargestSupportedMode()
    {
        var claims = ConsoleEvidence.Default.VideoDecode;
        var match = DisplayVersionMatch.FromModes([Mode(1920, 1080), Mode(3840, 2160), Mode(1280, 720)], claims);
        Assert.Equal(2160, match?.DisplayMaxHeight);
        Assert.Same(claims, match?.VideoDecode);
        Assert.Equal(1080, DisplayVersionMatch.FromModes([Mode(1920, 1080)], claims)?.DisplayMaxHeight);
    }

    [Fact]
    public void NoReadableModeGivesNoMatch()
    {
        Assert.Null(DisplayVersionMatch.FromModes([], ConsoleEvidence.Default.VideoDecode));
        Assert.Null(DisplayVersionMatch.FromModes([Mode(0, 0)], ConsoleEvidence.Default.VideoDecode));
    }

    private static DisplayModeFacts Mode(uint width, uint height) => new(false, false, false) { Width = width, Height = height, RefreshRate = 60 };

    private static FileVersion Version(string id, string codec, int width, int height, long bitDepth,
        long? bitrate = null, string? frameRate = "24000/1001", string? profile = null) => new()
    {
        FileId = id,
        // The server's label follows the frame's width class; these cases only need its height.
        Resolution = width > 1920 ? "2160p" : "1080p",
        CodecVideo = codec,
        Bitrate = bitrate,
        VideoTracks = [new VideoTrack { Codec = codec, Width = width, Height = height, BitDepth = bitDepth, FrameRate = frameRate, Profile = profile }],
    };
}
