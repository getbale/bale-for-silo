using System.Xml.Linq;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

public class PlaybackOptionsTabsTests
{
    [Fact]
    public void TabsKeepTheTvOrderAndHideEmptyOnes()
    {
        Assert.Equal(
            [PlaybackOptionsTab.Info, PlaybackOptionsTab.Stats, PlaybackOptionsTab.Video, PlaybackOptionsTab.Audio,
                PlaybackOptionsTab.Subtitles, PlaybackOptionsTab.Chapters],
            PlaybackOptionsTabs.Visible(hasStats: true, audioTracks: 2, subtitleTracks: 3, chapters: 7));
        Assert.Equal([PlaybackOptionsTab.Info, PlaybackOptionsTab.Video],
            PlaybackOptionsTabs.Visible(hasStats: false, audioTracks: 0, subtitleTracks: 0, chapters: 0));
        // One audio track still shows the tab (visibleHudTabs: audioTracks.isNotEmpty()).
        Assert.Equal([PlaybackOptionsTab.Info, PlaybackOptionsTab.Video, PlaybackOptionsTab.Audio],
            PlaybackOptionsTabs.Visible(hasStats: false, audioTracks: 1, subtitleTracks: 0, chapters: 0));
    }

    [Fact]
    public void TrackRowsDropAutoAndGiveOffNoAttributes()
    {
        var rows = PlaybackOptionsTabs.TrackRows(
        [
            new PlaybackSelectorOption("Auto", "Use your subtitle preferences", false),
            new PlaybackSelectorOption("Off", "No subtitles", false, TrackIndex: -1),
            new PlaybackSelectorOption("English", "SRT · External", true, TrackIndex: 4),
            new PlaybackSelectorOption("French", " ", false, TrackIndex: 2),
        ]);
        Assert.Equal(
        [
            new PlaybackTrackRow("Off", null, false, -1),
            new PlaybackTrackRow("English", "SRT · External", true, 4),
            new PlaybackTrackRow("French", null, false, 2),
        ], rows);
        Assert.Equal(2, PlaybackOptionsTabs.TrackCount(rows));
        Assert.Equal(0, PlaybackOptionsTabs.TrackCount(PlaybackOptionsTabs.TrackRows(
            [new PlaybackSelectorOption("Off", "No subtitles", true, TrackIndex: -1)])));
    }

    [Fact]
    public void DownFromTheTabsLandsOnTheCheckedRow()
    {
        Assert.Equal(2, PlaybackOptionsTabs.EntryRow([false, false, true]));
        Assert.Equal(0, PlaybackOptionsTabs.EntryRow([false, false]));
        Assert.Equal(-1, PlaybackOptionsTabs.EntryRow([]));
    }

    [Fact]
    public void DisabledRowsAreOutOfTheDpadsPath()
    {
        // Android 461240c6d: an unplayable subtitle row never anchors the pane and is stepped over.
        Assert.Equal(0, PlaybackOptionsTabs.EntryRow([false, true, false], [true, false, true]));
        Assert.Equal(1, PlaybackOptionsTabs.EntryRow([false, false], [false, true]));
        Assert.Equal(-1, PlaybackOptionsTabs.EntryRow([false], [false]));
        Assert.Equal(2, PlaybackOptionsTabs.MoveFromRow(0, 3, down: true, [true, false, true]));
        Assert.Equal(-1, PlaybackOptionsTabs.MoveFromRow(1, 3, down: false, [false, true, true]));
        Assert.Null(PlaybackOptionsTabs.MoveFromRow(1, 3, down: true, [true, true, false]));

        var rows = PlaybackOptionsTabs.TrackRows([new PlaybackSelectorOption("English", "Unsupported format", false, TrackIndex: 1, IsEnabled: false)]);
        Assert.False(Assert.Single(rows).IsEnabled);

        PlaybackSelectorOption[] menu = [new("Auto", "", false), new("English", "", true, TrackIndex: 0, IsEnabled: false), new("French", "", false, TrackIndex: 1)];
        Assert.Equal(0, PlaybackSelectorNavigation.InitialIndex(menu));
        Assert.Equal(2, PlaybackSelectorNavigation.NextIndex(menu, 0, forward: true));
        Assert.Null(PlaybackSelectorNavigation.NextIndex(menu, 2, forward: true));
    }

