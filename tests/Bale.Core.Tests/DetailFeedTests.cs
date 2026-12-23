using System.Net;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

public class DetailFeedTests
{
    private static CatalogItemDetail Series() => new()
    {
        ContentId = "series-1",
        Type = "series",
        Title = "South Park",
        Year = 1997,
        SeasonCount = 29,
        Genres = ["Comedy", "Animation", "Satire"],
        ContentRating = "TV-MA",
        Cast =
        [
            new CastCredit { Name = "Trey Parker", Character = "Stan Marsh|Eric Cartman" },
            new CastCredit { Name = "Matt Stone", Character = "Kyle" },
            new CastCredit { Name = "Trey Parker", Character = "Randy" },
            new CastCredit { Name = "Isaac Hayes", Character = "Chef" },
            new CastCredit { Name = "Mona Marshall" },
        ],
    };

    [Fact]
    public void SeriesReadsLikeAndroidTv()
    {
        var series = Series();

        Assert.Equal(["TV Show", "Comedy", "Animation"], DetailFeed.SourceTokens(series));
        Assert.Equal(["1997", "29 Seasons"], DetailFeed.Facts(series));
        Assert.Equal("Starring Trey Parker, Matt Stone, Isaac Hayes", DetailFeed.StarringCredit(series));
        Assert.Equal("Stan Marsh", DetailFeed.FirstRole(series.Cast![0].Character));
    }

    [Fact]
    public void MovieShowsRuntimeQualityAndDirector()
    {
        var movie = new CatalogItemDetail
        {
            Type = "movie",
            Year = 2026,
            Runtime = 79,
            Genres = ["Documentary"],
            Crew = [new CrewCredit { Name = "Producer P", Job = "Producer" }, new CrewCredit { Name = "Jane Doe", Job = "Director" }],
        };

        Assert.Equal(["Movie", "Documentary"], DetailFeed.SourceTokens(movie));
        Assert.Equal(["2026", "1h 19m"], DetailFeed.Facts(movie));
        Assert.Equal("Directed by Jane Doe", DetailFeed.DirectorCredit(movie));
        Assert.Equal(["HD", "5.1"], DetailFeed.QualityBadges(new CatalogItemOverlay { Resolution = "1080p", AudioChannels = "5.1" }));
        Assert.Equal(["4K", "DOLBY VISION"], DetailFeed.QualityBadges(new CatalogItemOverlay { Resolution = "2160p", Hdr = "DV HDR10", AudioChannels = "Stereo" }));
    }

    [Fact]
    public void CompactMovieMetadataMatchesLandingAndDetail()
    {
        var card = new CatalogItem
        {
            Type = "movie", Year = 2008, Runtime = 8, ContentRating = " g ", RatingTmdb = 6.5, RatingImdb = 8.1,
            Genres = ["", "Animation", "Comedy", "Drama"],
        };
        var detail = Feed().ToDetail(new CatalogItemDetail
        {
            Type = card.Type, Year = card.Year, Runtime = card.Runtime, ContentRating = card.ContentRating,
            RatingTmdb = card.RatingTmdb, RatingImdb = card.RatingImdb, Genres = card.Genres,
            Crew = [new CrewCredit { Name = "Director A", Job = "Director" }],
        });

        // The ratings stay their own part (IMDb then TMDB from the raw scores), drawn as boxes after the facts.
        var expected = new HeroMetadata("G", ["2008", "8 min"],
            [new DisplayRating("imdb", "IMDb", "8.1"), new DisplayRating("tmdb", "TMDB", "6.5")], ["Movie", "Animation", "Comedy"]);
        Assert.Equal(expected, HeroMetadata.FromCard(card));
        Assert.Equal(expected, HeroMetadata.FromDetail(detail));
        Assert.Equal(expected.GetHashCode(), HeroMetadata.FromDetail(detail).GetHashCode());
        Assert.Equal("2008 · 8 min · IMDb 8.1 · TMDB 6.5 · Movie · Animation · Comedy", expected.Text);
        Assert.NotEqual(expected, expected with { Trailing = ["Movie", "Animation"] });
        Assert.NotEqual(expected, expected with { Ratings = [] });
        Assert.NotEqual(expected, expected with { Ratings = [.. expected.Ratings.Reverse()] });
        Assert.Equal("Directed by Director A", detail.CreditLine);
    }

