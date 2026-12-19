using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

public sealed class EpisodeSeasonWindowTests
{
    [Fact]
    public void PM_Series_3_And_4_S3E1sLeftNeighbourIsS2Last_AndSpecialsComeFirst()
    {
        int[] counts = [1, 4, 5, 6];
        var s3e1 = EpisodeSeasonWindow.Cards(counts, 3)!.Value.Start.Value;
        // One step left of S3E1 is S2's last episode, and back.
        Assert.Equal(EpisodeSeasonWindow.Cards(counts, 2)!.Value.End.Value - 1, s3e1 - 1);
        Assert.Equal(2, EpisodeSeasonWindow.SeasonAt(counts, s3e1 - 1));
        Assert.Equal(3, EpisodeSeasonWindow.SeasonAt(counts, s3e1));
        Assert.Equal(0, EpisodeSeasonWindow.SeasonAt(counts, 0)); // Specials first.
        Assert.Equal(3, EpisodeSeasonWindow.SeasonAt(counts, counts.Sum() - 1));
    }

    [Fact]
    public void PM_Series_6_And_FR_11_WaitAtTheHoleAndKeepTheSlotWhenTheSeasonArrives()
    {
        var window = EpisodeSeasonWindow.Plan([5, -1, 8, 8, -1, -1], 2);
        Assert.Equal(new EpisodeSeasonWindow(0, 5, 2, 4), window);
        Assert.Equal(1, window.FetchLeft);
        Assert.Equal(4, window.FetchRight);

        var layout = RailSlotLayout.HomeLandscape;
        window = EpisodeSeasonWindow.Plan([5, 5, 8, 8, -1, -1], 2);
        Assert.Equal(0, window.LoadedFirst);
        var sameEpisode = EpisodeSeasonWindow.Cards([5, 5, 8, 8], 2)!.Value.Start.Value;
        // The season arriving on the left shifts the focused card by its whole count of pitches, so its slot stays.
        Assert.Equal(sameEpisode * layout.Pitch, EpisodeSeasonWindow.OffsetDelta(0, sameEpisode, layout.Pitch));
    }

    [Fact]
    public void PM_Series_6_WindowEvictsBeyondFiveAndSkipsLoadedEmptySeasons()
    {
        int[] counts = [3, 3, 3, 0, 3, 3, 3, -1];
        Assert.Equal(new EpisodeSeasonWindow(0, 5, 0, 5), EpisodeSeasonWindow.Plan(counts, 1));
        var moved = EpisodeSeasonWindow.Plan(counts, 5);
        Assert.Equal(new EpisodeSeasonWindow(3, 8, 3, 7), moved);
        Assert.False(moved.Wants(2));
        Assert.Null(moved.FetchLeft);
        Assert.Equal(7, moved.FetchRight);
        Assert.Equal(1, EpisodeSeasonWindow.SeasonAt(counts.AsSpan(3, 4), 0));
    }
}
