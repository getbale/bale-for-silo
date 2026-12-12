using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

public class RustDetailItemsTests
{
    private static ItemDetail Movie(double? resume = null, bool onList = false, params CastMember[] cast) =>
        new("m", "movie", "Movie: Part Two", null, new Uri("https://art.example/logo.png"), new Uri("https://art.example/back.jpg"),
            null, "Overview", [], null, [], [], "Directed by X", cast, null, "m", null, resume, new(onList, false, false), [])
        {
            DurationSeconds = 6000,
        };

    [Fact]
    public void AFreshMovieHasPlayWatchlistAndMore()
    {
        var actions = RustDetailItems.Actions(Movie(), hasTrailer: false);
        Assert.Equal(["play", "watchlist", "more"], actions.Select(action => action.Kind));
        Assert.Equal("Play", actions[0].Label);
        Assert.Null(actions[0].Detail);
        Assert.Null(actions[0].Progress);
        Assert.False(actions[1].On);
    }

    [Fact]
    public void AStartedMovieResumesWithItsTimeLeftAndOffersStartOverAndTheTrailer()
    {
        var actions = RustDetailItems.Actions(Movie(resume: 1500, onList: true), hasTrailer: true);
        Assert.Equal(["play", "restart", "trailer", "watchlist", "more"], actions.Select(action => action.Kind));
        Assert.Equal("Resume", actions[0].Label);
        Assert.Equal("75 min left", actions[0].Detail);
        Assert.Equal(0.25, actions[0].Progress);
        Assert.Equal("Start Over", actions[1].Label);
        Assert.True(actions[3].On);
    }

    [Fact]
    public void TheJsonCarriesTheHeroActionsAndCastRolesAndDropsEmptySections()
    {
        var detail = Movie(null, false, new CastMember("Ann", "Pilot", new Uri("https://art.example/ann.jpg")) { PersonId = "p1" },
            new CastMember("Bob", null, null));
        var hero = RustDetailItems.Hero(detail, "Directed by X");
        var sections = new[]
        {
            RustDetailItems.Cast(detail),
            RustDetailItems.Posters("Related Movies", [], _ => Array.Empty<RustGridBadge>()),
        };
        using var json = JsonDocument.Parse(RustDetailItems.Json(hero, RustDetailItems.Actions(detail, false), sections, null,
            CardOverlayPreset.Classic));
        var root = json.RootElement;
        Assert.Equal("MOVIE", root.GetProperty("hero").GetProperty("title").GetString());
        Assert.Equal("PART TWO", root.GetProperty("hero").GetProperty("subtitle").GetString());
        Assert.Equal("https://art.example/back.jpg", root.GetProperty("hero").GetProperty("backdrop").GetString());
        Assert.Equal("play", root.GetProperty("actions")[0].GetProperty("kind").GetString());
        var only = Assert.Single(root.GetProperty("sections").EnumerateArray());
        Assert.Equal("cast", only.GetProperty("shape").GetString());
        Assert.Equal("2", only.GetProperty("count").GetString());
        var cards = only.GetProperty("cards");
        Assert.Equal("p1", cards[0].GetProperty("id").GetString());
        Assert.Equal("Ann", cards[0].GetProperty("title").GetString());
        Assert.Equal("Pilot", cards[0].GetProperty("role").GetString());
        Assert.Equal("cast:1", cards[1].GetProperty("id").GetString());
        Assert.Equal("", cards[1].GetProperty("role").GetString());
    }
}