    [Fact]
    public void CompactSeriesMetadataUsesTheSeasonCountWhenAvailable()
    {
        var landing = HeroMetadata.FromCard(new CatalogItem { Type = "series", Year = 2025, Runtime = 34, Genres = ["Drama"] });
        var detail = Feed().ToDetail(new CatalogItemDetail
        {
            Type = "series", Year = 2025, Runtime = 34, SeasonCount = 1, Genres = ["Drama"],
            Cast = [new CastCredit { Name = "Actor A" }],
        });

        Assert.Equal(new HeroMetadata(null, ["2025"], [], ["TV Show", "Drama"]), landing);
        Assert.Equal("2025 · TV Show · Drama", landing.Text);
        var expectedDetail = new HeroMetadata(null, ["2025", "1 Season"], [], ["TV Show", "Drama"]);
        Assert.Equal(expectedDetail, HeroMetadata.FromDetail(detail));
        Assert.Equal("2025 · 1 Season · TV Show · Drama", expectedDetail.Text);
        Assert.Equal("Starring Actor A", detail.CreditLine);
    }

    [Fact]
    public void CompactEpisodeMetadataUsesAirDateAndSeriesGenres()
    {
        var episode = new CatalogItem
        {
            Type = "episode", Year = 2026, DurationSeconds = 1320, SeasonNumber = 0, EpisodeNumber = 2,
            ReleaseDate = new Microsoft.Kiota.Abstractions.Date(2026, 3, 12), Genres = ["Comedy", "Drama"], RatingTmdb = 7.5,
        };
        var leaf = Feed().ToDetail(new CatalogItemDetail
        {
            Type = "episode", Year = episode.Year, Runtime = 22, SeasonNumber = 0, EpisodeNumber = 2,
            AirDate = episode.ReleaseDate, Genres = episode.Genres, RatingTmdb = episode.RatingTmdb,
        });
        Assert.Equal([new DisplayRating("tmdb", "TMDB", "7.5")], HeroMetadata.FromCard(episode).Ratings);
        Assert.Equal("Mar 12, 2026 · 22 min · TMDB 7.5 · TV Show · Comedy · Drama", HeroMetadata.FromCard(episode).Text);
        Assert.Equal(HeroMetadata.FromCard(episode), HeroMetadata.FromDetail(leaf));
        Assert.Null(leaf.CreditLine);

        var parent = Feed().ToDetail(new CatalogItemDetail
        {
            Type = "series", ContentRating = "TV-14", RatingTmdb = 7.5, Genres = ["Drama", "", "Mystery", "Comedy"],
        });
        var focused = new EpisodeCard("e", 0, 2, "Episode title", null, null, new DateOnly(2026, 3, 12), 22, null, false);
        var expected = new HeroMetadata("TV-14", ["Mar 12, 2026", "22 min"],
            [new DisplayRating("tmdb", "TMDB", "7.5")], ["TV Show", "Drama", "Mystery"]);
        Assert.Equal(expected, HeroMetadata.FromDetail(parent, focused));
        Assert.Equal(expected, HeroMetadata.FromEpisode(leaf, parent));
        Assert.Equal("Episode title", focused.HeroSynopsis);
        Assert.Equal(["Specials", "Episode 2"], focused.HeroTokens); // Default preview keeps the existing tokens.
    }

