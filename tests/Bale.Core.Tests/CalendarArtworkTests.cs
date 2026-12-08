using System.Net;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Settings;
using static Bale.Core.Browse.CalendarArtwork.ArtKind;

namespace Bale.Core.Tests;

public class CalendarArtworkTests
{
    private static readonly Task<EpisodeImagePreference> HideUnwatched = Task.FromResult(EpisodeImagePreference.HideUnwatched);
    private static readonly Uri Backdrop = new("https://example.com/wide.webp");

    [Fact]
    public async Task LoadsOnlyDistinctTitleDetailsAndKeepsFallbacksForAnEightCardDay()
    {
        var calls = new List<(string Id, int Width)>();
        var artwork = new CalendarArtwork(key =>
        {
            calls.Add((key.Id, key.Width));
            return Task.FromResult(new CalendarArtwork.Result(key.Id == "missing" ? null : Backdrop));
        }, TimeProvider.System);
        var items = new[]
        {
            Episode("e1", "series-a"), Episode("e2", "series-a"), Episode("e3", "series-b"),
            Episode("e4", "series-b"), Episode("e5", null), Episode("e6", "series-c"),
            Movie("movie"), Movie("missing"),
        };

        var first = await LoadAsync(artwork, items);
        var second = await LoadAsync(artwork, items.Reverse().ToArray());

        Assert.Equal(new[] { ("series-a", 400), ("series-b", 400), ("series-c", 400), ("movie", 400), ("missing", 400) }, calls);
        Assert.Equal([0, 1, 2, 3, 5, 6], first.Keys);
        Assert.Equal([1, 2, 4, 5, 6, 7], second.Keys.Order());
        Assert.Equal(new CalendarArtwork.CardArt(Backdrop, Wide), CachedImage(artwork, items[1], 400, EpisodeImagePreference.HideUnwatched));
        Assert.True(artwork.TryGetCachedImage(items[7], 400, EpisodeImagePreference.HideUnwatched, false, 280, out var empty));
        Assert.Null(empty);
    }

    [Fact]
    public async Task AnOlderDayCannotApplyItsResultAndTheCurrentDaySharesAnInFlightTitle()
    {
        var shared = new TaskCompletionSource<CalendarArtwork.Result>(TaskCreationOptions.RunContinuationsAsynchronously);
        var calls = new List<string>();
        var artwork = new CalendarArtwork(key =>
        {
            calls.Add(key.Id);
            return shared.Task;
        }, TimeProvider.System);
        int selection = 1;
        var oldDay = artwork.LoadDayAsync([Episode("e1", "series")], 400, HideUnwatched, () => selection == 1,
            (_, _) => Assert.Fail("An old day updated its cards."));
        selection = 2;
        var current = new List<(int, CalendarArtwork.CardArt)>();
        var newDay = artwork.LoadDayAsync([Episode("e2", "series"), Episode("e3", "series")], 400, HideUnwatched,
            () => selection == 2, (index, uri) =>
            {
                lock (current) current.Add((index, Assert.IsType<CalendarArtwork.CardArt>(uri)));
            });

        Assert.Equal(["series"], calls);
        Assert.Empty(current);
        shared.SetResult(new(Backdrop));
        await Task.WhenAll(oldDay, newDay);
        Assert.Equal(new[] { (0, new CalendarArtwork.CardArt(Backdrop, Wide)), (1, new CalendarArtwork.CardArt(Backdrop, Wide)) }, current.OrderBy(entry => entry.Item1));
    }

    [Fact]
    public async Task EvictsTheLeastRecentlyUsedTitleAndRetriesNetworkFailures()
    {
        var calls = new List<string>();
        var artwork = new CalendarArtwork(key =>
        {
            calls.Add(key.Id);
            if (key.Id == "retry" && calls.Count == 1) throw new HttpRequestException();
            return Task.FromResult(new CalendarArtwork.Result(Backdrop));
        }, TimeProvider.System, capacity: 2);

        Assert.Empty(await LoadAsync(artwork, Movie("retry")));
        await LoadAsync(artwork, Movie("retry"), Movie("older"));
        Assert.Equal(new CalendarArtwork.CardArt(Backdrop, Wide), CachedImage(artwork, Movie("retry"), 400, EpisodeImagePreference.HideUnwatched));
        await LoadAsync(artwork, Movie("newer"));
        Assert.Null(CachedImage(artwork, Movie("older"), 400, EpisodeImagePreference.HideUnwatched));
        await LoadAsync(artwork, Movie("older"));

        Assert.Equal(["retry", "retry", "older", "newer", "older"], calls);
    }

