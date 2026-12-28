using System.Globalization;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

// Phase A of docs/software-decode.md (owner, 2026-11-24): H.264/HEVC/VP9 the console's hardware decoder can't take decode
// in FFmpeg software inside the console-measured envelopes; everything else is refused and the replan withdraws the
// codec.
public sealed class SoftwareFallbackTests
{
    // What a Series console's decoder probe reports (HardwareDecodeClaimsTests): H.264 stops at 1080p.
    internal static readonly HardwareDecodeLimits Series = new(H264: new(1920, 1080), HevcMain: new(7680, 4320),
        HevcMain10: new(7680, 4320), Vp9Profile0: new(3840, 2160), Vp9Profile2: new(3840, 2160), Vc1: new(1920, 1080),
        Mpeg2: new(1920, 1080));

    internal static DeviceCapabilities Device { get; } = ConsoleEvidence.ForHardware(Series);

    [Fact]
    public void DisplayMatchingCountsAVersionOnlyWhereTheConsolePlaysIt()
    {
        var match = new DisplayVersionMatch(1080, Device.VideoDecode);
        // A 1080p Hi10P file plays in the software fallback: Auto keeps it over a smaller hardware version.
        var hi10 = new[] { Version("hi10", "h264", "high 10", 10, 1920, 1080, "24000/1001", "yuv420p10le"),
            Version("720", "h264", "high", 8, 1280, 720, "24000/1001", "yuv420p") };
        Assert.Equal("hi10", AutosFile(hi10, match));
        // A 1080p60 HEVC 4:2:2 file passes the profile-blind hardware entry but plays nowhere on the console (the player
        // refuses it and the server transcodes): Auto takes the version the console plays.
        var rext = new[] { Version("rext", "hevc", "rext", 10, 1920, 1080, "60", "yuv422p10le"),
            Version("720", "h264", "high", 8, 1280, 720, "60", "yuv420p") };
        Assert.Equal("720", AutosFile(rext, match));
        // At 30 fps the same file plays in the fallback.
        rext[0].VideoTracks![0].FrameRate = "30000/1001";
        Assert.Equal("rext", AutosFile(rext, match));
        // The hardware takes the files it decodes, as before.
        var hevc = new[] { Version("main10", "hevc", "main 10", 10, 1920, 1080, "60", "yuv420p10le"),
            Version("720", "h264", "high", 8, 1280, 720, "60", "yuv420p") };
        Assert.Equal("main10", AutosFile(hevc, match));
    }

    private static FileVersion Version(string id, string codec, string profile, int depth, int width, int height, string frameRate,
        string pixelFormat) => new()
    {
        FileId = id,
        Resolution = height >= 1080 ? "1080p" : "720p",
        CodecVideo = codec,
        VideoTracks = [new VideoTrack { Codec = codec, Profile = profile, BitDepth = depth, Width = width, Height = height,
            FrameRate = frameRate, PixelFormat = pixelFormat }],
    };
}