    [Fact]
    public void PlayLabels()
    {
        var detail = Movie();

        Assert.Equal("Play", PlayLabel.For(detail, null));
        Assert.Equal("Resume 12:34", PlayLabel.For(detail with { ResumeSeconds = 754 }, null));
        Assert.Equal("Resume 1:02:05", PlayLabel.For(detail with { ResumeSeconds = 3725 }, null));

        var series = detail with { Type = "series" };
        var nextUp = new EpisodeCard("e", 1, 2, "Ep", null, null, null, null, null, false);
        Assert.Equal("Play S01E02", PlayLabel.For(series, nextUp));
    }

    [Theory]
    [InlineData("movie", 20, null)]
    [InlineData("episode", 600, 600.0)]
    [InlineData("episode", 998, null)]
    [InlineData("series", 600, null)]
    [InlineData("season", 600, null)]
    public void PlaybackKeepsLeafUserDataPositionSeparateFromTheResumeLabel(string type, double position, double? label)
    {
        var detail = Feed().ToDetail(new CatalogItemDetail
        {
            Type = type,
            UserData = new() { PositionSeconds = position, DurationSeconds = 1000 },
        });
        Assert.Equal(label, detail.ResumeSeconds);
        Assert.Equal(type is "series" or "season" ? (double?)null : position, detail.PlaybackPositionSeconds);
    }

    [Fact]
    public void EpisodeCaptionsReadLikeTheOfficialRail()
    {
        var episode = new EpisodeCard("e", 1, 1, "Cartman Gets an Anal Probe", "While the boys wait…", null, new DateOnly(1997, 8, 13), 22, null, false);

        Assert.Equal("S01E01 · Cartman Gets an Anal Probe", episode.Caption);
        Assert.Equal("Aug 13, 1997  ·  22m", episode.CaptionMeta);
        Assert.Equal(["Aug 13, 1997", "22 min"], episode.HeroFacts);
        Assert.Equal(["Season 1", "Episode 1"], episode.HeroTokens);
        Assert.Equal("Cartman Gets an Anal Probe · While the boys wait…", episode.HeroSynopsis);
        Assert.Equal("S00E03", (episode with { SeasonNumber = 0, EpisodeNumber = 3, Title = "" }).Caption);
        Assert.Equal("1h 5m", (episode with { AirDate = null, RuntimeMinutes = 65 }).CaptionMeta);
    }

    private static ItemDetail Movie() => new("m", "movie", "M", null, null, null, null, null, [], null, [], [], null, [], null, "m", null, null, new(false, false, false), []);

    private static DetailFeed Feed(StubHandler? handler = null)
    {
        var address = new Uri("https://silo.example.com");
        var connection = new SiloConnection(address, new ClientIdentity("d", "x", "xbox", "Bale"), transport: handler ?? new StubHandler());
        return new DetailFeed(connection.Api, new BrowseFeed(connection.Api, address));
    }

