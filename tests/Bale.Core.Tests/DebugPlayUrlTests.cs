using System.Runtime.InteropServices;
using System.Text.Json.Nodes;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugPlayUrlTests
{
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

    /// <summary>What Rust makes of them: native/bale-app/src/player_host/debug_file.rs, on the same sample.</summary>
    [Fact]
    public void AFilesFactsAreSentAsThePlayerReadsThem()
    {
        var facts = new DebugFileProbe("matroska", new DebugVideoFacts("hevc", 3840, 2160, 10, PixelFormat: "yuv420p10le", Profile: "Main 10",
            ColorTransfer: "smpte2084", ColorPrimaries: "bt2020", ColorSpace: "bt2020nc"), "aac", 23.976, 90).Facts();
        var samples = JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "AppData", "player.json")))!;
        Assert.Equal(samples["file_facts"]!.ToJsonString(), JsonNode.Parse(facts)!.ToJsonString());
    }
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
        using var bad = new MemoryStream("not a media file"u8.ToArray());
        Assert.Throws<DebugPlayUrlException>(() => DebugFileProbeReader.Read(bad, default));
        Assert.Equal(0, bad.Position);
    }
}
