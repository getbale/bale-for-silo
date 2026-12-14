using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

public class RustLandingItemsTests
{
    private static MediaCard Card(string id, string type = "movie") => new(id, type, id + ": the sequel", null,
        new Uri($"https://art.example/{id}.jpg"), new Uri($"https://art.example/{id}-wide.jpg"), null, "Overview " + id, null,
        null, null, null, null, [], null, "Pilot", null);

    private static MediaRow Row(string id, CardShape shape, params MediaCard[] cards) =>
        new(id, "Row " + id, "recently_added", false, shape, cards);

    private static IReadOnlyList<RustGridBadge> NoBadges(MediaCard card) => Array.Empty<RustGridBadge>();

    [Fact]
    public void ARowEndsInExploreAllWhenItOffersItAndThatCardKeepsTheLastHero()
    {
        var row = Row("r", CardShape.Poster, Card("a"), Card("b")) with { ExploreSource = new("r", "Row r") };
        var landing = RustLandingItems.Row(row, NoBadges);
        Assert.Equal(3, landing.Cards.Count);
        Assert.True(landing.Cards[2].Explore);
        Assert.Equal(BrowseFocus.ExploreAllKey, landing.Cards[2].Item.Id);
        Assert.Null(landing.Cards[2].Item.Picture);
        Assert.Same(landing.Cards[1].Hero, landing.Cards[2].Hero);
        Assert.Equal(2, RustLandingItems.Row(row with { ExploreSource = null }, NoBadges).Cards.Count);
    }

    [Fact]
    public void PictureKeysAreTheArtworkAndTheHeroFollowsCompactHeroLayer()
    {
        var episode = Card("e", "episode");
        var landing = RustLandingItems.Row(Row("cw", CardShape.Landscape, episode), NoBadges);
        Assert.True(landing.Wide);
        var card = landing.Cards[0];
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
        var row = RustLandingItems.Row(Row("r", CardShape.Poster, Card("a"), Card("b")), NoBadges);
        var card = row.Cards[1];
        var restored = row with
        {
            Column = 1, Slot = 1,
            Cards = [row.Cards[0], card with
            {
                Item = card.Item with { Picture = "poster?new" },
                Hero = card.Hero with { Logo = "logo?new", Backdrop = "backdrop?new" },
            }],
        };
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
        var row = Row("r", CardShape.Poster, Card("a")) with { ExploreSource = new("r", "Row r") };
        using var json = JsonDocument.Parse(RustLandingItems.Json([RustLandingItems.Row(row, NoBadges)], null,
            CardOverlayPreset.Classic));
        var root = json.RootElement;
        Assert.Equal(JsonValueKind.Null, root.GetProperty("badge_style").ValueKind);
        var first = root.GetProperty("rows")[0];
        Assert.Equal("Row r", first.GetProperty("title").GetString());
        Assert.Equal("poster", first.GetProperty("shape").GetString());
        var card = first.GetProperty("cards")[0];
        Assert.Equal("a", card.GetProperty("id").GetString());
        Assert.Equal("A", card.GetProperty("hero").GetProperty("title").GetString());
        Assert.Equal(JsonValueKind.Array, card.GetProperty("hero").GetProperty("ratings").ValueKind);
        Assert.True(first.GetProperty("cards")[1].GetProperty("explore").GetBoolean());

        using var hero = JsonDocument.Parse(RustLandingItems.HeroJson("a", RustLandingItems.Hero(Card("a"))));
        Assert.Equal("a", hero.RootElement.GetProperty("id").GetString());
        Assert.Equal(JsonValueKind.String, hero.RootElement.GetProperty("details").ValueKind);
    }

    [Fact]
    public void FocusComesBackToTheRememberedCardOrExploreAll()
    {
        var rows = new[]
        {
            Row("a", CardShape.Poster, Card("a1"), Card("a2")),
            Row("b", CardShape.Poster, Card("b1"), Card("b2"), Card("b3")) with { ExploreSource = new("b", "Row b") },
        };
        var target = RustLandingItems.Target(rows, 1, 2);
        Assert.Equal(new BrowseReturnTarget("b", "b3", 1, 2), target);
        // The row moved up and gained a card in front: focus follows the card.
        var after = new[] { rows[1] with { Cards = [Card("b0"), .. rows[1].Cards] } };
        Assert.Equal((0, 3), RustLandingItems.Focus(after, target));
        var explore = RustLandingItems.Target(rows, 1, 3);
        Assert.Equal(BrowseFocus.ExploreAllKey, explore!.ItemId);
        Assert.Null(RustLandingItems.Target(rows, 0, 2));
        Assert.Null(RustLandingItems.Focus(rows, null));
    }

    [Fact]
    public void ASplitTitleGivesItsSubtitleAndOnlyWideRowsCarryTheirOwnBadgeStyle()
    {
        var hero = RustLandingItems.Hero(Card("a"));
        Assert.Equal("A", hero.Title);
        Assert.Equal("THE SEQUEL", hero.Subtitle);
        var poster = new CardOverlayMetrics(0.5, 10, 4, 2, 1, 3, 2, 8, 2, 700, 100, true, false, false);
        var wide = poster with { FontSize = 14 };
        using var json = JsonDocument.Parse(RustLandingItems.Json(
            [RustLandingItems.Row(Row("p", CardShape.Poster, Card("p")), NoBadges),
                RustLandingItems.Row(Row("w", CardShape.Landscape, Card("w")), NoBadges)],
            poster, CardOverlayPreset.Pill, wide));
        var rows = json.RootElement.GetProperty("rows");
        Assert.False(rows[0].TryGetProperty("badge_style", out _));
        Assert.Equal(14, rows[1].GetProperty("badge_style").GetProperty("font_size").GetDouble());
        Assert.Equal("THE SEQUEL", rows[0].GetProperty("cards")[0].GetProperty("hero").GetProperty("subtitle").GetString());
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
