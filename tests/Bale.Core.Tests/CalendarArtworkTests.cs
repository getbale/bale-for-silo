using System.Net;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Settings;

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
        Assert.Equal(Backdrop, artwork.CachedWideImage(items[1], 400, EpisodeImagePreference.HideUnwatched));
        Assert.Null(artwork.CachedWideImage(items[7], 400, EpisodeImagePreference.HideUnwatched));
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
        var current = new List<(int, Uri)>();
        var newDay = artwork.LoadDayAsync([Episode("e2", "series"), Episode("e3", "series")], 400, HideUnwatched,
            () => selection == 2, (index, uri) =>
            {
                lock (current) current.Add((index, uri));
            });

        Assert.Equal(["series"], calls);
        Assert.Empty(current);
        shared.SetResult(new(Backdrop));
        await Task.WhenAll(oldDay, newDay);
        Assert.Equal(new[] { (0, Backdrop), (1, Backdrop) }, current.OrderBy(entry => entry.Item1));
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
        Assert.Equal(Backdrop, artwork.CachedWideImage(Movie("retry"), 400, EpisodeImagePreference.HideUnwatched));
        await LoadAsync(artwork, Movie("newer"));
        Assert.Null(artwork.CachedWideImage(Movie("older"), 400, EpisodeImagePreference.HideUnwatched));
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
        Assert.Equal(signed.OriginalString, (await LoadAsync(artwork, movie))[0].OriginalString);
        Assert.NotNull(artwork.CachedWideImage(movie, 400, EpisodeImagePreference.HideUnwatched));

        time.Now = time.Now.AddMinutes(1);

        Assert.Null(artwork.CachedWideImage(movie, 400, EpisodeImagePreference.HideUnwatched));
        Assert.Equal(Backdrop.OriginalString, (await LoadAsync(artwork, movie))[0].OriginalString);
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
        Assert.Equal("https://example.com/silo/api/v2/artwork/wide.webp", result[0].AbsoluteUri);
        var request = Assert.Single(handler.Requests).RequestUri!;
        Assert.Equal("/silo/api/v2/catalog/items/series", request.AbsolutePath);
        Assert.Equal("?backdrop_width=400", request.Query);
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
        var expected = showsStill ? still : Backdrop;
        var images = await LoadAsync(artwork, Task.FromResult(preference), episode);

        Assert.Equal(expected, images[0]);
        Assert.Equal(expected, artwork.CachedWideImage(episode, 400, preference));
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

        Assert.Equal("/still.webp", (await LoadAsync(artwork, show, Episode("e1", "series")))[0].AbsolutePath);
        Assert.Equal("/wide.webp", (await LoadAsync(artwork, show, Episode("e2", "series")))[0].AbsolutePath);
        var posterOnly = Episode("e3", "series") with { PosterUrl = new Uri("https://example.com/portrait.webp") };
        Assert.Empty(await LoadAsync(artwork, show, posterOnly));
        Assert.Equal("/portrait.webp", (artwork.CachedWideImage(posterOnly, 400, EpisodeImagePreference.Show)
            ?? posterOnly.PosterUrl).AbsolutePath);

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
        Assert.Equal(new[] { still, still }, (await second).Values);
        Assert.Equal(still, (await LoadAsync(artwork, show, episode))[0]);
        Assert.Single(calls);
        Assert.Null(artwork.CachedWideImage(episode, 400, EpisodeImagePreference.HideUnwatched));
    }

    private static Task<SortedDictionary<int, Uri>> LoadAsync(CalendarArtwork artwork, params CalendarItem[] items) =>
        LoadAsync(artwork, HideUnwatched, items);

    private static async Task<SortedDictionary<int, Uri>> LoadAsync(CalendarArtwork artwork, Task<EpisodeImagePreference> preference,
        params CalendarItem[] items)
    {
        var images = new SortedDictionary<int, Uri>();
        await artwork.LoadDayAsync(items, 400, preference, () => true, (index, uri) =>
        {
            lock (images) images.Add(index, uri);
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
