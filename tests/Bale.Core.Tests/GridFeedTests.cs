using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

/// <summary>
/// The grid pages' reads in Rust (native/bale-core/src/grid_calls.rs) against today's C# loaders: one server answers both, and
/// cards, totals, paging, failures and requests must be the same.
/// </summary>
public sealed partial class GridFeedTests
{
    private static readonly ArtworkWidths Widths = new(208, 1920, 880, 372);

    internal delegate (int Status, string Json)? Answer(LoopbackApiRequest request);

    /// <param name="Next">Today's continuation; null at the end.</param>
    private sealed record Page(IReadOnlyList<MediaCard> Cards, long? Total, bool TotalExact, bool? LibraryHasItems, object? Next)
    {
        public static Page Of(SearchResultPage page) => new(page.Cards, page.Total, page.TotalExact, null, page.Continuation);
    }

    /// <summary>One grid, read by today's loader and by Rust.</summary>
    private sealed record Grid(Func<SiloClient, object?, CancellationToken, Task<Page>> Today,
        Func<SiloClient, GridContinuation?, string?, CancellationToken, Task<GridPageResult>> Now)
    {
        public static Grid Section(SectionBrowseSource section, ArtworkWidths? widths = null) => new(
            async (client, after, cancel) => Page.Of(await client.Browse.SectionPageAsync(section, widths ?? Widths, (SearchContinuation?)after, cancel)),
            (client, after, shown, cancel) => client.Grids.SectionAsync(section, widths ?? Widths, after, shown, cancel));

        public static Grid Search(string query, string? type = null, bool audiobooks = false) => new(
            async (client, after, cancel) => Page.Of(await client.Browse.SearchPageAsync(query, Widths, type, (SearchContinuation?)after, audiobooks,
                cancellationToken: cancel)),
            (client, after, shown, cancel) => client.Grids.SearchAsync(query, type, audiobooks, Widths, after, shown, cancel));

        public static Grid Person(string id, string? type = null, bool audiobooks = false) => new(
            async (client, after, cancel) => Page.Of(await client.Browse.PersonWorksPageAsync(id, Widths, type, (SearchContinuation?)after, audiobooks, cancel)),
            (client, after, shown, cancel) => client.Grids.PersonAsync(id, type, audiobooks, Widths, after, shown, cancel));

        public static Grid History(ArtworkWidths? widths = null)
        {
            var source = new HistoryCatalogSource();
            return new(async (client, after, cancel) => Page.Of(await source.LoadPageAsync(client.Browse, widths ?? Widths, (SearchContinuation?)after, cancel)),
                (client, after, shown, cancel) => client.Grids.HistoryAsync(widths ?? Widths, after, shown, cancel));
        }

        public static Grid Browse(LibraryBrowseQuery query, ArtworkWidths? widths = null) => new(
            async (client, after, cancel) =>
            {
                var page = await client.LibraryBrowse.LoadAsync(query, widths ?? Widths, (LibraryBrowseContinuation?)after, cancel);
                return new Page(page.Cards, page.Total, page.Total is not null, page.LibraryHasItems, page.Continuation);
            },
            (client, after, shown, cancel) => client.Grids.BrowseAsync(query, widths ?? Widths, after, shown, cancel));
    }

    internal static SiloClient SignedIn(LoopbackApiServer server)
    {
        var client = new SiloClient(server.Uri, new ClientIdentity("device", "Test Xbox", "xbox", "Bale"));
        client.SignIn(new TokenPair { AccessToken = "old", RefreshToken = "refresh", ExpiresIn = 3600 }, "me", "proof");
        return client;
    }

    /// <summary>What a server was asked, in order; a body as its JSON, members in their order.</summary>
    private static string[] Asked(IEnumerable<LoopbackApiRequest> requests) => requests.Select(request =>
        $"{request.Method} {request.Path} {string.Join(' ', Parameters(request).Order(StringComparer.Ordinal))} "
        + (request.Body.Length == 0 ? "" : JsonNode.Parse(request.Body)!.ToJsonString())).ToArray();

