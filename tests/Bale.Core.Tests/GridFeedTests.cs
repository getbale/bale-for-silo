using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;
using MediaCard = Bale.Core.Tests.Reference.MediaCard;
using TokenPair = Bale.Core.Auth.TokenPair;

namespace Bale.Core.Tests;

/// <summary>
/// The reads of Search and the Person page in Rust (native/bale-core/src/grid_calls.rs) against today's C# loaders: one server answers both, and
/// cards, totals, paging, failures and requests must be the same.
/// </summary>
public sealed partial class GridFeedTests
{
    private static readonly ArtworkWidths Widths = new(208, 1920, 880, 372);

    internal delegate (int Status, string Json)? Answer(LoopbackApiRequest request);

    /// <param name="Next">Today's continuation; null at the end.</param>
    private sealed record Page(IReadOnlyList<MediaCard> Cards, long? Total, bool TotalExact, object? Next)
    {
        public static Page Of(SearchResultPage page) => new(page.Cards, page.Total, page.TotalExact, page.Continuation);
    }

    /// <summary>One grid, read by today's loader and by Rust.</summary>
    private sealed record Grid(Func<SiloClient, object?, CancellationToken, Task<Page>> Today,
        Func<SiloClient, GridContinuation?, string?, CancellationToken, Task<GridPageResult>> Now)
    {
        public static Grid Search(string query, string? type = null, bool audiobooks = false) => new(
            async (client, after, cancel) => Page.Of(await GridLoaderReference.Of(client).SearchPageAsync(query, Widths, type, (SearchContinuation?)after,
                audiobooks, cancellationToken: cancel)),
            (client, after, shown, cancel) => client.Grids.SearchAsync(query, type, audiobooks, Widths, after, shown, cancel));

        public static Grid Person(string id, string? type = null, bool audiobooks = false) => new(
            async (client, after, cancel) => Page.Of(await GridLoaderReference.Of(client).PersonWorksPageAsync(id, Widths, type, (SearchContinuation?)after,
                audiobooks, cancel)),
            (client, after, shown, cancel) => client.Grids.PersonAsync(id, type, audiobooks, Widths, after, shown, cancel));
    }

    internal static SiloClient SignedIn(LoopbackApiServer server)
    {
        var client = new SiloClient(server.Uri, new ClientIdentity("device", "Test Xbox", "xbox", "Bale"));
        client.SignIn(new TokenPair { AccessToken = "old", RefreshToken = "refresh", ExpiresIn = 3600 }, "me", "proof");
        return client;
    }

    /// <summary>What a server was asked, in order; a body as its JSON, members in their order.</summary>
    internal static string[] Asked(IEnumerable<LoopbackApiRequest> requests) => requests.Select(request =>
        $"{request.Method} {request.Path} {string.Join(' ', request.Parameters.Order(StringComparer.Ordinal))} "
        + (request.Body.Length == 0 ? "" : JsonNode.Parse(request.Body)!.ToJsonString())).ToArray();

    /// <summary>What reading a grid to its end gave: its cards, its pages' facts, and how it failed.</summary>
    private sealed class Read : IDisposable
    {
        public TestGridList Results { get; } = new();
        public GridCards? Cards => Results.Cards;
        public List<GridPageResult> Pages { get; } = [];
        public List<LoopbackApiRequest> Requests { get; } = [];
        public Exception? Error { get; set; }
        public string[] Ids => Cards.Ids();
        public void Dispose() => Results.Dispose();
    }

