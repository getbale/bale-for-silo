using Bale.Core.Detail;

namespace Bale.Core.Tests;

public sealed class SeasonTabPresentationTests
{
    [Theory]
    [InlineData(8, 2, 6, false, "6 left", "6 episodes left", .25)]
    [InlineData(4, 3, 1, false, "1 left", "1 episode left", .75)]
    [InlineData(1, 0, 1, false, "1 episode", "1 episode", 0)]
    [InlineData(8, 0, 8, false, "8 episodes", "8 episodes", 0)]
    [InlineData(8, 8, 0, true, "8 episodes", "8 episodes", 0)]
    [InlineData(8, 8, 0, false, "8 episodes", "8 episodes", 0)]
    [InlineData(8, null, null, false, "8 episodes", "8 episodes", 0)]
    [InlineData(8, 2, null, false, "6 left", "6 episodes left", .25)]
    [InlineData(0, 2, 1, false, "1 left", "1 episode left", 0)]
    [InlineData(0, null, null, false, "0 episodes", "0 episodes", 0)]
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
