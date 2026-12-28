using Bale.Core.Api.Models;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// A local extra of the Trailers &amp; More cards in Bale's player (TvDetailTrailersSection.kt, TvItemDetailScreen.kt:1448-1466).
/// What a card starts is decided in native/bale-core/src/catalog/title/trailers.rs, which also has its tests.
/// </summary>
public class TrailerLaunchTests
{
    /// <summary>Bale's player never takes a series or a season: the page asks this first
    /// (native/bale-app/src/title_page/tests/plays.rs).</summary>
    [Theory]
    [InlineData("series", true)]
    [InlineData("season", true)]
    [InlineData("extra", false)]
    [InlineData("episode", false)]
    public void ASeriesOrSeasonIsNoExtraToStart(string type, bool playsEpisodes) =>
        Assert.Equal(playsEpisodes, (Extra("1") with { Type = type }).PlaysEpisodes);

    [Fact]
    public async Task TheExtrasOwnDetailCarriesItsTypeSeriesAndFiles()
    {
        var detail = await TitleTestSupport.LoadedAsync(new CatalogItemDetail
        {
            ContentId = "local-1", Type = "extra", Title = "Making Of", SeriesId = "series-tvdb-1", SeriesTitle = " Example Show ",
            Versions = [new FileVersion { FileId = "5" }],
        });
        Assert.Equal("extra", detail.Type);
        Assert.Equal("Making Of", detail.Title);
        Assert.Equal("Example Show", detail.SeriesTitle);
        Assert.True(detail.Files.Has("5"));
        // A movie carries no series title.
        Assert.Null((await TitleTestSupport.LoadedAsync(new CatalogItemDetail { ContentId = "m", Type = "movie", SeriesTitle = " " })).SeriesTitle);
    }

    private static ItemDetail Extra(params string[] fileIds) => TitleTestSupport.Title(new()
    {
        ContentId = "x", Type = "extra", Title = "Behind the Scenes", Versions = fileIds.Select(id => new FileVersion { FileId = id }).ToList(),
    });
}
