using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using System.Text.Json;
using System.Xml.Linq;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// rav1g is the default AV1 decoder in release builds too (owner, 2026-11-26): rav1g, the fork's in-open dav1d fallback,
/// one dav1d remount, then the ordinary replan; AV1 claimed up to 2160p60 at the 40 Mbps soft ceiling with a usable
/// rav1g.dll, dav1d's 1080p60 without. This project compiles with DEBUG_SERVER, so release builds are checked two ways:
/// the decisions themselves (Rust, through Core), and the Xbox sources as a BaleDebugServer=false build compiles them
/// (their DEBUG_SERVER regions removed).
/// </summary>
public sealed class Rav1gReleaseTests
{
    private static readonly HardwareDecodeLimits Series = new(H264: new(1920, 1080), HevcMain: new(7680, 4320),
        HevcMain10: new(7680, 4320), Vp9Profile0: new(3840, 2160), Vp9Profile2: new(3840, 2160), Vc1: new(1920, 1080),
        Mpeg2: new(1920, 1080));

    private static FileVersion Version(long height, long kbps, string rate = "60", string id = "file") => new()
    {
        FileId = id, CodecVideo = "av1", Container = "mkv",
        VideoTracks = [new() { Codec = "av1", Profile = "Main", BitDepth = 10, Width = height * 16 / 9, Height = height,
            FrameRate = rate, Bitrate = kbps, ColorPrimaries = "bt709", ColorTransfer = "bt709", ColorSpace = "bt709" }],
    };

    [Fact]
    public void AMissingOrUnusableLibraryKeepsDav1dAt1080p60()
    {
        // When it is unusable: native/bale-core/src/av1_decoder.rs and native/bale-native/src/console/tests. The claim stays dav1d's 1080p60 (native/bale-core/src/evidence/console.rs passes the library's verdict).
        var claims = ConsoleEvidence.ForHardware(Series, rav1g: false);
        var av1 = Assert.Single(claims.VideoDecode, decode => decode.Codec == "av1");
        Assert.Equal(("dav1d", 1920, 1080, 60.0, (int?)null),
            (av1.DecoderName!, av1.MaxWidth ?? 0, av1.MaxHeight ?? 0, av1.MaxFrameRate ?? 0, av1.MaxBitrateKbps));
    }

    [Fact]
    public void TheClaimReaches2160p60AtThe40MbpsSoftCeilingWithAUsableLibrary()
    {
        var claims = ConsoleEvidence.ForHardware(Series, rav1g: true).VideoDecode;
        Assert.Equal(new (string?, int, int, double, int?)[] { ("dav1d", 1920, 1080, 60.0, null), ("rav1g", 3840, 2160, 60.0, 40_000) },
            claims.Where(decode => decode.Codec == "av1").Select(decode =>
                (decode.DecoderName, decode.MaxWidth ?? 0, decode.MaxHeight ?? 0, decode.MaxFrameRate ?? 0, decode.MaxBitrateKbps)));
        // Auto's display matching reads the same bounds the server does (videoDecodeTakesSourceV3): 4K60 AV1 at or under
        // 40 Mbps is playable, faster is not; at 1080p dav1d's unbounded entry keeps admitting any bitrate.
        var versions = new[] { Version(2160, 50_000), Version(2160, 40_000, id: "40"), Version(1080, 70_000, id: "hd") };
        Assert.Equal("40", AutosFile(versions, new(2160, claims)));
        var dav1d = ConsoleEvidence.ForHardware(Series).VideoDecode;
        Assert.Equal("hd", AutosFile(versions, new(2160, dav1d)));
        // The start request carries the ceiling as max_bitrate_kbps.
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto,
            ConsoleEvidence.ForHardware(Series, rav1g: true), PlaybackTestSupport.Identity);
        using var json = JsonDocument.Parse(JsonSerializer.Serialize(start, PlaybackJson.Default.PlaybackStartRequestV3));
        var rav1g = json.RootElement.GetProperty("client_capabilities").GetProperty("video_decode").EnumerateArray()
            .Single(decode => decode.GetProperty("decoder_name").GetString() == "rav1g");
        Assert.Equal(40_000, rav1g.GetProperty("max_bitrate_kbps").GetInt32());
        Assert.Equal(60, rav1g.GetProperty("max_frame_rate").GetDouble());
        Assert.False(rav1g.GetProperty("hardware").GetBoolean());
    }

    /// <summary>The source as a release (BaleDebugServer=false) build compiles it: every DEBUG_SERVER region removed.</summary>
    internal static string Release(string file)
    {
        var debug = false;
        return string.Join('\n', Read(file).Split('\n').Where(line =>
        {
            if (line == "#if DEBUG_SERVER") { debug = true; return false; }
            if (line == "#else") { debug = !debug; return false; }
            if (line == "#endif") { debug = false; return false; }
            return !debug;
        }));
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
