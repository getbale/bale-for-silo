using Bale.Xbox.Services;
using FFmpegInteropX;
using Windows.Media.Core;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// The UI thread never calls FFmpegInteropX members that take the source lock during playback (the fork's bale/README.md,
/// "rav1g prewarm and threading notes"; rav1g froze the UI thread in CurrentVideoStream on 2026-11-18).
/// </summary>
[Collection("Player seek")]
public sealed class FfmpegUiThreadTests
{
    private static readonly string[] LockingMembers =
    [
        ".CurrentVideoStream", ".CurrentAudioStream", ".MetadataTags", ".PlaybackItem", ".GetMediaStreamSource(",
        ".CreateMediaPlaybackItem(", ".StartBuffering(", ".ExtractThumbnail(",
    ];

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));

    private static string Between(string text, string start, string end)
    {
        var from = text.IndexOf(start, StringComparison.Ordinal);
        Assert.True(from >= 0, start);
        var to = text.IndexOf(end, from + start.Length, StringComparison.Ordinal);
        Assert.True(to > from, end);
        return text[from..to];
    }

    [Theory]
    [InlineData("PlayerPage.HudStats.cs.txt")]
    [InlineData("PlayerPage.Stats.cs.txt")]
    [InlineData("PlayerPage.Tracks.cs.txt")]
    [InlineData("xbox-src/PlayerPage.Face.cs")]
    [InlineData("PlayerPage.Subtitles.cs.txt")]
    [InlineData("PlayerPage.StartBudget.cs.txt")]
    [InlineData("PlayerPage.SeekWatchdog.cs.txt")]
    [InlineData("PlayerPage.BufferingQuality.cs.txt")]
    [InlineData("PlayerPage.cs.txt")]
    [InlineData("PlayerPage.Media.cs.txt")]
    [InlineData("xbox-src/PlayerPage.Mount.cs")]
    [InlineData("xbox-src/PlayerPage.FilmNews.cs")]
    [InlineData("xbox-src/PlayerPage.EarlyFilm.cs")]
    public void UiThreadPlayerCodeNeverCallsTheWrappersLockingMembers(string file)
    {
        var text = Read(file);
        foreach (var member in LockingMembers) Assert.DoesNotContain(member, text);
    }

    [Fact]
    public void MediaTypeDiagnosticTakesItsStreamFromTheSnapshot()
    {
        // Refresh runs on the UI tick and must not read the wrapper: the film's worker did (native/bale-native/src/film/figures.rs).
        var text = Read("DebugVideoMediaType.cs.txt");
        Assert.DoesNotContain(".CurrentVideoStream", text);
        Assert.DoesNotContain(".CurrentAudioStream", text);
        Assert.Contains("var engine = (DecoderEngine?)figures.Video?.Engine;", text);
    }

    [Fact]
    public void TheNextOpenAndTheIdleTrimWaitForTheFilmsCloseWithoutBlocking()
    {
        // What closes when, on the film's own thread: native/bale-core/src/film_order/tests/closing.rs. That FFmpeg seeks without the
        // session whose setter takes the source's lock: wrapper bale.30's key.
        Assert.Equal("1", Option(Open(), "bale_fast_seek_without_session"));
        var mount = Read("xbox-src/PlayerPage.Mount.cs");
        Assert.Contains("_mountClose = AwaitCloseAsync(_mountClose, media.Film.Closed);", mount);
        Assert.Contains("await Task.WhenAny(close, Task.Delay(MountCloseWaitMs))", mount);
        Assert.Contains("await WaitForMountCloseAsync(\"mount\");", Between(Read("PlayerPage.Media.cs.txt"), "private async Task MountPlanAsync(",
            "ConsoleToneMapPolicy.RequiresToneMap("));
        var shutdown = Between(Read("PlayerPage.cs.txt"), "private async Task ShutdownCoreAsync()", "private async void OnSuspending(");
        Assert.True(shutdown.IndexOf("await WaitForMountCloseAsync(\"shutdown\");", StringComparison.Ordinal)
            < shutdown.IndexOf("PlaybackResources.ReleaseIdle(\"teardown\")", StringComparison.Ordinal));
    }
}