    [Fact]
    public async Task DetailRetainsPlaybackInventoryAndServerResolvedPreferences()
    {
        var handler = new StubHandler();
        handler.Enqueue(HttpStatusCode.OK, """
            {"content_id":"m","type":"movie","versions":[
              {"file_id":"file-1","resolution":"2160p","hdr":true,"edition_raw":"Extended","edition_key":"extended",
               "audio_tracks":[{"language":"eng","codec":"eac3","layout":"5.1","default":true}],
               "subtitle_tracks":[{"language":"fre","codec":"subrip","external":true}],
               "video_tracks":[{"dv_profile":8}]}
            ],"playback_variants":[{"variant_id":"extended","edition_raw":"Extended","edition_key":"extended",
              "parts":[{"part_index":1,"default_file_id":"file-1","versions":[{"file_id":"file-1"}]}]}],
            "user_data":{"last_file_id":"file-1"},"effective_subtitle_language":"fr",
            "effective_subtitle_mode":"always","effective_show_forced_subtitles":true,
            "effective_subtitle_track_signature":{"language":"fre","codec":"srt","forced":false}}
            """);
        var detail = await Feed(handler).LoadAsync("m");
        var version = Assert.Single(detail.Versions);
        Assert.Equal("file-1", version.FileId);
        Assert.Equal("Extended", version.EditionRaw);
        Assert.Equal("extended", version.EditionKey);
        var variant = Assert.Single(detail.PlaybackVariants);
        Assert.Equal("extended", variant.VariantId);
        Assert.Equal("Extended", variant.EditionRaw);
        var part = Assert.Single(variant.Parts!);
        Assert.Equal(1, part.PartIndex);
        Assert.Equal("file-1", part.DefaultFileId);
        Assert.Equal("file-1", Assert.Single(part.Versions!).FileId);
        Assert.Same(version, Assert.Single(Assert.Single(PlaybackEditions.For(detail.Versions, detail.PlaybackVariants)).Versions));
        Assert.Equal("file-1", detail.LastFileId);
        Assert.Equal("eng", Assert.Single(version.AudioTracks!).Language);
        Assert.Equal("fre", Assert.Single(version.SubtitleTracks!).Language);
        Assert.Equal(8, Assert.Single(version.VideoTracks!).DvProfile);
        Assert.Equal("fr", detail.EffectiveSubtitleLanguage);
        Assert.Equal("always", detail.EffectiveSubtitleMode);
        Assert.True(detail.EffectiveShowForcedSubtitles);
        Assert.Equal("srt", detail.EffectiveSubtitleTrackSignature?.Codec);
        Assert.Empty(Feed().ToDetail(new CatalogItemDetail()).Versions);
        Assert.Empty(Feed().ToDetail(new CatalogItemDetail()).PlaybackVariants);
    }

    [Fact]
    public void FocusedEpisodeOwnsResumeEvenWhenTheSeriesHasDifferentProgress()
    {
        var series = Movie() with { Type = "series", ResumeSeconds = 900 };
        var episode = new EpisodeCard("e", 2, 3, "Ep", null, null, null, null, null, false);
        Assert.Equal("Play S02E03", PlayLabel.For(series, episode));
        Assert.Null(PlayLabel.ResumeFor(series, episode));
        Assert.Equal("Play", PlayLabel.For(series, null));
        Assert.Null(PlayLabel.ResumeFor(series, null));

        episode = episode with { ResumeSeconds = 750 };
        series = series with { ResumeSeconds = null };
        Assert.Equal("Resume S02E03", PlayLabel.For(series, episode));
        Assert.Equal(750, PlayLabel.ResumeFor(series, episode));
        Assert.Equal("Resume E03", PlayLabel.For(series with { Type = "season" }, episode));
        Assert.Equal("Resume 12:30", PlayLabel.For(Movie() with { ResumeSeconds = 750 }, null));
    }

    [Theory]
    [InlineData(null, 1800d, null)]
    [InlineData(0d, 1800d, null)]
    [InlineData(30d, 1800d, null)]
    [InlineData(31d, 1800d, 31d)]
    [InlineData(750d, 1800d, 750d)]
    [InlineData(1794d, 1800d, 1794d)]
    [InlineData(1795d, 1800d, null)]
    [InlineData(1800d, 1800d, null)]
    [InlineData(750d, 0d, null)]
    [InlineData(750d, null, null)]
    [InlineData(double.NaN, 1800d, null)]
    [InlineData(750d, double.PositiveInfinity, null)]
    public void ResumeUsesTheOfficialOpeningAndEndingThresholds(double? position, double? duration, double? expected)
    {
        var data = new WatchRollup { PositionSeconds = position, DurationSeconds = duration };
        var feed = Feed();
        var episode = feed.ToEpisode(new Episode { ContentId = "e", UserData = data }, 1);
        Assert.Equal(expected, episode.ResumeSeconds);
        Assert.Equal(expected, feed.ToDetail(new CatalogItemDetail { Type = "movie", UserData = data }).ResumeSeconds);
        Assert.Null(feed.ToDetail(new CatalogItemDetail { Type = "series", UserData = data }).ResumeSeconds);
        Assert.Null(feed.ToDetail(new CatalogItemDetail { Type = "season", UserData = data }).ResumeSeconds);
    }

