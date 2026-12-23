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

    private static RustLandingCard Shown(MediaCard card) => new(RustGridItemsReference.Item(card, []), RustLandingItems.Hero(card));

    [Fact]
    public void PictureKeysAreTheArtworkAndTheHeroFollowsCompactHeroLayer()
    {
        var card = Shown(Card("e", "episode"));
        Assert.Equal("https://art.example/e.jpg", card.Item.Picture);
        Assert.Equal("https://art.example/e-wide.jpg", card.Hero.Backdrop);
        Assert.Null(card.Hero.Logo);
        // The no-logo title treatment: the part before the subtitle, upper case.
        Assert.Equal("E", card.Hero.Title);
        Assert.Equal("Pilot · Overview e", card.Hero.Synopsis);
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
    public void ReturnSendsRailPositionsAndStablePictureKeysTogether()
    {
        var card = Shown(Card("b"));
        var restored = new RustLandingRow("Row r", [Shown(Card("a")), new(card.Item with { Picture = "poster?new" },
            card.Hero with { Logo = "logo?new", Backdrop = "backdrop?new" })], Column: 1, Slot: 1);
        using var json = JsonDocument.Parse(RustLandingItems.Json([restored], null, CardOverlayPreset.Classic,
            pictureKey: url => url.Split('?')[0]));
        var rail = json.RootElement.GetProperty("rows")[0];
        Assert.Equal(1, rail.GetProperty("column").GetInt32());
        Assert.Equal(1, rail.GetProperty("slot").GetInt32());
        var shown = rail.GetProperty("cards")[1];
        Assert.Equal("poster", shown.GetProperty("picture").GetString());
        Assert.Equal("logo", shown.GetProperty("hero").GetProperty("logo").GetString());
        Assert.Equal("backdrop", shown.GetProperty("hero").GetProperty("backdrop").GetString());
    }

    [Fact]
    public void TheJsonHasTheShapeTheDllReads()
    {
        using var json = JsonDocument.Parse(RustLandingItems.Json([new("Row r", [Shown(Card("a"))])], null, CardOverlayPreset.Classic));
        var root = json.RootElement;
        Assert.Equal(JsonValueKind.Null, root.GetProperty("badge_style").ValueKind);
        var first = root.GetProperty("rows")[0];
        Assert.Equal("Row r", first.GetProperty("title").GetString());
        Assert.Equal("poster", first.GetProperty("shape").GetString());
        var card = first.GetProperty("cards")[0];
        Assert.Equal("a", card.GetProperty("id").GetString());
        Assert.Equal("A", card.GetProperty("hero").GetProperty("title").GetString());
        Assert.Equal(JsonValueKind.Array, card.GetProperty("hero").GetProperty("ratings").ValueKind);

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
        using var json = JsonDocument.Parse(RustLandingItems.Json([new("Row p", [Shown(Card("p"))])], null, CardOverlayPreset.Pill));
        Assert.Equal("THE SEQUEL", json.RootElement.GetProperty("rows")[0].GetProperty("cards")[0].GetProperty("hero").GetProperty("subtitle").GetString());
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
