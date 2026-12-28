using System.Runtime.InteropServices;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugPlayUrlTests
{
    [Theory]
    [InlineData("https://example.invalid/clip.mp4?key=private", null)]
    [InlineData("http://example.invalid/a%20clip.mkv", "12.5")]
    [InlineData("https://example.invalid/clip.webm", "0")]
    public void ParsesHttpFilesAndSourceSecondsWithoutRewritingTheUrl(string url, string? seconds)
    {
        var query = new Dictionary<string, string> { ["url"] = url };
        if (seconds is not null) query["start"] = seconds;
        Assert.True(DebugPlayUrlRequest.TryParse(query, out var request));
        Assert.Equal(url, request.Url.AbsoluteUri);
        Assert.Equal(seconds is null ? null : double.Parse(seconds, System.Globalization.CultureInfo.InvariantCulture), request.StartSeconds);
        Assert.DoesNotContain(url, request.ToString());
        Assert.Contains("[redacted-url]", request.ToString());
    }

    [Theory]
    [InlineData("file:///clip.mkv")]
    [InlineData("ftp://example.invalid/clip.mp4")]
    [InlineData("/clip.mp4")]
    [InlineData("//example.invalid/clip.mp4")]
    [InlineData("http://user:pass@example.invalid/clip.mp4")]
    [InlineData("http://example.invalid/clip.mp4#private")]
    [InlineData("https://example.invalid/clip.m3u8")]
    [InlineData("https://example.invalid/clip.mp4\n")]
    [InlineData("https://example.invalid/a clip.mp4")]
    [InlineData("https:\\example.invalid\\clip.mp4")]
    [InlineData("")]
    public void RejectsNonFileSchemesCredentialsFragmentsAndMalformedUrls(string url) =>
        Assert.False(DebugPlayUrlRequest.TryParse(new Dictionary<string, string> { ["url"] = url }, out _));

    [Theory]
    [InlineData("start", "-1")]
    [InlineData("start", "NaN")]
    [InlineData("start", "Infinity")]
    [InlineData("start", "1e3")]
    [InlineData("start", "1,5")]
    [InlineData("start", "999999999999999999999999")]
    [InlineData("id", "content")]
    [InlineData("file", "file")]
    public void RejectsInvalidSecondsAndAnyServerSelection(string key, string value) =>
        Assert.False(DebugPlayUrlRequest.TryParse(new Dictionary<string, string> { ["url"] = "https://example.invalid/clip.mp4", [key] = value }, out _));

    [Theory]
    [InlineData("0", 0)]
    [InlineData("1", 1)]
    [InlineData("65535", 65535)]
    public void ParsesTheEmbeddedSubtitleStream(string sub, int expected)
    {
        Assert.True(DebugPlayUrlRequest.TryParse(new Dictionary<string, string> { ["url"] = "https://example.invalid/clip.mkv", ["start"] = "4", ["sub"] = sub }, out var request));
        Assert.Equal(expected, request.SubtitleStream);
        Assert.Equal(4, request.StartSeconds);
        Assert.True(DebugPlayUrlRequest.TryParse(new Dictionary<string, string> { ["url"] = "https://example.invalid/clip.mkv" }, out request));
        Assert.Null(request.SubtitleStream);
    }

    [Theory]
    [InlineData("")]
    [InlineData("-1")]
    [InlineData("+1")]
    [InlineData("65536")]
    [InlineData("1.0")]
    [InlineData(" 1")]
    [InlineData("000001")]
    public void RejectsInvalidSubtitleStreams(string sub) =>
        Assert.False(DebugPlayUrlRequest.TryParse(new Dictionary<string, string> { ["url"] = "https://example.invalid/clip.mkv", ["sub"] = sub }, out _));

    [Theory]
    [InlineData(null, 50)]
    [InlineData("", 50)]
    [InlineData("1", 1)]
    [InlineData("500", 500)]
    public void ParsesTheEventCount(string? value, int expected)
    {
        Assert.True(DebugSubtitleEvents.TryParseCount(value, out var count));
        Assert.Equal(expected, count);
    }

    [Theory]
    [InlineData("0")]
    [InlineData("501")]
    [InlineData("-1")]
    [InlineData("1000")]
    [InlineData("x")]
    public void RejectsInvalidEventCounts(string value) => Assert.False(DebugSubtitleEvents.TryParseCount(value, out _));

    [Fact]
    public void RequiresUrlAndBoundsItsLength()
    {
        Assert.False(DebugPlayUrlRequest.TryParse(new Dictionary<string, string>(), out _));
        Assert.False(DebugPlayUrlRequest.TryParse(new Dictionary<string, string> { ["url"] = "https://example.invalid/" + new string('a', 8192) }, out _));
    }

    [Fact]
    public void AProbed4K60Av1FileIsPlayedAsItIsAndUnnamed()
    {
        var request = new DebugPlayUrlRequest(new("https://example.invalid/clip"), 23.5);
        var probe = Facts("av1", 3840, 2160, 60, "bt709");
        var plan = request.Plan(probe);
        var detail = request.Detail(probe);

        Assert.Equal("original_http", plan.Delivery);
        Assert.Null(plan.Stream!.Headers);
        Assert.Null(plan.PlanId);
        Assert.Equal((3840, 2160), (plan.Source!.Width, plan.Source.Height));
        Assert.Equal("Debug file", detail.Title);
        Assert.DoesNotContain("example.invalid", probe.Describe());
    }

    [Theory]
    [InlineData("hevc")]
    [InlineData("av1")]
    public void AProbedHdrFileIsHdr10(string codec)
    {
        var request = new DebugPlayUrlRequest(new("https://example.invalid/clip"), null);
        var probe = Facts(codec, 3840, 2160, 60, "smpte2084");
        var plan = request.Plan(probe);
        Assert.Equal("hdr10", plan.Source!.DynamicRange);
    }

    /// <summary>The film's sound rule for a debug file is Rust's: without a list of tracks it keeps the wrapper's own choice.</summary>
    [Fact]
    public void ADebugFileNamesNoSoundTrack()
    {
        var request = new DebugPlayUrlRequest(new("https://example.invalid/clip.mkv"), null);
        var plan = request.Plan(Facts("h264", 1920, 1080, 30, "bt709"));
        Assert.Equal("original_http", plan.Delivery);
        Assert.Null(plan.SelectedTracks?.Audio?.Index);
    }

    internal static DebugFileProbe Facts(string codec, int width, int height, double fps, string transfer) => new("matroska",
        new DebugVideoFacts(codec, width, height, 10, PixelFormat: "yuv420p10le", Profile: codec == "hevc" ? "Main 10" : "Main",
            ColorTransfer: transfer, ColorPrimaries: transfer == "smpte2084" ? "bt2020" : "bt709",
            ColorSpace: transfer == "smpte2084" ? "bt2020nc" : "bt709"), "aac", fps, 90);
}