    private static IEnumerable<string> Parameters(LoopbackApiRequest request) =>
        request.Target.Split('?').Skip(1).SelectMany(query => query.Split('&')).Select(Uri.UnescapeDataString);

    private static Dictionary<string, string> Query(LoopbackApiRequest request) =>
        Parameters(request).Select(parameter => parameter.Split('=', 2)).ToDictionary(pair => pair[0], pair => pair[1]);

    /// <summary>What reading a grid to its end gave: its cards, its pages' facts, and how it failed.</summary>
    private sealed class Read : IDisposable
    {
        public GridCards? Cards { get; set; }
        public List<GridPageResult> Pages { get; } = [];
        public List<LoopbackApiRequest> Requests { get; } = [];
        public Exception? Error { get; set; }
        public string[] Ids => Enumerable.Range(0, Cards?.Count ?? 0).Select(index => Cards!.Card(0, index)!.ContentId).ToArray();
        public void Dispose() => Cards?.Dispose();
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
        var today = new CatalogGridResults();
        var request = today.Begin();
        object? before = null;
        GridContinuation? after = null;
        for (var pages = 0; pages < 50; pages++)
        {
            var start = server.Requests.Length;
            Page? expected = null;
            GridPageResult? actual = null;
            var expectedError = await Record.ExceptionAsync(async () => expected = await grid.Today(old, before, default));
            var middle = server.Requests.Length;
            read.Error = await Record.ExceptionAsync(async () => actual = await grid.Now(client, after, null, default));
            var asked = server.Requests;
            Assert.Equal(string.Join('\n', Asked(asked[start..middle])), string.Join('\n', Asked(asked[middle..])));
            read.Requests.AddRange(asked[middle..]);
            AssertSameError(expectedError, read.Error);
            if (expected is null || actual is null) return read;

            Assert.Equal((expected.Total, expected.TotalExact, expected.LibraryHasItems, expected.Next is null),
                (actual.Total, actual.TotalExact, actual.LibraryHasItems, actual.Next is null));
            Assert.False(actual.Unchanged);
            RustPortCatalogDifferentialTests.AssertSameGridCards(expected.Cards.DistinctBy(card => card.ContentId).ToList(), actual.Cards!.Page);
            read.Pages.Add(actual);

            var had = today.Items.Count;
            Assert.True(today.Apply(request with { Append = pages > 0 }, new SearchResultPage(expected.Cards, 0, false, expected.Next as SearchContinuation)));
            if (read.Cards is { } cards)
            {
                (read.Cards, var added) = cards.Append(actual.Cards);
                Assert.Equal(today.Items.Count - had, added);
                cards.Dispose();
                actual.Cards.Dispose();
            }
            else read.Cards = actual.Cards;
            RustPortCatalogDifferentialTests.AssertSameGridCards(today.Items, read.Cards.Page);
            compare?.Invoke(today.Items, read.Cards.Page);
            if (actual.Next is null) return read;
            (before, after) = (expected.Next, actual.Next);
        }
        throw new InvalidOperationException("The grid doesn't end.");
    }

    private static void AssertSameError(Exception? expected, Exception? actual)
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
        ? JsonNode.Parse(request.Body)!["cursor"]?.GetValue<string>() : Query(request).GetValueOrDefault("cursor");

    private static string PageJson(string items, string? next = null, string extra = "") =>
        $$"""{"items":[{{items}}],"page":{"has_more":{{(next is null ? "false" : "true")}},"next_cursor":{{JsonSerializer.Serialize(next)}}}{{extra}}}""";

    private static string Item(string id, string type = "movie") => $$"""{"content_id":"{{id}}","type":"{{type}}","title":"{{id}}"}""";

    private static LibraryBrowseQuery Library(LibraryBrowseFilter? filter = null, string? type = "movie") => new("7", type, filter ?? new());

    private static LibraryBrowseFilter Facets(LibraryFacet facet, params string[] values) => new()
    {
        Facets = new() { Values = new Dictionary<LibraryFacet, IReadOnlyList<string>> { [facet] = values } },
    };

