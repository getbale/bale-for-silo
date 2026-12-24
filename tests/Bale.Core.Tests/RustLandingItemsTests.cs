using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>What a landing's hero learns from its title's detail. What the card alone gives it is Rust's (catalog/hero.rs).</summary>
public class RustLandingItemsTests
{
    private static readonly MediaCard Card = new("a", "movie", "A Title", null, null, null, null, "Overview", null, null, null, null, null, [], null,
        null, null)
    {
        CompactMetadata = new("PG", ["2024", "2h"], [new("tmdb", "TMDB", "7.1")], ["Movie", "Drama"]),
        OverlayResolution = "2160p",
        OverlayAudioChannels = "5.1",
    };

    private static readonly ItemDetail Detail = new("a", "movie", "A Title", null, null, null, null, null, ["Movie", "Comedy"], "R", ["2023", "1h"],
        [], "Directed by A", [], null, "a", null, null, new(false, false, false), Ratings: [new("imdb", "IMDb", "8.1")]);

    [Fact]
    public void TheDetailBringsItsRatingsAndCreditAndTheCardKeepsItsFacts()
    {
        var hero = RustLandingItems.Enriched(Card, Detail);
        Assert.Equal(["2024 · 2h · PG · Drama"], hero.Metadata);
        Assert.Equal(["8.1"], hero.Ratings.Select(rating => rating.Text));
        Assert.Equal(("Directed by A · 5.1 · 4K", "Directed by A"), (hero.Details, hero.Credit));
        Assert.Empty(RustLandingItems.Enriched(Card with { CompactMetadata = null }, Detail).Metadata);
    }

    [Fact]
    public void AnEpisodeShowsItsSeriesCreditAndRatingChipWithItsOwnScores()
    {
        var card = Card with { Type = "episode", CompactMetadata = null };
        var episode = Detail with { Type = "episode", CompactEpisodeFacts = ["Jan 5, 2024", "52 min"], CreditLine = "Directed by B", Genres = ["Mystery"] };
        var alone = RustLandingItems.Enriched(card, episode);
        Assert.Equal(["Jan 5, 2024 · 52 min · R · Mystery"], alone.Metadata);
        Assert.Equal("Directed by B", alone.Credit);

        var series = Detail with { Type = "series", ContentRating = "TV-MA", CreditLine = "Starring C", Genres = ["Comedy", "Crime"], Ratings = [new("tmdb", "TMDB", "9.9")] };
        var hero = RustLandingItems.Enriched(card, episode, series);
        Assert.Equal(["Jan 5, 2024 · 52 min · TV-MA · Comedy · Crime", "Jan 5, 2024 · 52 min · TV-MA · Comedy"], hero.Metadata);
        Assert.Equal(["8.1"], hero.Ratings.Select(rating => rating.Text));
        Assert.Equal(("Starring C · 5.1 · 4K", "Starring C"), (hero.Details, hero.Credit));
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
        using var hero = JsonDocument.Parse(RustLandingItems.HeroJson("a", RustLandingItems.Enriched(Card, Detail)));
        Assert.Equal(["id", "metadata", "ratings", "details", "credit"], hero.RootElement.EnumerateObject().Select(member => member.Name));
        Assert.Equal("a", hero.RootElement.GetProperty("id").GetString());
        Assert.Equal(JsonValueKind.String, hero.RootElement.GetProperty("details").ValueKind);
    }

    [Fact]
    public void AScoreCarriesTheEndOfItsInk()
    {
        var rating = new RustLandingRating("8.1", null, 1, 2, 3, 4);
        var hero = RustLandingItems.Enriched(Card, Detail) with { Ratings = [rating] };
        using var json = JsonDocument.Parse(RustLandingItems.HeroJson("a", hero));
        var score = json.RootElement.GetProperty("ratings")[0];
        Assert.Equal(2u, score.GetProperty("ink").GetUInt32());
        Assert.Equal(4u, score.GetProperty("ink_to").GetUInt32());
    }

    [Fact]
    public void TheCreditGoesWithTheDetailsLineSoItCanGiveWay()
    {
        using var json = JsonDocument.Parse(RustLandingItems.HeroJson("a", RustLandingItems.Enriched(Card, Detail with { CreditLine = "Starring A, B, C" })));
        Assert.Equal("Starring A, B, C · 5.1 · 4K", json.RootElement.GetProperty("details").GetString());
        Assert.Equal("Starring A, B, C", json.RootElement.GetProperty("credit").GetString());
        Assert.Equal(string.Empty, RustLandingItems.CreditPart("  "));
        Assert.Equal(string.Empty, RustLandingItems.Enriched(Card, Detail with { CreditLine = null }).Credit);
    }
}