    [Theory]
    [InlineData("exp=1767225660")]
    [InlineData("X-Amz-Date=20260101T000000Z&X-Amz-Expires=60")]
    public async Task ReplacesAnExpiredSignedUrl(string query)
    {
        var time = new ArtworkTime();
        var signed = new Uri(Backdrop + "?" + query);
        int calls = 0;
        var artwork = new CalendarArtwork(_ => Task.FromResult(new CalendarArtwork.Result(++calls == 1 ? signed : Backdrop)), time);
        var movie = Movie("movie");
        Assert.Equal(signed.OriginalString, (await LoadAsync(artwork, movie))[0].Url.OriginalString);
        Assert.NotNull(CachedImage(artwork, movie, 400, EpisodeImagePreference.HideUnwatched));

        time.Now = time.Now.AddMinutes(1);

        Assert.Null(CachedImage(artwork, movie, 400, EpisodeImagePreference.HideUnwatched));
        Assert.Equal(Backdrop.OriginalString, (await LoadAsync(artwork, movie))[0].Url.OriginalString);
        Assert.Equal(2, calls);
    }

    [Fact]
    public async Task UsesTheCatalogDetailWidthAndResolvesRelativeArtwork()
    {
        var handler = new StubHandler().Enqueue("""{"backdrop_url":"/api/v2/artwork/wide.webp"}""")
            .Enqueue(HttpStatusCode.NotFound, """{"detail":"Item unavailable"}""");
        var server = new Uri("https://example.com/silo/");
        using var connection = new SiloConnection(server, new ClientIdentity("d", "x", "xbox", "Bale"), transport: handler);
        var artwork = new CalendarArtwork(connection.Api, new BrowseFeed(connection.Api, server), TimeProvider.System);

        var result = await LoadAsync(artwork, Episode("e1", "series"));
        Assert.Equal("https://example.com/silo/api/v2/artwork/wide.webp", result[0].Url.AbsoluteUri);
        var request = Assert.Single(handler.Requests).RequestUri!;
        Assert.Equal("/silo/api/v2/catalog/items/series", request.AbsolutePath);
        Assert.Equal("?backdrop_width=400&logo_width=280", request.Query);
        Assert.Empty(await LoadAsync(artwork, Movie("unavailable")));
        Assert.Empty(await LoadAsync(artwork, Movie("unavailable")));
        Assert.Equal(2, handler.Requests.Count);
    }

    [Theory]
    [InlineData(EpisodeImagePreference.Show, false, null, true, true)]
    [InlineData(EpisodeImagePreference.Unsupported, false, null, true, true)]
    [InlineData(EpisodeImagePreference.Unknown, false, null, true, true)]
    [InlineData(EpisodeImagePreference.HideUnwatched, false, null, false, false)]
    [InlineData(EpisodeImagePreference.HideUnwatched, false, false, false, false)]
    [InlineData(EpisodeImagePreference.HideUnwatched, true, null, true, true)]
    [InlineData(EpisodeImagePreference.HideUnwatched, true, true, true, true)]
    [InlineData(EpisodeImagePreference.HideUnwatched, true, false, true, false)]
    public async Task AppliesProfilePolicyBeforeRequestingAndBeforeShowingTheStill(
        EpisodeImagePreference preference, bool watched, bool? started, bool requestsStill, bool showsStill)
    {
        var still = new Uri("https://example.com/still.webp");
        var calls = new List<CalendarArtwork.Lookup>();
        var artwork = new CalendarArtwork(key =>
        {
            calls.Add(key);
            return Task.FromResult(key.Episode ? new CalendarArtwork.Result(still, started) : new(Backdrop));
        }, TimeProvider.System);
        var episode = Episode("episode", "series") with { Watched = watched };
        var expected = showsStill ? new CalendarArtwork.CardArt(still, Still) : new CalendarArtwork.CardArt(Backdrop, Wide);
        var images = await LoadAsync(artwork, Task.FromResult(preference), episode);

        Assert.Equal(expected, images[0]);
        Assert.Equal(expected, CachedImage(artwork, episode, 400, preference));
        Assert.Equal(requestsStill, calls.Any(call => call.Episode));
        Assert.Equal(showsStill ? 1 : requestsStill ? 2 : 1, calls.Count);
    }

