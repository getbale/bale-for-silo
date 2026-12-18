using Bale.Core.Detail;
using Xunit;

namespace Bale.Core.Tests;

/// <summary>ui-pages B.1 "Other item types" (decisions #42): every type's layout and what its Detail offers.</summary>
public sealed class DetailRoutingTests
{
    [Theory]
    [InlineData("series", false)]
    [InlineData("season", false)]
    [InlineData("episode", false)]
    [InlineData(" EPISODE ", false)]
    [InlineData("movie", true)]
    [InlineData("audiobook", true)]
    [InlineData("audiobooks", true)]
    [InlineData("video", true)]
    [InlineData("music", true)]
    [InlineData("books", true)]
    [InlineData("unknown", true)]
    [InlineData("", true)]
    [InlineData(null, true)]
    public void EveryTypeButSeriesSeasonsAndEpisodesLaysOutAsAMovie(string? type, bool movie)
    {
        Assert.Equal(movie, DetailRouting.LaysOutAsMovie(type));
        Assert.Equal(!movie, DetailRouting.KeepsSeriesLayout(type));
    }

    /// <summary>The C# Detail page per type: Play, supporting sections, the collections row.</summary>
    [Theory]
    [InlineData("movie", true, true, true)]
    [InlineData("series", true, true, true)]
    [InlineData("season", true, true, false)]
    [InlineData("episode", true, false, false)]
    [InlineData("audiobook", false, false, false)]
    [InlineData("audiobooks", false, false, false)]
    [InlineData("video", true, true, false)]
    [InlineData("music", true, true, false)]
    [InlineData("books", true, true, false)]
    [InlineData("unknown", true, true, false)]
    public void EachTypeOffersWhatTheCSharpDetailPageOffered(string type, bool play, bool sections, bool collections)
    {
        var detail = Detail(type);
        Assert.Equal(play, Playability.CanPlay(detail.Type));
        Assert.Equal(sections, DetailRouting.ShowsDetailSupportingSections(detail));
        Assert.Equal(collections, ItemCollections.Asks(detail.Type));
    }

    [Theory]
    [InlineData("episode", "series-1", 2L, true, true)]
    [InlineData("episode", "series-1", 0L, true, false)]
    [InlineData("episode", "series-1", null, true, false)]
    [InlineData("season", "series-1", 2L, true, false)]
    [InlineData("episode", " ", 2L, false, false)]
    [InlineData("episode", null, 2L, false, false)]
    [InlineData("movie", "series-1", 2L, false, false)]
    [InlineData("video", "series-1", 2L, false, false)]
    public void GoToSeriesAndSeasonShowOnAStandaloneEpisodeOrSeason(string type, string? seriesId, long? season, bool series,
        bool seasonRow)
    {
        var detail = Detail(type) with { SeriesId = seriesId, SeasonNumber = season };
        Assert.Equal(series, DetailRouting.ShowsGoToSeries(detail));
        Assert.Equal(seasonRow, DetailRouting.ShowsGoToSeason(detail));
    }

    private static ItemDetail Detail(string type) => new(
        ContentId: "id-1",
        Type: type,
        Title: "Title",
        Subtitle: null,
        LogoUrl: null,
        BackdropUrl: null,
        Tagline: null,
        Overview: null,
        SourceTokens: [],
        ContentRating: null,
        Facts: [],
        QualityBadges: [],
        CreditLine: null,
        Cast: [],
        SeriesId: null,
        PlayTargetId: "id-1",
        PlaySeasonNumber: null,
        ResumeSeconds: null,
        Flags: new ItemFlags(false, false, false),
        Ratings: []);
}
