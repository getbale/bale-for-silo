using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

public class HardwareDecodeClaimsTests
{
    // What a Series console's D3D11 video device reported (docs/player-plan.md, caps gpu).
    private static readonly HardwareDecodeLimits Series = new(
        H264: new(1920, 1080),
        HevcMain: new(7680, 4320), HevcMain10: new(7680, 4320),
        Vp9Profile0: new(3840, 2160), Vp9Profile2: new(3840, 2160));

    [Fact]
    public void Rav1gsAv1EntryKeepsTheProbedHardwareClaims()
    {
        var claims = ConsoleEvidence.BuildVideoDecode(Series, rav1g: true);
        Assert.Equal(new[] { "h264", "hevc", "vp9", "av1", "av1" },
            claims.Where(decode => decode.Hardware || decode.Codec == "av1").Select(decode => decode.Codec));
        Assert.Equal(ConsoleEvidence.BuildVideoDecode(Series).Where(decode => decode.Hardware).Select(Shape),
            claims.Where(decode => decode.Hardware).Select(Shape));
        Assert.Equal(new[] { (1920, 1080, 60.0, (int?)null), (3840, 2160, 60.0, 40_000) }, claims.Where(decode => decode.Codec == "av1")
            .Select(decode => (decode.MaxWidth ?? 0, decode.MaxHeight ?? 0, decode.MaxFrameRate ?? 0, decode.MaxBitrateKbps)));
        // The production claims: the same with ForHardware.
        Assert.Equal(claims.Select(Shape), ConsoleEvidence.ForHardware(Series, rav1g: true).VideoDecode.Select(Shape));
        Assert.Equal(ConsoleEvidence.ForHardware(Series).VideoCodecs, ConsoleEvidence.ForHardware(Series, rav1g: true).VideoCodecs);
    }

    [Fact]
    public void HevcMainAloneClaimsOnly8Bit()
    {
        var claims = ConsoleEvidence.ForHardware(new HardwareDecodeLimits(H264: new(1920, 1080), HevcMain: new(3840, 2160)));
        var hevc = Assert.Single(claims.VideoDecode, decode => decode.Codec == "hevc" && decode.Hardware);
        Assert.Equal(new[] { 8 }, hevc.BitDepths);
        Assert.Equal((3840, 2160), (hevc.MaxWidth, hevc.MaxHeight));

        // Main10 alone is the mirror case; a codec the probe did not report has no hardware entry.
        var ten = ConsoleEvidence.ForHardware(new HardwareDecodeLimits(HevcMain10: new(3840, 2160)));
        Assert.Equal(new[] { 10 }, Assert.Single(ten.VideoDecode, decode => decode.Codec == "hevc" && decode.Hardware).BitDepths);
        Assert.DoesNotContain(ten.VideoDecode, decode => decode.Codec == "h264" && decode.Hardware);
    }

    [Fact]
    public void DifferentSizesPerBitDepthBecomeOneEntryEachSoNeitherIsOverclaimed()
    {
        var claims = ConsoleEvidence.BuildVideoDecode(new HardwareDecodeLimits(
            HevcMain: new(3840, 2160), HevcMain10: new(7680, 4320), Vp9Profile0: new(3840, 2160), Vp9Profile2: new(1920, 1080)));
        Assert.Equal(new[]
        {
            ("hevc", "8", 3840, 2160), ("hevc", "10", 7680, 4320), ("vp9", "8", 3840, 2160), ("vp9", "10", 1920, 1080),
        }, claims.Where(decode => decode.Hardware).Select(Shape));
    }

    [Fact]
    public void APartialProbeKeepsWhatItMeasuredAndBaselinesOnlyTheMissingH264AndHevcDepths()
    {
        // HEVC Main10 and VP9 profile 2 measured; H.264, HEVC Main and VP9 profile 0 failed.
        var partial = new HardwareDecodeLimits(HevcMain10: new(7680, 4320), Vp9Profile2: new(3840, 2160)) { Partial = true };
        var claims = ConsoleEvidence.BuildVideoDecode(partial).Where(decode => decode.Hardware).ToArray();
        Assert.Contains(("hevc", "10", 7680, 4320), claims.Select(Shape));
        Assert.Contains(("vp9", "10", 3840, 2160), claims.Select(Shape));
        Assert.Contains(("h264", "8", 1920, 1080), claims.Select(Shape));
        Assert.Contains(("hevc", "8", 1920, 1080), claims.Select(Shape));
        Assert.DoesNotContain(claims, decode => decode.Codec == "vp9" && decode.BitDepths.Contains(8));
        Assert.DoesNotContain(claims, decode => decode.Codec is "vc1" or "mpeg2video");
        Assert.All(claims, decode => Assert.Null(decode.MaxBitrateKbps));

        // A complete probe that found no H.264 or HEVC Main is trusted as it is.
        var complete = ConsoleEvidence.BuildVideoDecode(partial with { Partial = false }).Where(decode => decode.Hardware).ToArray();
        Assert.DoesNotContain(complete, decode => decode.Codec == "h264");
        Assert.DoesNotContain(complete, decode => decode.Codec == "hevc" && decode.BitDepths.Contains(8));
    }

    [Fact]
    public void ASeriesConsolePicksThe4KHevcVersionOnA4KDisplayAndThe1080pOneOnA1080pDisplay()
    {
        var claims = ConsoleEvidence.ForHardware(Series).VideoDecode;
        var hevc = new[] { Version("4k", "hevc", 3840, 2160, 10), Version("1080", "hevc", 1920, 1080, 10) };
        Assert.Equal("4k", AutosFile(hevc, new(2160, claims)));
        Assert.Equal("1080", AutosFile(hevc, new(1080, claims)));
        // The fixed baseline stops at 1080p, so a failed probe keeps the 1080p file on a 4K display.
        Assert.Equal("1080", AutosFile(hevc, new(2160, ConsoleEvidence.Default.VideoDecode)));

        // H.264 hardware decode reports 1080p only, so its 4K file is still not the direct pick.
        var h264 = new[] { Version("4k", "h264", 3840, 2160, 8), Version("1080", "h264", 1920, 1080, 8) };
        Assert.Equal("1080", AutosFile(h264, new(2160, claims)));
        var vp9 = new[] { Version("4k", "vp9", 3840, 2160, 10), Version("1080", "vp9", 1920, 1080, 8) };
        Assert.Equal("4k", AutosFile(vp9, new(2160, claims)));
        Assert.Equal("1080", AutosFile(vp9, new(1080, claims)));
    }

    private static (string Codec, string Depths, int Width, int Height) Shape(VideoDecodeCapability decode) =>
        (decode.Codec, string.Join(',', decode.BitDepths), decode.MaxWidth ?? 0, decode.MaxHeight ?? 0);

    private static FileVersion Version(string id, string codec, int width, int height, long bitDepth) => new()
    {
        FileId = id,
        Resolution = width > 1920 ? "2160p" : "1080p",
        CodecVideo = codec,
        VideoTracks = [new VideoTrack { Codec = codec, Width = width, Height = height, BitDepth = bitDepth, FrameRate = "24000/1001" }],
    };
}
