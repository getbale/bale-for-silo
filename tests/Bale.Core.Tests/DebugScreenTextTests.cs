using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugScreenTextTests
{
    [Theory]
    [InlineData("  Clear\r\n filters\t now  ", 100, "Clear filters now")]
    [InlineData("abcdefghijk", 8, "abcde...")]
    [InlineData("abcde", 5, "abcde")]
    public void CompactKeepsEveryDescriptionOnOneBoundedLine(string text, int limit, string expected)
    {
        Assert.Equal(expected, DebugScreenText.Compact(text, limit));
    }

    [Fact]
    public void TheScriptLooksAndWaitsWithoutHangingOnASilentConsole()
    {
        var script = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale-debug.sh"));
        Assert.Contains("where) curl -fsS --max-time 5 \"$BASE/where\" ;;", script);
        Assert.Contains("curl --fail-with-body -sS --max-time \"$(( (wait_timeout + 999) / 1000 + 2 ))\"", script);
        Assert.Contains("--data-urlencode \"for=${wait_args[*]}\" --data-urlencode \"timeout=$wait_timeout\"", script);
    }
}
