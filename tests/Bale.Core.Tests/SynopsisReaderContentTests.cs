using Bale.Core.Browse;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

public class SynopsisReaderContentTests
{
    private static readonly DisplayRating Rating = new("tmdb", "TMDB", "7.5");

    private static readonly MediaCard Card = new(
        "1", "movie", "Title", null, null, null, null, "Card overview.\nSecond paragraph.", null, null, null, null, null,
        [], null, null, null)
    {
        CompactMetadata = new("PG", ["2026", "1h 30m"], [Rating], ["Movie", "Genre A", "Genre B"]),
    };

    private static readonly ItemDetail Detail = new(
        "1", "movie", "Title", null, null, null, " Tagline ", "Detail overview.", ["Movie", "Genre A", "Genre B"], "PG",
        ["2026", "1h 30m"], [], null, [], null, "1", null, null, new(false, false, false), Ratings: [Rating]);

    // The reader draws no rating boxes, so it names each shown score's source as plain text ("TMDB 7.5").
    [Fact]
    public void CardReaderUsesExistingEditorialAndAddsTheTagline()
    {
        Assert.Equal(new("Title", "2026 · 1h 30m · PG · Genre A · Genre B · TMDB 7.5", "Tagline", "Card overview.\nSecond paragraph."),
            SynopsisReaderContent.FromCard(Card, Detail));
    }

    [Fact]
    public void DetailReaderUsesTheHeroFactsOrderWithSeasonCount()
    {
        var series = Detail with { Type = "series", Facts = ["2026", "2 Seasons"], SourceTokens = ["TV Show", "Genre A"] };
        Assert.Equal("2026 · 2 Seasons · PG · Genre A · TMDB 7.5", SynopsisReaderContent.FromDetail(series).Facts);
    }

    [Fact]
    public void CardReaderFillsMissingOverviewAndFactsFromDetail()
    {
        var card = Card with { Overview = " ", CompactMetadata = null };
        Assert.Equal(SynopsisReaderContent.FromDetail(Detail), SynopsisReaderContent.FromCard(card, Detail));
        Assert.Equal(new("Title", null, null, null), SynopsisReaderContent.FromCard(card));
    }

    [Fact]
    public void CardReaderAddsSeasonCountRatingAndMissingGenreToPartialFacts()
    {
        var card = Card with
        {
            Type = "series",
            CompactMetadata = new(null, ["2025"], [], ["TV Show", "Genre A"]),
        };
        var detail = Detail with
        {
            Type = "series",
            Facts = ["2026", "2 Seasons"],
            SourceTokens = ["TV Show", "Genre A", "Genre B"],
        };

        Assert.Equal("2025 · 2 Seasons · PG · Genre A · Genre B · TMDB 7.5", SynopsisReaderContent.FromCard(card, detail).Facts);
        Assert.Equal("2025 · Genre A · TMDB 7.5", SynopsisReaderContent.FromCard(card, detail, fillPartialFacts: false).Facts);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void CardReaderReplacesTheCardRatingsWhenDetailLoads(bool fillPartialFacts)
    {
        var detail = Detail with { Ratings = [new("rt_critic", "RT", "95%")] };
        Assert.Equal("2026 · 1h 30m · PG · Genre A · Genre B · RT 95%",
            SynopsisReaderContent.FromCard(Card, detail, fillPartialFacts).Facts);
        Assert.Equal("2026 · 1h 30m · PG · Genre A · Genre B",
            SynopsisReaderContent.FromCard(Card, detail with { Ratings = [] }, fillPartialFacts).Facts);
    }

    [Fact]
    public void CardReaderInsertsMissingYearAndKeepsTheExistingRuntime()
    {
        var card = Card with { CompactMetadata = new("PG", ["50 min"], [Rating], ["Movie"]) };
        Assert.Equal("2026 · 50 min · PG · Genre A · Genre B · TMDB 7.5", SynopsisReaderContent.FromCard(card, Detail).Facts);
    }

    [Fact]
    public void EpisodeReaderUsesTheEpisodeTitleAndNeverBorrowsASeriesTagline()
    {
        var series = Detail with { Type = "series", Title = "Series" };
        var episode = Detail with { Type = "episode", Title = "Series", Subtitle = "Episode", Tagline = null };
        var card = Card with { Type = "episode", Title = "Series", EpisodeTitle = "Episode", Overview = "Episode overview." };
        var fromCard = SynopsisReaderContent.FromCard(card, episode);
        Assert.Equal("Episode", fromCard.Title);
        Assert.Equal("Episode overview.", fromCard.Synopsis);

        var fromDetail = SynopsisReaderContent.FromDetail(series, routedEpisode: episode);
        Assert.Equal("Episode", fromDetail.Title);
        Assert.Null(fromDetail.Tagline);
        Assert.Equal(episode.Overview, fromDetail.Synopsis);
    }
}
