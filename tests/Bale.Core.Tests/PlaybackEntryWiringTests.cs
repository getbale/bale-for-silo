using static Bale.Core.Tests.XboxSource;

namespace Bale.Core.Tests;

/// <summary>
/// The two playback entries that used to show a placeholder: an episode card's A press on Detail, and Continue Watching's
/// Play/Resume on Home. Both start playback through the same player, and Home's Play opens it over the shell without a Detail page
/// (HostedPage.Titles.cs). When it opens, and where Back leads, is native/bale-app/src/navigation/tests/player.rs's. The Xbox
/// sources compile only on Windows, so these read them, as the other wiring tests do.
/// </summary>
public sealed class PlaybackEntryWiringTests
{
    [Fact]
    public void NoXboxSourceStillHasThePlaceholderNotice()
    {
        var root = Path.Combine(AppContext.BaseDirectory, "xbox-src");
        var files = Directory.GetFiles(root, "*.cs", SearchOption.AllDirectories);
        Assert.True(files.Length >= 200, $"only {files.Length} Xbox sources found");
        foreach (var file in files)
        {
            var text = File.ReadAllText(file);
            Assert.DoesNotContain("ShowComingAsync", text);
            Assert.DoesNotContain("Playback is next", text);
            Assert.DoesNotContain("next milestone", text);
        }
    }

    [Fact]
    public void ATitlesPagePlaysWithoutAPlaceholder()
    {
        // Select on an episode's card and a tap on it play that episode, as Play does its own (native/bale-app/src/title_page/
        // tests/plays.rs): the page asks the host for the player with that title.
        InOrder(Method(Read("Services/HostedPage.Titles.cs"), "internal bool MakePlayer("),
            "Page.Title(Text(play, \"content_id\")!, Text(play, \"library\"))", "PagesWindow.Prepare(new PlayerRequest(title,", "return true;",
            "catch (Exception ex)", "return false;");
    }

    /// <summary>PM-Series-5: what the player played goes to the way between the pages, which gives it to the next title's page.</summary>
    [Fact]
    public void WhatThePlayerPlayedIsTold() =>
        InOrder(Read("PlayerPage.UpNext.cs"), "private void RecordSeriesReturn()", "PagesWindow.Tell(WindowEvent.Played(detail?.Type == \"episode\"",
            "? SeriesPlaybackReturn.For(");

    [Fact]
    public void ContinueWatchingPlayStartsTheCardWithoutDetail()
    {
        var play = Method(Read("Services/HostedPage.Titles.cs"), "internal async Task LoadPlayAsync(");
        // Never pushes over a page that opened, or a profile that changed, while the target loaded.
        InOrder(play, "if (_isLoadingPlay || _client is not { } client) return;", "if (_wasLeft || !IsForViewer) return;", "PagesWindow.Prepare(request);",
            "PagesWindow.Tell(WindowEvent.PlayReady(Page.Id));", "finally", "_isLoadingPlay = false;");
    }
}