    [Fact]
    public void TabsMoveAlongTheBarAndStopAtItsEnds()
    {
        var tabs = PlaybackOptionsTabs.Visible(hasStats: true, audioTracks: 1, subtitleTracks: 0, chapters: 0);
        Assert.Equal(PlaybackOptionsTab.Stats, PlaybackOptionsTabs.NextTab(tabs, PlaybackOptionsTab.Info, forward: true));
        Assert.Equal(PlaybackOptionsTab.Video, PlaybackOptionsTabs.NextTab(tabs, PlaybackOptionsTab.Audio, forward: false));
        Assert.Null(PlaybackOptionsTabs.NextTab(tabs, PlaybackOptionsTab.Info, forward: false));
        Assert.Null(PlaybackOptionsTabs.NextTab(tabs, PlaybackOptionsTab.Audio, forward: true));
        Assert.Null(PlaybackOptionsTabs.NextTab(tabs, PlaybackOptionsTab.Chapters, forward: true));
    }

    [Fact]
    public void RowsMoveVerticallyAndStayPutAtTheBottom()
    {
        Assert.Equal(1, PlaybackOptionsTabs.MoveFromRow(0, 3, down: true));
        Assert.Equal(1, PlaybackOptionsTabs.MoveFromRow(2, 3, down: false));
        // Up from the first row goes to the tab bar; Down from the last stays put.
        Assert.Equal(-1, PlaybackOptionsTabs.MoveFromRow(0, 3, down: false));
        Assert.Null(PlaybackOptionsTabs.MoveFromRow(2, 3, down: true));
        Assert.Null(PlaybackOptionsTabs.MoveFromRow(0, 0, down: true));
    }

    [Fact]
    public void PanelShowsTheTabsInTvOrderAndOwnsItsDpad()
    {
        var shelf = Read("xbox-src/PlayerPage.RustOptions.cs");
        Assert.DoesNotContain("OptionsPanel", Read("PlayerPage.xaml"));
        Assert.Contains("if (OptionsOpen) { OnOptionsKeyDown(sender, e); return; }", Read("xbox-src/PlayerPage.RustV2.cs"));
        Assert.Contains("PlaybackOptionsTabs.NextTab(_optionsTabs, _optionsTab", shelf);
        Assert.Contains("PlaybackOptionsTabs.EntryRow(", shelf);
        Assert.Contains("PlaybackOptionsShelf.MoveInRow(_shelfItem, count, key, enabled)", shelf);
        Assert.Contains("foreach (var tab in _optionsTabs) json.WriteStringValue(ShelfTabName(tab))", shelf);
        Assert.Contains("rust.PlayerShelf(model);", shelf);
        foreach (var tab in Enum.GetValues<PlaybackOptionsTab>())
            Assert.Contains($"PlaybackOptionsTab.{tab}", shelf);

        var code = Read("PlayerPage.Options.cs.txt");
        Assert.Contains("PlaybackOptionsTabs.Visible(stats.Count > 0", code);
        Assert.Contains("RefreshHudStats(attempt, sampleBandwidth: false).OfficialSections()", code);
        // Picks take the control bar's path (local audio switch or replan; closed captions the player's own) and leave the
        // panel open.
        Assert.Contains("ChangeTracksAsync(trackIndex, null) : PickSubtitleAsync(trackIndex)", code);
        Assert.Contains("OnRustShelfKey(up ? ShelfKey.Up", code);
        Assert.Contains("ShelfTracks?.ElementAtOrDefault(_shelfItem) is { IsEnabled: true }", code);
        Assert.Contains("UpdateOptionsStats();", Read("PlayerPage.cs.txt"));
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