    /// <summary>One of each kind.</summary>
    private static Grid[] EveryKind() =>
    [
        Grid.Section(new("recent", "Recent")), Grid.Section(new("recent", "Recent", "12", "movie")), Grid.Search("  dune +&= ö "),
        Grid.Search("x", "audiobook", true), Grid.Person("p/1", "series"), Grid.History(), Grid.Browse(Library()),
        Grid.Browse(Library(Facets(LibraryFacet.Genre, "Drama"))), Grid.Browse(new(null, null, new(), PersonalList: "watchlist")),
        Grid.Browse(new(null, null, new(), "c1", true)), Grid.Browse(new("7", "series", new(), "c1")),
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
        // Without a title at all: only History reads past an empty page.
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
    public async Task AContinuationBelongsToItsQueryAndWidths()
    {
        using var server = new LoopbackApiServer(_ => (200, PageJson(Item("a"), "p1")));
        using var client = SignedIn(server);
        var smaller = Widths with { Poster = 100 };
        var others = EveryKind().Concat(
        [
            Grid.Section(new("recent", "Recent"), smaller), Grid.Section(new("recent", "Recent", "12")), Grid.Search("dune"), Grid.Search("x", "audiobook"),
            Grid.Person("p/1"), Grid.History(smaller), Grid.Browse(Library(), smaller), Grid.Browse(Library(new() { NamePrefix = "A" })),
            Grid.Browse(Library(new() { Sort = LibrarySortOption.Title })), Grid.Browse(Library(new() { Descending = false })),
            Grid.Browse(Library(Facets(LibraryFacet.Genre, "Crime"))), Grid.Browse(new(null, null, new(), PersonalList: "favorites")),
        ]).ToArray();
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
            Assert.Equal("b", changed.Cards!.Card(0, 0)!.ContentId);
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
        var error = await Assert.ThrowsAnyAsync<OperationCanceledException>(() => Grid.History().Now(client, null, null, cancel.Token));
        Assert.Equal(cancel.Token, error.CancellationToken);
    }

    [Theory]
    [InlineData("", null)]
    [InlineData("  ", null)]
    [InlineData("recent", "")]
    [InlineData("recent", "0")]
    [InlineData("recent", "-1")]
    [InlineData("recent", "x")]
    public async Task ABadSectionIsRefusedBeforeARequest(string id, string? libraryId)
    {
        using var read = await SameAsync(_ => (200, "{}"), Grid.Section(new(id, "Row", libraryId)));
        Assert.IsAssignableFrom<ArgumentException>(read.Error);
        Assert.Empty(read.Requests);
    }

    [Fact]
    public async Task AnUnknownSavedListIsRefusedBeforeARequest()
    {
        using var read = await SameAsync(_ => (200, "{}"), Grid.Browse(new(null, null, new(), PersonalList: "seen")));
        Assert.IsType<ArgumentException>(read.Error);
        Assert.Empty(read.Requests);
    }

    [Theory]
    [InlineData(null)]
    [InlineData("movie")]
    [InlineData("series")]
    [InlineData("audiobook")]
    public async Task ASectionShowsItsScopeOnly(string? scope)
    {
        var types = new[] { "movie", " Movies ", "film", "series", "show", " SHOWS ", "tv", "episode", "season", "audiobook", "audiobooks", "ebook", "music", "" };
        var items = string.Join(",", types.Select((type, index) => Item("i" + index, type)));
        using var read = await SameAsync(_ => (200, PageJson(items)), Grid.Section(new("mixed", "New", "12", scope)));
        Assert.NotEmpty(read.Ids);
        Assert.DoesNotContain("type", Query(Assert.Single(read.Requests)).Keys);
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
            using var read = await SameAsync(_ => (200, PageJson(Episodes)), grid);
            if (read.Ids.Contains("e") && read.Requests[0].Path.EndsWith("/history", StringComparison.Ordinal)) Assert.Equal("Show", read.Cards!.Card(0, 0)!.Title);
        }
        using var found = await SameAsync(_ => (200, PageJson(Episodes)), Grid.Search("x"));
        Assert.Equal("Pilot", found.Cards!.Card(0, 0)!.Title);
    }

