using System.Net;
using Bale.Core.Browse;
using Bale.Core.Connection;

namespace Bale.Core.Tests;

public class CalendarArtworkTests
{
    private static readonly Uri Backdrop = new("https://example.com/wide.webp");

    [Fact]
    public async Task LoadsOnlyDistinctTitleDetailsAndKeepsFallbacksForAnEightCardDay()
    {
        var calls = new List<(string Id, int Width)>();
        var artwork = new CalendarArtwork((id, width) =>
        {
            calls.Add((id, width));
            return Task.FromResult<Uri?>(id == "missing" ? null : Backdrop);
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
        Assert.Equal(Backdrop, artwork.CachedBackdrop(items[1], 400));
        Assert.Null(artwork.CachedBackdrop(items[7], 400));
    }

    [Fact]
    public async Task AnOlderDayCannotApplyItsResultAndTheCurrentDaySharesAnInFlightTitle()
    {
        var shared = new TaskCompletionSource<Uri?>(TaskCreationOptions.RunContinuationsAsynchronously);
        var calls = new List<string>();
        var artwork = new CalendarArtwork((id, _) =>
        {
            calls.Add(id);
            return shared.Task;
        }, TimeProvider.System);
        int selection = 1;
        var oldDay = artwork.LoadDayAsync([Episode("e1", "series")], 400, () => selection == 1,
            (_, _) => Assert.Fail("An old day updated its cards."));
        selection = 2;
        var current = new List<(int, Uri)>();
        var newDay = artwork.LoadDayAsync([Episode("e2", "series"), Episode("e3", "series")], 400,
            () => selection == 2, (index, uri) => current.Add((index, uri)));

        Assert.Equal(["series"], calls);
        Assert.Empty(current);
        shared.SetResult(Backdrop);
        await Task.WhenAll(oldDay, newDay);
        Assert.Equal(new[] { (0, Backdrop), (1, Backdrop) }, current);
    }

    [Fact]
    public async Task EvictsTheLeastRecentlyUsedTitleAndRetriesNetworkFailures()
    {
        var calls = new List<string>();
        var artwork = new CalendarArtwork((id, _) =>
        {
            calls.Add(id);
            if (id == "retry" && calls.Count == 1) throw new HttpRequestException();
            return Task.FromResult<Uri?>(Backdrop);
        }, TimeProvider.System, capacity: 2);

        Assert.Empty(await LoadAsync(artwork, Movie("retry")));
        await LoadAsync(artwork, Movie("retry"), Movie("older"));
        Assert.Equal(Backdrop, artwork.CachedBackdrop(Movie("retry"), 400));
        await LoadAsync(artwork, Movie("newer"));
        Assert.Null(artwork.CachedBackdrop(Movie("older"), 400));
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
        var artwork = new CalendarArtwork((_, _) => Task.FromResult<Uri?>(++calls == 1 ? signed : Backdrop), time);
        var movie = Movie("movie");
        Assert.Equal(signed.OriginalString, (await LoadAsync(artwork, movie))[0].OriginalString);
        Assert.NotNull(artwork.CachedBackdrop(movie, 400));

        time.Now = time.Now.AddMinutes(1);

        Assert.Null(artwork.CachedBackdrop(movie, 400));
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

    private static async Task<SortedDictionary<int, Uri>> LoadAsync(CalendarArtwork artwork, params CalendarItem[] items)
    {
        var images = new SortedDictionary<int, Uri>();
        await artwork.LoadDayAsync(items, 400, () => true, (index, uri) =>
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
