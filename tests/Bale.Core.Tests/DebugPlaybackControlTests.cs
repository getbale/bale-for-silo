using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugPlaybackControlTests
{
    [Theory]
    [InlineData("play", "Play")]
    [InlineData("pause", "Pause")]
    [InlineData("toggle", "Toggle")]
    public void ParsesOnlyDocumentedStates(string state, string expected)
    {
        Assert.True(DebugPlaybackControlParser.TryParse(state, out var request));
        Assert.Equal(expected, request.ToString());
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("Play")]
    [InlineData("PAUSE")]
    [InlineData(" toggle")]
    [InlineData("play ")]
    [InlineData("resume")]
    [InlineData("0")]
    [InlineData("play\npause")]
    public void RejectsMissingOrAmbiguousInput(string? state) =>
        Assert.False(DebugPlaybackControlParser.TryParse(state, out _));

    [Fact]
    public void TheEndpointsAreDebugOnlyAndAskThePlayerOnTheUiThread()
    {
        var endpoint = Read("DebugServer.Playback.cs.txt");
        var page = Read("PlayerPage.Debug.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", endpoint);
        Assert.StartsWith("#if DEBUG_SERVER", page);
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("case (\"POST\", \"/playback\")", server);
        Assert.Contains("case (\"POST\", \"/seek\")", server);
        foreach (var asked in new[] { "player.DebugSetPlaybackAsync(request)", "player.DebugSeekAsync(request)" })
            Assert.Matches(@"await OnFfmpegUiAsync\(\(\) => PagesWindow\.Player is \{ \} player\s+\? " + System.Text.RegularExpressions.Regex.Escape(asked), endpoint);
        // Its way through the player: native/bale-app/src/player_flow/tests/playback_control.rs and seeking.rs.
        Assert.Contains("DebugPlaybackControl.Play => PlayerDebugCommand.Play,", page);
        Assert.Contains("DebugPlaybackControl.Pause => PlayerDebugCommand.Pause,", page);
        Assert.Contains("DebugCommandAsync(PlayerDebugCommand.Seek, request.Seconds, request.Pause);", page);
        Assert.DoesNotContain("ex.Message", endpoint);
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