    [Fact]
    public async Task HistoryListsATitleOnceAcrossItsPages()
    {
        using var read = await SameAsync(Paged(PageJson(Item("a") + "," + Item("b"), "p1"), PageJson(Item("a") + "," + Item("b"), "p2"),
            PageJson("", "p3"), PageJson(Item("b") + "," + Item("c") + "," + Item("", "movie") + "," + Item(" "))), Grid.History());
        Assert.Equal(["a", "b", "c"], read.Ids);
        // The pages with nothing new are read past.
        Assert.Equal((2, 4), (read.Pages.Count, read.Requests.Count));
    }

    [Theory]
    [InlineData("""{"items":[{"content_id":"a","type":"movie"}]}""", true)]
    [InlineData("""{"items":[]}""", false)]
    [InlineData("{}", false)]
    public async Task AnEmptyFilteredLibraryIsAskedWhetherItHasTitles(string probe, bool has)
    {
        Answer answer = request => (200, Query(request).GetValueOrDefault("limit") == "1" ? probe : """{"items":[]}""");
        foreach (var filter in new[] { new() { NamePrefix = "A" }, Facets(LibraryFacet.Genre, "Drama"), Facets(LibraryFacet.Decade, "x") })
        {
            using var library = await SameAsync(answer, Grid.Browse(Library(filter)));
            Assert.Equal(has, library.Pages[0].LibraryHasItems);
            Assert.Equal(2, library.Requests.Count);
            using (await SameAsync(answer, Grid.Browse(new("7", "movie", filter, "c1", true)))) { }
            using (await SameAsync(answer, Grid.Browse(new(null, null, filter, "c1")))) { }
            using var saved = await SameAsync(answer, Grid.Browse(new(null, "movie", filter, PersonalList: "favorites")));
            Assert.Single(saved.Requests);
        }
        using var plain = await SameAsync(answer, Grid.Browse(Library()));
        Assert.Equal((false, 1), (plain.Pages[0].LibraryHasItems, plain.Requests.Count));
        // A library of hidden titles only has titles.
        using var hidden = await SameAsync(_ => (200, PageJson(Item("e", "ebook"))), Grid.Browse(Library()));
        Assert.True(hidden.Pages[0].LibraryHasItems);
        using var failed = await SameAsync(request => Query(request).GetValueOrDefault("limit") == "1" ? (500, """{"title":"Down"}""") : (200, "{}"),
            Grid.Browse(Library(new() { NamePrefix = "A" })));
        Assert.IsAssignableFrom<ApiException>(failed.Error);
    }

    [Fact]
    public async Task FacetsArePostedAsTypedGroups()
    {
        var values = new Dictionary<LibraryFacet, IReadOnlyList<string>>
        {
            [LibraryFacet.Genre] = ["Sci-Fi & Fantasy", "Drama", "é\"<"], [LibraryFacet.Decade] = ["2010", "1990"],
            [LibraryFacet.DynamicRange] = ["hdr", "dolby_vision"], [LibraryFacet.WatchStatus] = ["unwatched"], [LibraryFacet.Series] = ["S"],
        };
        var filter = new LibraryBrowseFilter { Sort = LibrarySortOption.Title, Descending = false, NamePrefix = "0-9", Facets = new() { MatchAll = false, Values = values } };
        using var read = await SameAsync(Paged(PageJson(Item("a"), "p1"), PageJson(Item("b"))), Grid.Browse(Library(filter)));
        Assert.All(read.Requests, request => Assert.Equal("POST /api/v2/catalog/query", request.Method + " " + request.Path));
        Assert.All(read.Requests, request => Assert.Equal(4, Query(request).Count));
        var body = JsonNode.Parse(read.Requests[1].Body)!;
        Assert.Equal(("p1", "any", "asc", "title"), ((string)body["cursor"]!, (string)body["match"]!, (string)body["order"]!, (string)body["sort"]!));
        Assert.Equal("""["1990","1999"]""", body["groups"]![2]!["rules"]![0]!["value"]!.ToJsonString());
        foreach (var status in new[] { "unwatched", "in_progress", "watched", "favorited", "watchlist", "new" })
            using (await SameAsync(_ => (200, PageJson(Item("a"))), Grid.Browse(Library(Facets(LibraryFacet.WatchStatus, status))))) { }
    }

