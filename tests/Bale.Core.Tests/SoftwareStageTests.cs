using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

// Phase B of docs/software-decode.md (owner, 2026-11-24; wrapper bale.80+): FFmpeg software frames take the console stage
// (the tone map, the downscale to the display) like d3d11va frames, so Media Foundation never scales a software frame above
// 1080p down.
public sealed class SoftwareStageTests
{
    [Fact]
    public void AutoNeverPrefersTheSoftwareUhdDecode()
    {
        // A 4K TV: the 4K H.264 version plays only in software (~3 cores), so Auto keeps the 1080p one the hardware takes.
        var match = new DisplayVersionMatch(2160, SoftwareFallbackTests.Device.VideoDecode);
        FileVersion Version(string id, int width, int height) => new()
        {
            FileId = id, Resolution = height >= 2160 ? "4K" : "1080p", CodecVideo = "h264",
            VideoTracks = [new VideoTrack { Codec = "h264", Profile = "high", BitDepth = 8, Width = width, Height = height,
                FrameRate = "30000/1001", PixelFormat = "yuv420p" }],
        };
        var versions = new[] { Version("uhd", 3840, 2160), Version("hd", 1920, 1080) };
        Assert.Equal("hd", AutosFile(versions, match));
    }
}
