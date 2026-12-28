namespace Bale.Core.Tests;

public class SubtitleOverlayTests
{
    [Fact]
    public void ThePanelSitsDirectlyAboveTheVideoAndNeverTakesInput()
    {
        var xaml = Read("PlayerPage.xaml").ReplaceLineEndings("\n");
        var video = xaml.IndexOf("<Border x:Name=\"VideoHost\"", StringComparison.Ordinal);
        var layer = xaml.IndexOf("<SwapChainPanel x:Name=\"SubtitleLayer\" IsHitTestVisible=\"False\" />", StringComparison.Ordinal);
        Assert.True(video >= 0 && layer > video);
    }

    /// <summary>The command is Rust's: native/bale-app/src/debug_server/suboverlay.rs.</summary>
    [Fact]
    public void TheDebugScriptAsksForIt() =>
        Assert.Contains("scripts/bale-debug.sh suboverlay [stats|events [N]|load <url> [font-url...]|clear]", Read("bale-debug.sh"));

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