    [Fact]
    public async Task FlagsAndRollbackWorkOnAGrid()
    {
        using var read = await SameAsync(Paged(PageJson(Item("a"), "p1"), PageJson(Item("b"))), Grid.Browse(Library()));
        using var flagged = read.Cards!.WithFlags(new("b", InWatchlist: true, Favorite: false, Played: false, ClearProgress: false));
        using var restored = flagged.WithCardsFrom(read.Cards, "b");
        Assert.Equal((false, true, false), (read.Cards.Card(0, 1)!.InWatchlist, flagged.Card(0, 1)!.InWatchlist, restored.Card(0, 1)!.InWatchlist));
        // An edited grid still takes its next page.
        var (more, added) = flagged.Append(restored);
        using (more) Assert.Equal((0, 2, true), (added, more.Count, more.Card(0, 1)!.InWatchlist));
    }

    private static LibraryBrowseQuery RandomQuery(CatalogAnswerGenerator answers, Random rng)
    {
        var values = new Dictionary<LibraryFacet, IReadOnlyList<string>>();
        foreach (var facet in Enum.GetValues<LibraryFacet>())
        {
            if (rng.Next(6) != 0) continue;
            values[facet] = facet switch
            {
                LibraryFacet.WatchStatus => [answers.Pick("unwatched", "in_progress", "watched", "favorited", "watchlist", "other")],
                LibraryFacet.Decade => Some("2020", "1990", " 2000 ", "+5", "-3", "x", "", "2147483647", "2147483648", "1,990", "19.0"),
                LibraryFacet.DynamicRange => Some("hdr", "dolby_vision", "sdr"),
                _ => Some("Drama", "Sci-Fi & Fantasy", "日本", "é", "É", "a", "\"q\"", "", " ", "😀", "ﬀ", "<b>"),
            };
        }
        string[] Some(params string[] from) => from.Where(_ => rng.Next(3) == 0).OrderBy(_ => rng.Next()).ToArray();
        var filter = new LibraryBrowseFilter
        {
            Sort = answers.Pick(LibrarySortOption.CollectionOrder, LibrarySortOption.Title, LibrarySortOption.DateAdded),
            Descending = answers.Pick(true, false), NamePrefix = answers.Pick(null, null, "A", "0-9", "Ä", ""),
            Facets = new() { MatchAll = answers.Pick(true, false), Values = values },
        };
        return new(answers.Pick(null, "7", "", "a b"), answers.Pick(null, "movie", "series", "audiobook", ""), filter,
            answers.Pick(null, null, "c 1", ""), answers.Pick(true, false), answers.Pick(null, null, null, "favorites", "watchlist"));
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
            var grid = (i % 6) switch
            {
                0 => Grid.Section(new("row", "Row", answers.Pick(null, "3"), answers.Pick(null, "movie", "series"))),
                1 => Grid.Search(answers.Text(), type, rng.Next(2) == 0),
                2 => Grid.Person(answers.Pick("1", "a/b"), type, rng.Next(2) == 0),
                3 => Grid.History(),
                _ => Grid.Browse(RandomQuery(answers, rng)),
            };
            var preset = i % 8 == 7 ? null : RustPortCatalogDifferentialTests.Presets[i % 8];
            using var read = await SameAsync(server, old, client, grid,
                (cards, page) => RustPortCatalogDifferentialTests.AssertSameGridJson(cards, page, answers, preset));
            Assert.Null(read.Error);
        }
    }
}