    [Fact]
    public void NextUpPrefersInProgressThenUnwatchedThenTheFirstEpisode()
    {
        var first = new EpisodeCard("e1", 1, 1, "", null, null, null, null, null, true);
        var second = first with { ContentId = "e2", EpisodeNumber = 2, Played = false };
        var third = first with { ContentId = "e3", EpisodeNumber = 3, IsInProgress = true };
        Assert.Same(third, DetailEpisodes.NextUp([first, second, third]));
        Assert.Same(second, DetailEpisodes.NextUp([first, second]));
        Assert.Same(first, DetailEpisodes.NextUp([first]));
        Assert.Null(DetailEpisodes.NextUp([]));
    }

    [Theory]
    [InlineData("episode", "series", 2L, "e")]
    [InlineData("season", "series", 2L, null)]
    [InlineData("episode", "series", 0L, "e")]
    [InlineData("episode", " series ", 1L, "e")]
    [InlineData("episode", null, 2L, null)]
    [InlineData("episode", "", 2L, null)]
    [InlineData("episode", "e", 2L, null)]
    [InlineData("episode", "series", null, null)]
    [InlineData("movie", "series", 2L, null)]
    public void EpisodeAndSeasonRoutesCarryOneShotSeriesSelection(string type, string? seriesId, long? season, string? episodeId)
    {
        var detail = Feed().ToDetail(new CatalogItemDetail { ContentId = "e", Type = type, SeriesId = seriesId, SeasonNumber = season });
        var valid = type is "episode" or "season" && !string.IsNullOrWhiteSpace(seriesId) && seriesId.Trim() != "e" && season is not null;
        Assert.Equal(valid ? new SeriesDetailEntry(seriesId!.Trim(), season!.Value, episodeId) : null, detail.SeriesEntry);
    }

    [Fact]
    public void StarringUsesBillingOrderBeforeDeduplicatingAndLimitingNames()
    {
        var series = Series();
        series.Cast =
        [
            new CastCredit { Name = " Late ", Order = 20 },
            new CastCredit { Name = "Second", Order = 2 },
            new CastCredit { Name = "First", Order = 0 },
            new CastCredit { Name = "First", Order = 1 },
            new CastCredit { Name = "Third", Order = 3 },
            new CastCredit { Name = "Unbilled" },
        ];
        Assert.Equal("Starring First, Second, Third", DetailFeed.StarringCredit(series));
    }

    [Theory]
    [InlineData(null, "")]
    [InlineData(0L, "")]
    [InlineData(22L, "22 min")]
    [InlineData(59L, "59 min")]
    [InlineData(60L, "1h 0m")]
    [InlineData(65L, "1h 5m")]
    [InlineData(125L, "2h 5m")]
    public void EpisodeHeroRuntimeUsesHoursAtSixtyMinutes(long? minutes, string expected)
    {
        var episode = new EpisodeCard("e", 1, 1, "", null, null, null, minutes, null, false);
        Assert.Equal(expected, string.Join("", episode.HeroFacts));
    }

    [Theory]
    [InlineData("A: B", "A", "B")]
    [InlineData("A — B", "A", "B")]
    [InlineData("A – B", "A", "B")]
    [InlineData("A - B", "A", "B")]
    [InlineData("A", "A", null)]
    [InlineData(": B", ": B", null)]
    [InlineData("A: ", "A: ", null)]
    public void TextTitlesSplitLikeTheOfficialHero(string raw, string title, string? subtitle) =>
        Assert.Equal((title, subtitle), DetailTitle.Split(raw));

