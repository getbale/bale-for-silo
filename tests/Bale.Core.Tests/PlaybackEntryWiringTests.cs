namespace Bale.Core.Tests;

/// <summary>
/// The two playback entries that used to show a placeholder: an episode card's A press on Detail, and Continue Watching's
/// Play/Resume on Home. Both start playback through the path a Detail page uses (RustAppPage.Player.cs), and Home's Play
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
    public void ATitlesPagePlaysWithoutAPlaceholder()
    {
        // Select on an episode's card and a tap on it play that episode, as Play does its own (native/bale-app/src/title_page/
        // tests/plays.rs): the page asks the host for the player with that title.
        Assert.Contains("OpenPlayer(entry, request);", Section(Read("xbox-src/RustAppPage.xaml.cs"), "case \"open_player\" when CanOpen(entry):", "break;"));
        var player = Section(Read("xbox-src/RustAppPage.Player.cs"), "private void OpenPlayer(", "catch (Exception ex)");
        Assert.True(player.IndexOf("entry.Page.Title(Text(request, \"content_id\")!, Text(request, \"library\"))", StringComparison.Ordinal)
            < player.IndexOf("Frame.Navigate(typeof(PlayerPage), new PlayerRequest(title,", StringComparison.Ordinal));
    }

    [Fact]
    public void ASeriesPageLandsOnWhatThePlayerRecorded()
    {
        // PM-Series-5: the rule is native/bale-core/src/title_page/returns.rs's, and RustTitleEntryTests runs what the entry
        // does with SeriesReturn's record; the host has to ask it, first of all pages shown after the player, and to pass it on.
        var titles = Read("xbox-src/RustAppPage.Titles.cs");
        Assert.Contains("title.TakeReturn();", Section(titles, "private void OnNavigatedToTitle(", "private static AppPlayback Playback("));
        Assert.Contains("title.Played, title.SavedTracks);", Section(titles, "private static AppPlayback Playback(", "private void Shows("));
        var opened = Section(Read("xbox-src/RustAppPage.xaml.cs"), "private void OnLoaded(", "private byte[] Attach(");
        Assert.True(opened.IndexOf("RustUi.OpenApp(() => entry.Page, Attach(entry),", StringComparison.Ordinal) is var open and > 0
            && open < opened.IndexOf("entry.Title?.GaveReturn();", StringComparison.Ordinal));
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
