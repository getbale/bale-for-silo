namespace Bale.Core.Tests;

public class DebugSubtitleProbeTests
{
    [Fact]
    public void ProbeIsDebugOnlyCountsCuesWithoutRenderingAndNeverPrintsExceptionText()
    {
        var source = Read("DebugServer.Subtitles.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", source);
        Assert.Contains("TimedMetadataTrackPresentationMode.ApplicationPresented", source);
        // Only the opt-in show mode lets Windows draw a track.
        Assert.Contains("i == showTrack\n                        ? TimedMetadataTrackPresentationMode.PlatformPresented", source.ReplaceLineEndings("\n"));
        // Shares the playtest gate so two isolated players never run at once.
        Assert.Contains("!DebugProbeGate.TryBegin()", source);
        Assert.Contains("DisposeLateFfmpegSourceAsync(creation)", source);
        Assert.DoesNotContain("ex.Message", source);
        Assert.DoesNotContain("Log.Error", source);
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("case (\"GET\", \"/subtest\"):", server);
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