    [Theory]
    [InlineData("series", "Series")]
    [InlineData("season", "Season")]
    [InlineData("episode", "Episode")]
    [InlineData("movie", "Movie")]
    [InlineData("other", "as")]
    public void WatchedActionsUseTheOfficialTypeSpecificLabels(string type, string noun)
    {
        Assert.Equal($"Mark {noun} Watched", DetailActions.WatchedLabel(type, false));
        Assert.Equal($"Mark {noun} Unwatched", DetailActions.WatchedLabel(type, true));
    }

    [Fact]
    public async Task SeasonWatchedUsesTheExistingGeneratedEndpointWithTheSeasonsContentId()
    {
        var handler = new StubHandler()
            .Enqueue("""{"items":[{"content_id":"series:show-S01","season_number":1,"episode_count":5,"user_data":{"played":true}}]}""")
            .Enqueue(HttpStatusCode.NoContent, "")
            .Enqueue(HttpStatusCode.NoContent, "");
        var feed = Feed(handler);
        var season = Assert.Single(await feed.SeasonsAsync("series:show"));
        Assert.Equal("series:show-S01", season.ContentId);
        Assert.True(season.Played);
        await feed.SetPlayedAsync(season.ContentId, true);
        await feed.SetPlayedAsync(season.ContentId, false);
        Assert.Equal(HttpMethod.Post, handler.Requests[1].Method);
        Assert.Equal(HttpMethod.Delete, handler.Requests[2].Method);
        Assert.EndsWith("/api/v2/watched/series%3Ashow-S01", handler.Requests[1].RequestUri!.AbsoluteUri);
    }

    [Theory]
    [InlineData("watchlist", HttpStatusCode.NoContent)]
    [InlineData("favorite", HttpStatusCode.NoContent)]
    [InlineData("watched", HttpStatusCode.NoContent)]
    // The server may have taken a write whose answer is an error.
    [InlineData("watched", HttpStatusCode.InternalServerError)]
    public async Task AWriteLeavesNoOldDetailOfTheTitleItsSeriesOrItsEpisodes(string flag, HttpStatusCode answer)
    {
        string[] show = ["show", "season", "episode"];
        var handler = new StubHandler();
        void EnqueueShow()
        {
            foreach (var id in show) handler.Enqueue($$"""{"content_id":"{{id}}","type":"{{id}}"}""");
        }
        EnqueueShow();
        handler.Enqueue(answer, "{}");
        EnqueueShow();
        var feed = Feed(handler);
        foreach (var id in show) await feed.GetAsync(id);
        foreach (var id in show) await feed.GetAsync(id);
        Assert.Equal(3, handler.Requests.Count);

        var write = flag switch
        {
            "watchlist" => feed.SetWatchlistAsync("episode", true),
            "favorite" => feed.SetFavoriteAsync("show", true),
            _ => feed.SetPlayedAsync("season", true),
        };
        if (answer == HttpStatusCode.NoContent) await write;
        else await Assert.ThrowsAnyAsync<Microsoft.Kiota.Abstractions.ApiException>(() => write);

        foreach (var id in show) await feed.GetAsync(id);
        Assert.Equal(show.Select(id => $"/api/v2/catalog/items/{id}"),
            handler.Requests.Skip(4).Select(request => request.RequestUri!.AbsolutePath));
    }

    [Fact]
    public async Task SpecialsAreListedFirstAsSeasonZero()
    {
        // SeasonDisplayOrderTest.kt: Specials (season zero or is_specials) first, then numbered seasons.
        var handler = new StubHandler().Enqueue("""
            {"items":[{"content_id":"s2","season_number":2},{"content_id":"s0","season_number":0},
            {"content_id":"s1","season_number":1},{"content_id":"x","season_number":9,"is_specials":true}]}
            """);
        var seasons = await Feed(handler).SeasonsAsync("series:show");
        Assert.Equal(new[] { "s0", "x", "s1", "s2" }, seasons.Select(season => season.ContentId));
        Assert.Equal(new[] { true, true, false, false }, seasons.Select(season => season.IsSpecials));
        Assert.Equal("Specials", seasons[0].Title);
    }