public class DebugFileProbeIntegrationTests
{
    // One synthetic black AV1 picture, IVF at 3840x2160/60. No file name, tags or media content.
    // Generated with color=black:s=3840x2160:r=60, libaom-av1, cpu-used=8, threads=4, crf=63, frames:v=1.
    private const string BlackFrame = "REtJRgAAIABBVjAxAA9wCDwAAAABAAAAAQAAAAAAAAA3AAAAAAAAAAAAAAASAAoMAAAAau+/4b3K+QBAMiUQAJ/gAACwAAADrRnO4wlW/3/WI/hTOWNO34U5+qGt1L/AmUog";

    [Fact]
    public void WhenFfmpeg9IsInstalledTheActualDemuxProbeReads4K60Av1WithoutAUrlOrPlayer()
    {
        if (!OperatingSystem.IsLinux() || !NativeLibrary.TryLoad("libavformat.so.63", out _)) return;
        NativeLibrary.SetDllImportResolver(typeof(DebugFileProbeReader).Assembly, (name, _, _) => name switch
        {
            "avformat-63.dll" => NativeLibrary.Load("libavformat.so.63"),
            "avcodec-63.dll" => NativeLibrary.Load("libavcodec.so.63"),
            "avutil-61.dll" => NativeLibrary.Load("libavutil.so.61"),
            _ => 0,
        });
        using var stream = new MemoryStream(Convert.FromBase64String(BlackFrame));
        var probe = DebugFileProbeReader.Read(stream, default);
        Assert.Equal("av1", probe.Video.Codec);
        Assert.Equal(3840, probe.Video.Width);
        Assert.Equal(2160, probe.Video.Height);
        Assert.Equal(8, probe.Video.BitDepth);
        Assert.Equal(60, probe.FrameRate);
        Assert.Equal(0, stream.Position);
        Assert.Null(probe.AudioCodec);
        // Explicit AV1 sequence-header color parameters (aom-params 9/16/9), not just container tags.
        using var hdrStream = new MemoryStream(Convert.FromBase64String(
            "REtJRgAAIABBVjAxIAAgADwAAAABAAAAAQAAAAAAAAAfAAAAAAAAAAAAAAASAAoNAAAAAif+bXzoSIBIIDIMEAD/gAACwAAAAuXr"));
        var hdr = DebugFileProbeReader.Read(hdrStream, default);
        Assert.Equal(10, hdr.Video.BitDepth);
        Assert.Equal("smpte2084", hdr.Video.ColorTransfer);
        Assert.Equal("bt2020", hdr.Video.ColorPrimaries);
        Assert.Equal("bt2020nc", hdr.Video.ColorSpace);
        Assert.Equal("hdr10", hdr.DynamicRange);
        using var bad = new MemoryStream("not a media file"u8.ToArray());
        Assert.Throws<DebugPlayUrlException>(() => DebugFileProbeReader.Read(bad, default));
        Assert.Equal(0, bad.Position);
    }
}
