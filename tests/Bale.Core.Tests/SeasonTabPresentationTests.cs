using Bale.Core.Api.Models;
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
    public async Task UsesTheSeasonRollup(long total, long? watched, long? unplayed, bool played,
        string label, string accessibleCount, double fraction)
    {
        var season = new Season
        {
            SeasonNumber = 1,
            EpisodeCount = total,
            UserData = new WatchRollup { Played = played, WatchedCount = watched, UnplayedCount = unplayed },
        };
        using var server = TitleTestSupport.InOrder(TitleTestSupport.Json(new SeasonCollection { Items = [season] }));
        using var client = GridFeedTests.SignedIn(server);

        var tab = Assert.Single(await client.Detail.SeasonsAsync("show")).Tab;
        Assert.Equal(new RustSeasonTab("Season 1", label, fraction, accessibleCount), tab);
    }
}