    [Theory]
    [InlineData(null, null, null, null)]
    [InlineData(false, false, 0.0, false)]
    [InlineData(false, false, 0.5, true)]
    [InlineData(false, true, 0.0, true)]
    [InlineData(true, null, null, true)]
    public void UsesPlayedInProgressAndPosition(bool? played, bool? inProgress, double? position, bool? expected) =>
        Assert.Equal(expected, CalendarArtwork.Started(played, inProgress, position));

    [Fact]
    public async Task UsesEpisodeDetailPosterAtWideWidthAndRejectsAFalseProvenanceFlag()
    {
        var handler = new StubHandler()
            .Enqueue("""{"type":"episode","poster_url":"/still.webp","poster_is_episode_still":true,"backdrop_url":"/ignored.webp","backdrop_is_episode_still":false}""")
            .Enqueue("""{"type":"episode","poster_url":"/portrait.webp","poster_is_episode_still":false,"series_backdrop_url":"/wide.webp"}""")
            .Enqueue("""{"type":"episode"}""")
            .Enqueue(HttpStatusCode.NotFound, "{}");
        using var connection = new SiloConnection(new Uri("https://example.com/"),
            new ClientIdentity("d", "x", "xbox", "Bale"), transport: handler);
        var artwork = new CalendarArtwork(connection.Api, new BrowseFeed(connection.Api, new Uri("https://example.com/")), TimeProvider.System);
        var show = Task.FromResult(EpisodeImagePreference.Show);

        Assert.Equal(new CalendarArtwork.CardArt(new Uri("https://example.com/still.webp"), Still),
            (await LoadAsync(artwork, show, Episode("e1", "series")))[0]);
        Assert.Equal(new CalendarArtwork.CardArt(new Uri("https://example.com/wide.webp"), Wide),
            (await LoadAsync(artwork, show, Episode("e2", "series")))[0]);
        var poster = new Uri("https://example.com/portrait.webp");
        var posterOnly = Episode("e3", "series") with { PosterUrl = poster };
        var fallback = new CalendarArtwork.CardArt(poster, Poster);
        Assert.False(artwork.TryGetCachedImage(posterOnly, 400, null, false, 280, out var pending));
        Assert.Null(pending);
        Assert.Equal(fallback, (await LoadAsync(artwork, show, posterOnly))[0]);
        Assert.Equal(fallback, CachedImage(artwork, posterOnly, 400, EpisodeImagePreference.Show));

        var first = handler.Requests[0].RequestUri!;
        Assert.Equal("/api/v2/catalog/items/e1", first.AbsolutePath);
        Assert.Contains("backdrop_width=400", first.Query);
        Assert.Contains("poster_width=400", first.Query);
        Assert.Equal("/api/v2/catalog/items/series", handler.Requests[3].RequestUri!.AbsolutePath);
    }

