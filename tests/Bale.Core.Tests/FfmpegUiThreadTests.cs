using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// The UI thread never calls FFmpegInteropX members that take the source lock during playback (the fork's bale/README.md,
/// "rav1g prewarm and threading notes"; rav1g froze the UI thread in CurrentVideoStream on 2026-11-18).
/// </summary>
[Collection("Player seek")]
public sealed class FfmpegUiThreadTests
{
    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));

    [Fact]
    public void MediaTypeDiagnosticTakesItsStreamFromTheSnapshot()
    {
        // Refresh runs on the UI tick and must not read the wrapper: the film's worker did (native/bale-native/src/film/figures.rs).
        var text = Read("DebugVideoMediaType.cs.txt");
        Assert.DoesNotContain(".CurrentVideoStream", text);
        Assert.DoesNotContain(".CurrentAudioStream", text);
        Assert.Contains("var engine = (DecoderEngine?)figures.Video?.Engine;", text);
    }
}
