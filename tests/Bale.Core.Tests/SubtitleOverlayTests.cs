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
        var player = Read("xbox-src/PlayerPage.RustV2.cs");
        Assert.Contains("VideoHost.Parent is not Panel parent", player);
        Assert.Contains("parent.Children.Add(_rustControlsHost)", player);
    }

    [Fact]
    public void TheDebugEndpointIsDebugOnlyAndNeverPrintsExceptionText()
    {
        var source = Read("DebugServer.SubtitleOverlay.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", source);
        Assert.DoesNotContain("ex.Message", source);
        Assert.DoesNotContain("AbsoluteUri", source);
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("case (\"GET\", \"/suboverlay\"):", server);
        Assert.Contains("case (\"POST\", \"/suboverlay\"):", server);
        Assert.Contains("scripts/bale-debug.sh suboverlay [stats|events [N]|load <url> [font-url...]|clear]", Read("bale-debug.sh"));
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
