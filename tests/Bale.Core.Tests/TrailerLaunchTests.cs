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
    [Fact]
    public void AnExtraStartsOnItsOwnFileWhileItsDetailListsIt()
    {
        Assert.Equal(new PlaybackSelection("2"), Extra("1", "2").Files.Launch(auto: null, "2"));
        // resolveTvPlaybackStartSelection: a file the detail no longer lists falls back to the usual choice.
        Assert.Equal(PlaybackSelection.Auto, Extra("1").Files.Launch(auto: null, "2"));
        Assert.Equal(PlaybackSelection.Auto, Extra("1", "2").Files.Launch(auto: null, fileId: null));
    }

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
    public void AnExtraPlaysFromItsStartAndSavesNoTrackPreference()
    {
        // isExplicitStartOver: neither the extra's saved position nor the resume rewind applies.
        Assert.True(PlaybackStartPosition.IsExplicitStartOver(0.0));
        Assert.Equal(0.0, PlaybackStartPosition.ForStartRequest(0.0, detailPosition: 600));
        // A series' extra names its series (silo-server buildExtraItemDetail), but a pick in its player is saved for
        // neither the series nor the extra.
        Assert.Null(PlayerTrackPreferences.OwnerId(Extra("1") with { SeriesId = "series-tvdb-1", SeriesTitle = "Example Show" }));
        Assert.Null(PlayerTrackPreferences.OwnerId(Extra("1")));
    }

    [Fact]
    public void ThePlayerEyebrowNamesASeriesExtrasSeriesAndAFilmExtrasYear()
    {
        // tvPlayerEyebrow: a series title wins (no episode code on an extra); a film's extra is no "MOVIE".
        Assert.Equal("EXAMPLE SHOW", PlaybackControlsText.Eyebrow(Extra("1") with { SeriesId = "s", SeriesTitle = "Example Show", Year = 2022 }));
        Assert.Equal("2019", PlaybackControlsText.Eyebrow(Extra("1") with { Year = 2019 }));
        Assert.Null(PlaybackControlsText.Eyebrow(Extra("1")));
        Assert.Equal("Behind the Scenes", PlaybackControlsText.Title(Extra("1")));
    }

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
        Assert.Equal(new PlaybackSelection("5"), detail.Files.Launch(auto: null, "5"));
        // A movie carries no series title.
        Assert.Null((await TitleTestSupport.LoadedAsync(new CatalogItemDetail { ContentId = "m", Type = "movie", SeriesTitle = " " })).SeriesTitle);
    }

    private static ItemDetail Extra(params string[] fileIds) => TitleTestSupport.Title(new()
    {
        ContentId = "x", Type = "extra", Title = "Behind the Scenes", Versions = fileIds.Select(id => new FileVersion { FileId = id }).ToList(),
    });
}
