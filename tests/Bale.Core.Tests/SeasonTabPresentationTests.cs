using Bale.Core.Detail;

namespace Bale.Core.Tests;

public sealed class SeasonTabPresentationTests
{
    [Theory]
    [InlineData(8L, 2L, 6L, false, "6 left", "6 episodes left", .25)]
    [InlineData(4L, 3L, 1L, false, "1 left", "1 episode left", .75)]
    [InlineData(1L, 0L, 1L, false, "1 episode", "1 episode", 0)]
    [InlineData(8L, 0L, 8L, false, "8 episodes", "8 episodes", 0)]
    [InlineData(8L, 8L, 0L, true, "8 episodes", "8 episodes", 0)]
    [InlineData(8L, 8L, 0L, false, "8 episodes", "8 episodes", 0)]
    [InlineData(8L, null, null, false, "8 episodes", "8 episodes", 0)]
    [InlineData(8L, 2L, null, false, "6 left", "6 episodes left", .25)]
    [InlineData(0L, 2L, 1L, false, "1 left", "1 episode left", 0)]
    [InlineData(0L, null, null, false, "0 episodes", "0 episodes", 0)]
    public void UsesTheSeasonRollup(long total, long? watched, long? unplayed, bool played,
        string label, string accessibleCount, double fraction)
    {
        var season = new SeasonChoice(1, "Season 1", total)
        {
            Played = played,
            WatchedCount = watched,
            UnplayedCount = unplayed,
        };

        Assert.Equal(new SeasonTabPresentation(label, accessibleCount, fraction), SeasonTabPresentation.For(season));
    }
}
