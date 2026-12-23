using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

public class RustLandingItemsTests
{
    private static MediaCard Card(string id, string type = "movie") => new(id, type, id + ": the sequel", null,
        new Uri($"https://art.example/{id}.jpg"), new Uri($"https://art.example/{id}-wide.jpg"), null, "Overview " + id, null,
        null, null, null, null, [], null, "Pilot", null);

    [Fact]
    public void PictureKeysAreTheArtworkAndTheHeroFollowsCompactHeroLayer()
    {
        var card = Card("e", "episode");
        Assert.Equal("https://art.example/e.jpg", RustGridItemsReference.Item(card, []).Picture);
        var hero = RustLandingItems.Hero(card);
        Assert.Equal("https://art.example/e-wide.jpg", hero.Backdrop);
        Assert.Null(hero.Logo);
        // The no-logo title treatment: the part before the subtitle, upper case.
        Assert.Equal("E", hero.Title);
        Assert.Equal("Pilot · Overview e", hero.Synopsis);
    }

    [Fact]
    public void MetadataTextsDropGenresDownToTheFirst()
    {
        var metadata = new HeroMetadata("PG", ["2024", "2h"], [], ["Movie", "Drama", "Comedy", "Crime"]);
        var texts = RustLandingItems.MetadataTexts(metadata);
        Assert.Equal(3, texts.Count);
        Assert.Equal(LayoutV2Editorial.Metadata(metadata), texts[0]);
        Assert.Equal(LayoutV2Editorial.Metadata(metadata, 2), texts[1]);
        Assert.Equal(LayoutV2Editorial.Metadata(metadata, 1), texts[2]);
        Assert.Empty(RustLandingItems.MetadataTexts(null));
    }

    [Fact]
    public void ScoresBecomeBoxesWithTheirSourceColoursAndWidthSample()
    {
        var metadata = new HeroMetadata(null, [], [new DisplayRating("imdb", "IMDb", "10.0"), new("tmdb", "TMDB", "7.1"),
            new("trakt", "Trakt", "80%")], []);
        var ratings = RustLandingItems.Ratings(metadata);
        Assert.Equal(2, ratings.Count);
        Assert.Equal("10", ratings[0].Text);
        Assert.Equal("4.4", ratings[0].Sample);
        var colors = Layout.LayoutColors.Rating("imdb");
        Assert.Equal(colors.Fill, ratings[0].Fill);
        Assert.Equal(colors.Ink, ratings[0].Ink);
    }

    [Fact]
    public void TheJsonHasTheShapeTheDllReads()
    {
        using var hero = JsonDocument.Parse(RustLandingItems.HeroJson("a", RustLandingItems.Hero(Card("a"))));
        Assert.Equal("a", hero.RootElement.GetProperty("id").GetString());
        Assert.Equal(JsonValueKind.String, hero.RootElement.GetProperty("details").ValueKind);
    }

    [Fact]
    public void ASplitTitleGivesItsSubtitle()
    {
        var hero = RustLandingItems.Hero(Card("a"));
        Assert.Equal("A", hero.Title);
        Assert.Equal("THE SEQUEL", hero.Subtitle);
    }

    [Fact]
    public void AScoreCarriesTheEndOfItsInk()
    {
        var rating = new RustLandingRating("8.1", null, 1, 2, 3, 4);
        var hero = RustLandingItems.Hero(Card("a")) with { Ratings = [rating] };
        using var json = JsonDocument.Parse(RustLandingItems.HeroJson("a", hero));
        var score = json.RootElement.GetProperty("ratings")[0];
        Assert.Equal(2u, score.GetProperty("ink").GetUInt32());
        Assert.Equal(4u, score.GetProperty("ink_to").GetUInt32());
    }

    [Fact]
    public void TheCreditGoesWithTheDetailsLineSoItCanGiveWay()
    {
        var hero = RustLandingItems.Hero(Card("a")) with { Details = "Starring A, B, C · 5.1 · 4K", Credit = RustLandingItems.CreditPart("Starring A, B, C") };
        using var json = JsonDocument.Parse(RustLandingItems.HeroJson("a", hero));
        Assert.Equal("Starring A, B, C", json.RootElement.GetProperty("credit").GetString());
        Assert.Equal(string.Empty, RustLandingItems.CreditPart("  "));
        Assert.Equal(string.Empty, RustLandingItems.Hero(Card("a")).Credit);
    }
}
