namespace Bale.Core.Tests;

/// <summary>
/// The two playback entries that used to show a placeholder: an episode card's A press on Detail, and Continue Watching's
/// Play/Resume on Home. Both start playback through the path a Detail page uses (RustDetailPage.Open.cs), and Home's Play
/// pushes the player over the shell without a Detail page (RustLandingPage.Menu.cs, ShellPage.cs.txt). The Xbox pages compile
/// only on Windows, so these read their sources, as the other wiring tests do.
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
    public void AnEpisodeCardsAPressAndAClickPlayTheSameEpisodePath()
    {
        // Rust's episode rail sends one card event for Select and for a tap: it plays that episode, as Play does its own.
        var detail = Read("xbox-src/RustDetailPage.Open.cs");
        Assert.Contains("_ = PlayAsync(page, episode.ContentId, episode.EpisodeNumberEnd);", Section(detail, "case { Episode: { } episode }:", "break;"));
        Assert.Contains("_ = PlayAsync(page, play.Id, play.EpisodeNumberEnd, ", Section(detail, "case \"play\" or \"restart\":", "break;"));
    }

    [Fact]
    public void ASeriesPageLandsOnWhatThePlayerRecorded()
    {
        // PM-Series-5: the rule is native/bale-core/src/title_page/returns.rs's, and RustDetailEntryTests runs what the entry
        // does with SeriesReturn's record; the page has to ask it, first of all pages shown after the player.
        var detail = Read("RustDetailPage.cs.txt");
        Assert.Contains("_entry.TakeReturn();", Section(detail, "protected override void OnNavigatedTo(", "protected override void OnNavigatedFrom("));
        Assert.Contains("_page = _entry.Show(client, this);", Section(detail, "private void OnLoaded(", "private void OnFirstSize("));
    }

    [Fact]
    public void ContinueWatchingPlayStartsTheCardWithoutDetail()
    {
        var landing = Read("xbox-src/RustLandingPage.Menu.cs");
        var play = Section(landing, "private async Task PlayAsync(", "finally");
        // Never pushes over a page that opened, or a profile that changed, while the target loaded.
        Assert.True(play.IndexOf("if (_rust is null || !ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;", StringComparison.Ordinal)
            < play.IndexOf("ShellPage.Current?.OpenPlayer(request);", StringComparison.Ordinal));
        Assert.DoesNotContain("OpenDetail", play);
        var shell = Read("ShellPage.cs.txt");
        Assert.Contains("internal void OpenPlayer(PlayerRequest request)", shell);
        Assert.Contains("Frame.Navigate(typeof(PlayerPage), request);", shell);
    }

    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    private static string Section(string text, string start, string end)
    {
        var from = text.IndexOf(start, StringComparison.Ordinal);
        Assert.True(from >= 0, $"missing {start}");
        var to = text.IndexOf(end, from, StringComparison.Ordinal);
        Assert.True(to > from, $"missing {end}");
        return text[from..to];
    }
}