    [Fact]
    public async Task SharesPendingAndCachedStillsWithoutPaintingAStaleDay()
    {
        var still = new Uri("https://example.com/still.webp");
        var shared = new TaskCompletionSource<CalendarArtwork.Result>(TaskCreationOptions.RunContinuationsAsynchronously);
        var calls = new List<CalendarArtwork.Lookup>();
        var artwork = new CalendarArtwork(key =>
        {
            calls.Add(key);
            return shared.Task;
        }, TimeProvider.System);
        var episode = Episode("e1", "series");
        var show = Task.FromResult(EpisodeImagePreference.Show);
        bool current = true;
        var first = artwork.LoadDayAsync([episode], 400, show, () => current, (_, _) => Assert.Fail("Stale day."));
        current = false;
        var second = LoadAsync(artwork, show, episode, episode);

        Assert.Equal(new CalendarArtwork.Lookup("e1", 400, Episode: true), Assert.Single(calls));
        shared.SetResult(new(still));
        await first;
        var expected = new CalendarArtwork.CardArt(still, Still);
        Assert.Equal(new[] { expected, expected }, (await second).Values);
        Assert.Equal(expected, (await LoadAsync(artwork, show, episode))[0]);
        Assert.Single(calls);
        Assert.Null(CachedImage(artwork, episode, 400, EpisodeImagePreference.HideUnwatched));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task UsesTheSeriesLogoWithOrWithoutTheEventPoster(bool hasPoster)
    {
        var handler = new StubHandler().Enqueue("""{"logo_url":"/logo.webp"}""");
        var server = new Uri("https://example.com/");
        using var connection = new SiloConnection(server, new ClientIdentity("d", "x", "xbox", "Bale"), transport: handler);
        var artwork = new CalendarArtwork(connection.Api, new BrowseFeed(connection.Api, server), TimeProvider.System);
        var poster = hasPoster ? new Uri(server, "poster.webp") : null;
        var episode = Episode("e1", "series") with { PosterUrl = poster };
        var fallback = hasPoster ? new CalendarArtwork.CardArt(poster!, Poster) : (CalendarArtwork.CardArt?)null;
        var expected = new CalendarArtwork.CardArt(new Uri(server, "logo.webp"), Logo, poster);

        Assert.False(artwork.TryGetCachedImage(episode, 400, EpisodeImagePreference.HideUnwatched, null, 282, out var pending));
        Assert.Null(pending);
        var setting = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        var applied = new List<CalendarArtwork.CardArt>();
        var load = artwork.LoadDayAsync([episode], 400, HideUnwatched, () => true,
            (_, image) => applied.Add(Assert.IsType<CalendarArtwork.CardArt>(image)), setting.Task, logoWidth: 282);
        Assert.False(load.IsCompleted);
        Assert.False(artwork.TryGetCachedImage(episode, 400, EpisodeImagePreference.HideUnwatched, null, 282, out pending));
        Assert.Null(pending);
        setting.SetResult(true);
        await load;
        Assert.Equal(expected, Assert.Single(applied));

        Assert.Equal(expected, CachedImage(artwork, episode, 400, EpisodeImagePreference.HideUnwatched, showTitleArt: true, logoWidth: 282));
        Assert.Equal(fallback, CachedImage(artwork, episode, 400, EpisodeImagePreference.HideUnwatched, showTitleArt: false, logoWidth: 282));
        var images = new List<CalendarArtwork.CardArt?>();
        await artwork.LoadDayAsync([episode], 400, HideUnwatched, () => true,
            (_, image) => images.Add(image), Task.FromResult(false), logoWidth: 282);
        Assert.Equal(fallback, Assert.Single(images));
        Assert.Equal("/api/v2/catalog/items/series?backdrop_width=400&logo_width=282",
            Assert.Single(handler.Requests).RequestUri!.PathAndQuery);
    }

    [Fact]
    public async Task WideArtWinsOverTheLogoWithoutWaitingForTheSetting()
    {
        var logo = new Uri("https://example.com/logo.webp");
        var artwork = new CalendarArtwork(_ => Task.FromResult(new CalendarArtwork.Result(Backdrop, Logo: logo)),
            TimeProvider.System);
        var movie = Movie("movie");
        var expected = new CalendarArtwork.CardArt(Backdrop, Wide);
        var setting = new TaskCompletionSource<bool>();
        var load = artwork.LoadDayAsync([movie], 400, HideUnwatched, () => true,
            (_, image) => Assert.Equal(expected, image), setting.Task);
        Assert.True(load.IsCompleted);
        await load;
        Assert.Equal(expected, CachedImage(artwork, movie, 400, null, showTitleArt: true));
    }

    [Fact]
    public async Task RefreshesAnExpiredLogoUsingTheSameMovieLookup()
    {
        var time = new ArtworkTime();
        var logo = new Uri("https://example.com/logo.webp");
        var signed = new Uri(logo + "?exp=1767225660");
        int calls = 0;
        var artwork = new CalendarArtwork(_ => Task.FromResult(new CalendarArtwork.Result(null,
            Logo: ++calls == 1 ? signed : logo)), time);
        var movie = Movie("movie");

        await artwork.LoadDayAsync([movie], 400, HideUnwatched, () => true,
            (_, image) => Assert.Equal(signed.OriginalString, image?.Url.OriginalString), Task.FromResult(true));
        time.Now = time.Now.AddMinutes(1);
        Assert.Null(CachedImage(artwork, movie, 400, null, showTitleArt: true));
        await artwork.LoadDayAsync([movie], 400, HideUnwatched, () => true,
            (_, image) => Assert.Equal(new CalendarArtwork.CardArt(logo, Logo), image), Task.FromResult(true));
        Assert.Equal(2, calls);
    }

    [Fact]
    public async Task ReadsTitleArtAtRevision16AndRetainsTheEffectiveValueUntilProfileReset()
    {
        var handler = new StubHandler().Enqueue("""{"api_version":1,"manifest_revision":16,"supports_batched_effective":true}""")
            .Enqueue("""{"items":[{"key":"ui.title_art","value":false,"source":"profile"}]}""")
            .Enqueue(HttpStatusCode.Forbidden, "{}")
            .Enqueue(HttpStatusCode.Forbidden, "{}")
            .Enqueue("""{"api_version":1,"manifest_revision":15,"supports_batched_effective":true}""");
        using var connection = new SiloConnection(new Uri("https://example.com/"),
            new ClientIdentity("d", "x", "xbox", "Bale"), transport: handler);
        var settings = new PlaybackSettingsFeed(connection.Api);
        Assert.False(await settings.RefreshTitleArtAsync());
        Assert.Equal("/api/v2/settings/values/effective?keys=ui.title_art", handler.Requests[1].RequestUri!.PathAndQuery);
        Assert.False(await settings.RefreshTitleArtAsync());
        settings.Reset();
        Assert.True(await settings.RefreshTitleArtAsync());
        Assert.True(await settings.RefreshTitleArtAsync());
        Assert.Equal(5, handler.Requests.Count);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task APosterIsNeverShownWhileWideArtworkIsPending(bool hasWide)
    {
        var request = new TaskCompletionSource<CalendarArtwork.Result>(TaskCreationOptions.RunContinuationsAsynchronously);
        var artwork = new CalendarArtwork(_ => request.Task, TimeProvider.System);
        var poster = new Uri(Backdrop, "poster.webp");
        var movie = Movie("movie") with { PosterUrl = poster };
        var applied = new List<CalendarArtwork.CardArt?>();
        var load = artwork.LoadDayAsync([movie], 400, HideUnwatched, () => true, (_, image) => applied.Add(image));

        Assert.False(artwork.TryGetCachedImage(movie, 400, null, false, 280, out var pending));
        Assert.Null(pending);
        Assert.Empty(applied);
        request.SetResult(new(hasWide ? Backdrop : null));
        await load;

        var expected = hasWide ? new CalendarArtwork.CardArt(Backdrop, Wide) : new CalendarArtwork.CardArt(poster, Poster);
        Assert.Equal(expected, Assert.Single(applied));
        Assert.True(artwork.TryGetCachedImage(movie, 400, null, false, 280, out var cached));
        Assert.Equal(expected, cached);
    }

    private static CalendarArtwork.CardArt? CachedImage(CalendarArtwork artwork, CalendarItem item, int width,
        EpisodeImagePreference? preference, bool? showTitleArt = null, int logoWidth = 280)
    {
        artwork.TryGetCachedImage(item, width, preference, showTitleArt, logoWidth, out var image);
        return image;
    }

    private static Task<SortedDictionary<int, CalendarArtwork.CardArt>> LoadAsync(CalendarArtwork artwork, params CalendarItem[] items) =>
        LoadAsync(artwork, HideUnwatched, items);

    private static async Task<SortedDictionary<int, CalendarArtwork.CardArt>> LoadAsync(CalendarArtwork artwork, Task<EpisodeImagePreference> preference,
        params CalendarItem[] items)
    {
        var images = new SortedDictionary<int, CalendarArtwork.CardArt>();
        await artwork.LoadDayAsync(items, 400, preference, () => true, (index, uri) =>
        {
            if (uri is { } image)
                lock (images) images.Add(index, image);
        });
        return images;
    }

    private static CalendarItem Movie(string id) => Episode(id, null) with { Type = "movie" };

    private static CalendarItem Episode(string id, string? series) =>
        new(id, "episode", "Release", null, series, null, null, null, null, false, [], null);

    private sealed class ArtworkTime : TimeProvider
    {
        public DateTimeOffset Now { get; set; } = new(2026, 1, 1, 0, 0, 0, TimeSpan.Zero);
        public override DateTimeOffset GetUtcNow() => Now;
    }
}