    private static async Task<Read> SameAsync(Answer answer, Grid grid)
    {
        using var server = new LoopbackApiServer(request => answer(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        return await SameAsync(server, old, client, grid);
    }

    /// <summary>
    /// Reads the grid through both to its end or failure, page by page, compares every step, and hands
    /// <paramref name="compare"/> all cards of today's grid with Rust's.
    /// </summary>
    private static async Task<Read> SameAsync(LoopbackApiServer server, SiloClient old, SiloClient client, Grid grid,
        Action<IReadOnlyList<MediaCard>, BaleCorePage>? compare = null)
    {
        var read = new Read();
        // Each title once, as today's lists have them.
        var today = new List<MediaCard>();
        var request = read.Results.Begin();
        object? before = null;
        for (var pages = 0; pages < 50; pages++)
        {
            var start = server.Requests.Length;
            Page? expected = null;
            GridPageResult? actual = null;
            var expectedError = await Record.ExceptionAsync(async () => expected = await grid.Today(old, before, default));
            var middle = server.Requests.Length;
            read.Error = await Record.ExceptionAsync(async () => actual = await grid.Now(client, request.After, request.Shown, default));
            var asked = server.Requests;
            Assert.Equal(string.Join('\n', Asked(asked[start..middle])), string.Join('\n', Asked(asked[middle..])));
            read.Requests.AddRange(asked[middle..]);
            AssertSameError(expectedError, read.Error);
            if (expected is null || actual is null) return read;

            Assert.Equal((expected.Total, expected.TotalExact, expected.Next is null),
                (actual.Total, actual.TotalExact, actual.Next is null));
            Assert.False(actual.Unchanged);
            RustPortCatalogDifferentialTests.AssertSameGridCards(expected.Cards.DistinctBy(card => card.ContentId).ToList(), actual.Cards!.Page);
            read.Pages.Add(actual);

            today.AddRange(expected.Cards.DistinctBy(card => card.ContentId).ExceptBy(today.Select(card => card.ContentId), card => card.ContentId));
            Assert.True(read.Results.Apply(request, actual));
            actual.Dispose();
            RustPortCatalogDifferentialTests.AssertSameGridCards(today, read.Cards!.Page);
            compare?.Invoke(today, read.Cards.Page);
            if (read.Results.BeginMore(retry: true) is not { } next) return read;
            (before, request) = (expected.Next, next);
        }
        throw new InvalidOperationException("The grid doesn't end.");
    }

    internal static void AssertSameError(Exception? expected, Exception? actual)
    {
        Assert.True(expected?.GetType() == actual?.GetType(), $"{expected} is not {actual}");
        if (expected is InvalidDataException) Assert.Equal(expected.Message, actual!.Message);
        if (expected is not ApiException refused) return;
        Assert.Equal(refused.ResponseStatusCode, ((ApiException)actual!).ResponseStatusCode);
        Assert.Equal(((expected as Problem)?.Title, (expected as Problem)?.Detail), ((actual as Problem)?.Title, (actual as Problem)?.Detail));
    }

    /// <summary>Answers a read by its cursor: the first page, then the one behind "p1", "p2", ...</summary>
    private static Answer Paged(params string[] pages) => request => (200, pages[CursorOf(request) is { } cursor ? int.Parse(cursor[1..]) : 0]);

    private static string? CursorOf(LoopbackApiRequest request) => request.Body.Length > 0
        ? JsonNode.Parse(request.Body)!["cursor"]?.GetValue<string>() : request.Query.GetValueOrDefault("cursor");

    private static string PageJson(string items, string? next = null, string extra = "") =>
        $$"""{"items":[{{items}}],"page":{"has_more":{{(next is null ? "false" : "true")}},"next_cursor":{{JsonSerializer.Serialize(next)}}}{{extra}}}""";

    private static string Item(string id, string type = "movie") => $$"""{"content_id":"{{id}}","type":"{{type}}","title":"{{id}}"}""";

    /// <summary>One of each kind.</summary>
    private static Grid[] EveryKind() =>
    [
        Grid.Search("  dune +&= ö "), Grid.Search("x", "audiobook", true), Grid.Person("p/1", "series"), Grid.Person("2", audiobooks: true),
    ];

    [Fact]
    public async Task EveryKindPagesByCursorAndShowsATitleOnce()
    {
        foreach (var grid in EveryKind())
        {
            using var read = await SameAsync(Paged(
                PageJson(Item("a") + "," + Item("b") + "," + Item("a"), "p1", ""","total":9,"total_exact":true"""),
                PageJson(Item("b") + "," + Item("c"), "p2"), PageJson(Item("d"))), grid);
            Assert.Equal(3, read.Pages.Count);
        }
    }

    [Fact]
    public async Task OpaqueCursorsGoBackUnchanged()
    {
        const string Opaque = "opaque +/=?&%é";
        foreach (var grid in EveryKind())
        {
            using var read = await SameAsync(request => (200, CursorOf(request) is null ? PageJson(Item("a"), Opaque) : PageJson(Item("b"))), grid);
            Assert.Equal(Opaque, CursorOf(read.Requests[1]));
        }
    }

    [Fact]
    public async Task PagesWithoutAVisibleTitleAreReadPast()
    {
        foreach (var grid in EveryKind())
        {
            using var read = await SameAsync(Paged(PageJson(Item("b", "ebook"), "p1"), PageJson(Item("c", " Manga "), "p2"), PageJson(Item("a", "audiobook"), "p3"),
                PageJson(Item("s", "series") + "," + Item("m"))), grid);
            Assert.Equal(4, read.Requests.Count);
        }
        // A page without any title ends the grid.
        foreach (var grid in EveryKind())
            using (await SameAsync(Paged(PageJson("", "p1"), PageJson(Item("m"))), grid)) { }
    }

    [Theory]
    [InlineData("""{"has_more":true}""")]
    [InlineData("""{"has_more":true,"next_cursor":""}""")]
    [InlineData("""{"has_more":true,"next_cursor":" \t"}""")]
    [InlineData("""{"has_more":true,"next_cursor":"same"}""")]
    [InlineData("""{"has_more":false,"next_cursor":"stray"}""")]
    [InlineData("""{"has_more":false,"next_cursor":" "}""")]
    [InlineData("""{"next_cursor":"stray"}""")]
    [InlineData("null")]
    public async Task AContinuationThatLeadsNowhereIsRefused(string page)
    {
        foreach (var items in new[] { Item("a"), Item("e", "ebook"), "" })
            foreach (var grid in EveryKind())
                using (await SameAsync(_ => (200, $$"""{"items":[{{items}}],"page":{{page}}}"""), grid)) { }
    }

    [Fact]
    public async Task ACursorFromLongAgoIsRefusedToo()
    {
        var pages = Paged(PageJson(Item("a"), "p1"), PageJson(Item("b"), "p2"), PageJson(Item("c"), "p1"));
        foreach (var grid in EveryKind())
        {
            using var read = await SameAsync(pages, grid);
            Assert.IsType<InvalidDataException>(read.Error);
            Assert.Equal(2, read.Pages.Count);
        }
    }

    [Theory]
    [InlineData("{}")]
    [InlineData("""{"items":null}""")]
    [InlineData("""{"items":[],"total":0,"total_exact":true}""")]
    public async Task AnEmptyAnswerIsAnEmptyGrid(string json)
    {
        foreach (var grid in EveryKind())
        {
            using var read = await SameAsync(_ => (200, json), grid);
            Assert.Null(read.Error);
            Assert.Empty(read.Cards!.Rows);
        }
    }

    [Fact]
    public async Task AContinuationBelongsToItsQuery()
    {
        using var server = new LoopbackApiServer(_ => (200, PageJson(Item("a"), "p1")));
        using var client = SignedIn(server);
        var others = EveryKind().Concat(
            [Grid.Search("dune"), Grid.Search("x", "audiobook"), Grid.Search("x"), Grid.Person("p/1"), Grid.Person("p/1", "movie")]).ToArray();
        for (var i = 0; i < others.Length; i++)
        {
            var first = await others[i].Now(client, null, null, default);
            first.Cards!.Dispose();
            var asked = server.Requests.Length;
            var other = others[(i + 1) % others.Length];
            await Assert.ThrowsAsync<InvalidOperationException>(() => other.Now(client, first.Next, null, default));
            Assert.Equal(asked, server.Requests.Length);
        }
    }

    [Fact]
    public async Task AnUnchangedPageIsNotMadeAgain()
    {
        var title = "a";
        using var server = new LoopbackApiServer(_ => (200, PageJson(Item(title), "p1")));
        using var client = SignedIn(server);
        foreach (var grid in EveryKind())
        {
            title = "a";
            var first = await grid.Now(client, null, null, default);
            var again = await grid.Now(client, null, first.Digest, default);
            Assert.True(again is { Unchanged: true, Cards: null, Next: not null });
            Assert.Equal((first.Digest, first.Total, first.TotalExact), (again.Digest, again.Total, again.TotalExact));
            title = "b";
            var changed = await grid.Now(client, null, first.Digest, default);
            Assert.False(changed.Unchanged);
            Assert.Equal("b", changed.Cards!.ContentId(0));
            first.Cards!.Dispose();
            changed.Cards.Dispose();
        }
    }

    [Fact]
    public async Task RefusalsKeepTheServersWords()
    {
        foreach (var (status, json) in new[]
        {
            (404, """{"title":"Not found","detail":"Row removed","status":404}"""), (403, """{"type":"x/forbidden"}"""), (400, """{"title":"Bad request"}"""), (500, """{"detail":"Down"}"""),
        })
        {
            foreach (var grid in EveryKind())
            {
                using var first = await SameAsync(_ => (status, json), grid);
                Assert.IsAssignableFrom<ApiException>(first.Error);
                using var later = await SameAsync(request => CursorOf(request) is null ? (200, PageJson(Item("a"), "p1")) : (status, json), grid);
                Assert.IsAssignableFrom<ApiException>(later.Error);
            }
        }
    }

    [Fact]
    public async Task AStoppedReadEndsAtOnce()
    {
        using var server = new LoopbackApiServer(_ => null);
        using var client = SignedIn(server);
        foreach (var grid in EveryKind())
        {
            var asked = server.Requests.Length;
            using var cancelled = new CancellationTokenSource();
            cancelled.Cancel();
            await Assert.ThrowsAnyAsync<OperationCanceledException>(() => grid.Now(client, null, null, cancelled.Token));
            Assert.Equal(asked, server.Requests.Length);
        }
        using var cancel = new CancellationTokenSource(TimeSpan.FromMilliseconds(200));
        var error = await Assert.ThrowsAnyAsync<OperationCanceledException>(() => Grid.Search("x").Now(client, null, null, cancel.Token));
        Assert.Equal(cancel.Token, error.CancellationToken);
    }

    [Fact]
    public async Task AFoundEpisodeShowsItsOwnTitle()
    {
        const string Episodes = """
            {"content_id":"e","type":"episode","title":"Pilot","series_title":"Show","year":2020},
            {"content_id":"f","type":"episode","title":" ","series_title":"Show"},
            {"content_id":"g","type":" Episode","title":"Two","series_title":"Show"}
            """;
        foreach (var grid in EveryKind())
        {
            using (await SameAsync(_ => (200, PageJson(Episodes)), grid)) { }
        }
        using var found = await SameAsync(_ => (200, PageJson(Episodes)), Grid.Search("x"));
        Assert.Equal("Pilot", found.Cards!.Card(0)!.Title);
    }

    [Fact]
    public async Task FlagsAndRollbackWorkOnAGrid()
    {
        using var read = await SameAsync(Paged(PageJson(Item("a"), "p1"), PageJson(Item("b"))), Grid.Search("x"));
        bool Listed() => read.Cards!.Card(1)!.InWatchlist;
        Assert.False(Listed());
        read.Results.SetFlags(new("b", InWatchlist: true, Favorite: false, Played: false, ClearProgress: false));
        Assert.True(Listed());
        read.Results.RestoreFlags("b");
        Assert.False(Listed());
        Assert.Equal(["a", "b"], read.Ids);
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    [InlineData(3)]
    public async Task RandomGridsAreTheSame(int seed)
    {
        var rng = new Random(41000 + seed);
        var answers = new CatalogAnswerGenerator(rng);
        var pages = Array.Empty<string>();
        using var server = new LoopbackApiServer(request => Paged(pages)(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        for (var i = 0; i < 48; i++)
        {
            pages = answers.GridPages(rng.Next(1, 5));
            var type = answers.Pick(null, "movie", "series", "audiobook");
            var grid = i % 2 == 0 ? Grid.Search(answers.Text(), type, rng.Next(2) == 0) : Grid.Person(answers.Pick("1", "a/b"), type, rng.Next(2) == 0);
            var preset = i % 8 == 7 ? null : RustPortCatalogDifferentialTests.Presets[i % 8];
            using var read = await SameAsync(server, old, client, grid,
                (cards, page) => RustPortCatalogDifferentialTests.AssertSameGridJson(cards, page, answers, preset));
            Assert.Null(read.Error);
        }
    }
}