    [Fact]
    public void RatingsPreferTheServersListThenFallBackToImdbAndTmdb()
    {
        var served = new CatalogItemDetail { Ratings = [new CatalogRating { Source = "tmdb", Name = "TMDB", Display = "8.3" }], RatingImdb = 7.0 };
        Assert.Equal([new DisplayRating("tmdb", "TMDB", "8.3")], DetailFeed.Ratings(served));

        var older = new CatalogItemDetail { RatingImdb = 7.85, RatingTmdb = 8.25, RatingRtCritic = 90 };
        Assert.Equal([new DisplayRating("imdb", "IMDb", "7.9"), new DisplayRating("tmdb", "TMDB", "8.3")], DetailFeed.Ratings(older));
        Assert.Empty(DetailFeed.Ratings(new CatalogItemDetail { RatingTmdb = 0 }));
    }

    [Theory]
    [InlineData("", "IMDb 7.9", "TMDB 8.3")]
    [InlineData(""", "ratings": []""")]
    [InlineData(""", "ratings": [{"source":"rt_critic","name":"RT","display":"95%"},{"source":"tmdb","name":"TMDB","display":"8.3"}]""", "RT 95%", "TMDB 8.3")]
    public async Task LoadedRatingsReplaceCardRatings(string ratingsField, params string[] expected)
    {
        var handler = new StubHandler().Enqueue($$"""{"content_id":"item","type":"movie","rating_imdb":7.85,"rating_tmdb":8.25{{ratingsField}}}""");
        var detail = await Feed(handler).GetAsync("item");
        var card = HeroMetadata.FromCard(new CatalogItem { Type = "movie", RatingImdb = 6.0 });
        var loaded = card.FillMissing(HeroMetadata.FromDetail(detail));

        Assert.Single(RatingBoxes.Choose(card.Ratings));
        Assert.Equal(expected, RatingBoxes.Choose(loaded.Ratings).Select(box => $"{box.SourceName} {box.Score}"));
    }

    [Fact]
    public void DetailMetadataKeepsTheServersRatingOrderAndEpisodesUseTheSeries()
    {
        var detail = Feed().ToDetail(new CatalogItemDetail
        {
            Type = "series", RatingImdb = 7.0,
            Ratings =
            [
                new CatalogRating { Source = "rt_critic", Name = "RT", Display = "95%" },
                new CatalogRating { Source = "imdb", Name = "IMDb", Display = "7.0" },
            ],
        });
        Assert.Equal(["rt_critic", "imdb"], HeroMetadata.FromDetail(detail).Ratings.Select(rating => rating.Source));

        var leaf = Feed().ToDetail(new CatalogItemDetail { Type = "episode", RatingTmdb = 6.0 });
        Assert.Equal(detail.Ratings, HeroMetadata.FromEpisode(leaf, detail).Ratings);
        Assert.Equal(leaf.Ratings, HeroMetadata.FromEpisode(leaf, Feed().ToDetail(new CatalogItemDetail { Type = "series" })).Ratings);
    }

    [Fact]
    public void EpisodeHeroUsesTheEpisodesOwnRatingsEvenWhenTheServerListIsEmpty()
    {
        var feed = Feed();
        var series = feed.ToDetail(new CatalogItemDetail { Type = "series", RatingTmdb = 8.0 });
        var leaf = feed.ToDetail(new CatalogItemDetail { Type = "episode", RatingImdb = 7.0, Ratings = [] });

        Assert.Empty(RatingBoxes.Choose(HeroMetadata.FromEpisode(leaf, series, useSeriesRatings: false).Ratings));
    }
}
