using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>A library's Recommended (TvMixedLibraryScopeTest.kt, LibraryMediaScope.kt's bounded refill), read by both.</summary>
public sealed partial class LandingFeedTests
{
    private static Task<LandingRows> SameLibraryAsync(Answer answer, string? scope) => SameAsync(answer, LibraryToday(scope), LibraryNow(scope));

    private static Func<SiloClient, Task<Loaded>> LibraryToday(string? scope) => async client =>
    {
        var result = await LandingLoaderReference.Of(client).LibraryRecommendedAsync("7", Widths, scope);
        return new(result.Rows, result.Incomplete);
    };

    private static Func<SiloClient, Task<LandingRows>> LibraryNow(string? scope) => client => client.Landing.LibraryAsync("7", scope, Widths);

    /// <summary>A library with these sections (comma-separated), whose catalog answers by section and cursor.</summary>
    private static Answer Library(string sections, Func<string, string?, (int Status, string Json)?>? catalog = null) => request => request.Path switch
    {
        "/api/v2/library/7/sections" => (200, "{\"sections\":[" + sections + "]}"),
        "/api/v2/catalog" when catalog is not null => catalog(Parameter(request, "section_id")!, Parameter(request, "cursor")),
        "/api/v2/catalog" => (500, "{}"),
        _ => Home("{}")(request),
    };

    private static string? Parameter(LoopbackApiRequest request, string name) =>
        Parameters(request).SingleOrDefault(parameter => parameter.StartsWith(name + "=", StringComparison.Ordinal))?[(name.Length + 1)..];

    private static string[] Ids(LandingRows rows, int row = 0) =>
        Enumerable.Range(0, rows.Rows[row].Cards).Select(column => rows.Card(row, column)!.ContentId).ToArray();

    [Fact]
    public async Task ASeriesRowIsRefilledPastMovies()
    {
        var pages = 0;
        using var rows = await SameLibraryAsync(Library(
            """{"id":"recent","title":"Recent","item_limit":1,"total_count":1,"items":[{"content_id":"film","type":"movie"}]}""",
            (_, cursor) =>
            {
                Interlocked.Increment(ref pages);
                return cursor switch
                {
                    null => (200, """{"items":[{"content_id":"film","type":"movie"}],"page":{"has_more":true,"next_cursor":"opaque +/=?&é"}}"""),
                    "opaque +/=?&é" => (200, """{"items":[{"content_id":"show","type":"series"}],"page":{"has_more":false}}"""),
                    _ => (400, "{}"),
                };
            }), "series");
        Assert.Equal(new[] { "show" }, Ids(rows));
        Assert.Equal(("7", "series", true), (rows.Rows[0].LibraryId, rows.Rows[0].MediaScope, rows.Rows[0].ExploreAll));
        Assert.False(rows.Incomplete);
        Assert.Equal(4, pages);
    }

    [Fact]
    public async Task InlineProgressLeadsAndKeepsItsPayload()
    {
        using var rows = await SameLibraryAsync(Library(
            """{"id":"continue","section_type":"continue_watching","item_limit":2,"total_count":3,"items":[{"content_id":"episode","type":"episode","series_id":"show","series_title":"Show","position_seconds":73,"duration_seconds":1200,"item_source":"continue_watching"}]}""",
            (_, _) => (200, """{"items":[{"content_id":"other","type":"episode","series_id":"other-show","position_seconds":42,"duration_seconds":900,"item_source":"continue_watching"},{"content_id":"episode","type":"episode","position_seconds":1},{"content_id":"other","type":"episode"}],"page":{"has_more":true,"next_cursor":"unneeded"}}""")), "series");
        Assert.Equal(new[] { "episode", "other" }, Ids(rows));
        Assert.Equal((73d, 42d), (rows.Card(0, 0)!.PositionSeconds, rows.Card(0, 1)!.PositionSeconds));
        Assert.True(rows.Rows[0].Wide);
    }

    [Theory]
    [InlineData("customized")]
    [InlineData("is_custom")]
    public async Task AProfilesOwnRowIsNotRefilled(string flag)
    {
        using var rows = await SameLibraryAsync(Library("{\"id\":\"mine\",\"item_limit\":2,\"total_count\":21,\"" + flag +
            "\":true,\"items\":[{\"content_id\":\"show\",\"type\":\"series\"},{\"content_id\":\"film\",\"type\":\"movie\"}]}"), "series");
        Assert.Equal(new[] { "show" }, Ids(rows));
        Assert.True(rows.Incomplete);
    }

    [Theory]
    [InlineData(null, 1, 20, 20, 1)]
    [InlineData("movie", 1, 20, 20, 1)]
    [InlineData("movie", 30, 40, 40, 1)]
    [InlineData("series", 20, 1, 1, 0)]
    public async Task AFullOrExhaustedRowIsNotRefilled(string? scope, int limit, int total, int count, int expected)
    {
        using var rows = await SameLibraryAsync(Library(JsonSerializer.Serialize(new
        {
            id = "recent", item_limit = limit, total_count = total,
            items = Enumerable.Range(1, count).Select(id => new { content_id = id.ToString(), type = "movie" }),
        })), scope);
        Assert.Equal(expected, rows.Rows.Count);
        Assert.False(rows.Incomplete);
    }

    [Fact]
    public async Task ARefillEndsAfterEightPages()
    {
        var pages = 0;
        using var rows = await SameLibraryAsync(Library("""{"id":"recent","item_limit":1,"items":[{"content_id":"film","type":"movie"}]}""", (_, cursor) =>
        {
            Interlocked.Increment(ref pages);
            var next = int.Parse(cursor ?? "0") + 1;
            return (200, JsonSerializer.Serialize(new
            {
                items = new[] { new { content_id = $"film-{next}", type = "movie" } }, page = new { has_more = true, next_cursor = next.ToString() },
            }));
        }), "series");
        Assert.Empty(rows.Rows);
        Assert.True(rows.Incomplete);
        Assert.Equal(16, pages);
    }

    [Theory]
    [InlineData("""{"items":[{"content_id":"show","type":"series"}],"page":{"has_more":true}}""", 1)]
    [InlineData("""{"items":[{"content_id":"show","type":"series"}],"page":{"has_more":true,"next_cursor":" "}}""", 1)]
    [InlineData("""{"items":[{"content_id":"show","type":"series"}],"page":{"has_more":true,"next_cursor":"again"}}""", 1)]
    [InlineData("""{"items":[],"page":{"has_more":true,"next_cursor":"next"}}""", 0)]
    [InlineData("""{"items":[{"content_id":"show","type":"series"}]}""", 1, false)]
    [InlineData("""{"items":[{"type":"series"},{"type":"series"},{"content_id":"show","type":" Shows "}]}""", 2, false)]
    [InlineData("{}", 0, false)]
    [InlineData("null", 0, false)]
    [InlineData("", 0)]
    [InlineData("<html>", 0)]
    public async Task AnOddCatalogPageEndsTheRefill(string page, int cards, bool incomplete = true)
    {
        using var rows = await SameLibraryAsync(Library("""{"id":"recent","item_limit":20,"total_count":100,"items":[]}""", (_, _) => (200, page)), "series");
        Assert.Equal((cards, incomplete), (rows.Rows.Sum(row => row.Cards), rows.Incomplete));
    }

    private const string Short = """{"id":"recent","item_limit":20,"total_count":100,"items":[{"content_id":"show","type":"series"},{"content_id":"show","type":"series"}]}""";

    [Theory]
    [InlineData(500)]
    [InlineData(404)]
    public async Task AFailedRefillKeepsTheRowAndARejectedLoginDoesNot(int status)
    {
        using var rows = await SameLibraryAsync(Library(Short, (_, _) => (status, """{"title":"Unavailable"}""")), "series");
        Assert.Equal(new[] { "show" }, Ids(rows));
        Assert.True(rows.Incomplete);

        // Without a login to renew, the 401 is the result.
        using var server = new LoopbackApiServer(request => Library(Short, (_, _) => (401, """{"title":"Unauthorized"}"""))(request));
        using var client = new SiloClient(server.Uri, new Connection.ClientIdentity("d", "Test Xbox", "xbox", "Bale"));
        var expected = await Assert.ThrowsAsync<Problem>(() => LibraryToday("series")(client));
        var error = await Assert.ThrowsAsync<Problem>(() => LibraryNow("series")(client));
        Assert.Equal((expected.ResponseStatusCode, expected.Title), (error.ResponseStatusCode, error.Title));
    }

    [Fact]
    public async Task SeveralRowsKeepTheServersOrder()
    {
        var sections = Enumerable.Range(0, 7).Select(id => JsonSerializer.Serialize(new
        {
            id = id.ToString(), featured = id == 6, item_limit = 1, total_count = 1, items = new[] { new { content_id = "film", type = "movie" } },
        }));
        using var rows = await SameLibraryAsync(Library(string.Join(',', sections), (id, cursor) => (200, cursor is null
            ? """{"items":[{"content_id":"film","type":"movie"}],"page":{"has_more":true,"next_cursor":"next"}}"""
            : "{\"items\":[{\"content_id\":\"show-" + id + "\",\"type\":\"series\"}],\"page\":{\"has_more\":false}}")), "series");
        Assert.Equal(Enumerable.Range(0, 6).Select(id => id.ToString()), rows.Rows.Select(row => row.Id));
        Assert.Equal(Enumerable.Range(0, 6).Select(id => $"show-{id}"), Enumerable.Range(0, 6).SelectMany(row => Ids(rows, row)));
        Assert.False(rows.Incomplete);
    }

    [Fact]
    public async Task AStoppedReadEndsItsRefills()
    {
        using var asked = new SemaphoreSlim(0);
        using var server = new LoopbackApiServer(request => Library(Short, (_, _) =>
        {
            asked.Release();
            return null;
        })(request));
        using var client = SignedIn(server);
        using var cancel = new CancellationTokenSource();
        var read = client.Landing.LibraryAsync("7", "series", Widths, null, cancel.Token);
        Assert.True(await asked.WaitAsync(TimeSpan.FromSeconds(10)));
        cancel.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => read);
    }

    [Theory]
    [InlineData(null, "mixed", "m", "s", "e")]
    [InlineData("movie", "mixed", "m")]
    [InlineData("series", "mixed", "s", "e")]
    public async Task FeaturedRowsAreLeftOutAndTheScopeAppliesToCardsAndExploreAll(string? scope, string id, params string[] cards)
    {
        const string Sections = """
            {"id":"hero","featured":true,"items":[{"content_id":"h","type":"movie"}]},
            {"id":"mixed","title":"Mixed","section_type":"continue_watching","total_count":4,"item_limit":20,"items":[{"content_id":"m","type":"movie"},{"content_id":"s","type":"series"},{"content_id":"e","type":"episode"},{"content_id":"b","type":"ebook"}]},
            {"id":"books","items":[{"content_id":"b2","type":"ebook"}]}
            """;
        using var rows = await SameLibraryAsync(Library(Sections, (_, _) => (200, "{}")), scope);
        Assert.Equal((id, scope, "7"), (rows.Rows[0].Id, rows.Rows[0].MediaScope, rows.Rows[0].LibraryId));
        Assert.Equal(cards, Ids(rows));
        Assert.Single(rows.Rows);
    }

    [Theory]
    [InlineData(null)]
    [InlineData("movie")]
    public async Task ALibrarysCollectionRowKeepsEveryCard(string? scope)
    {
        using var rows = await SameLibraryAsync(Library(Collections), scope);
        Assert.Equal(new[] { "collection:library:10", "collection:library:11", "collection:user:10", "collection:user:12" }, Ids(rows));
        Assert.False(rows.Rows[0].ExploreAll);
        Assert.False(rows.Incomplete);
    }

    [Theory]
    [InlineData("{}")]
    [InlineData("""{"section_item_limit_max":10}""")]
    [InlineData("""{"section_item_limit_max":100}""")]
    public async Task ALibraryAsksForTheAdvertisedRowCap(string capabilities)
    {
        var library = Library("""{"id":"a","items":[{"content_id":"m","type":"movie"}]}""");
        using var rows = await SameLibraryAsync(request => request.Path == "/api/v2/home/capabilities" ? (200, capabilities) : library(request), null);
    }

    [Fact]
    public async Task AnUnchangedLibraryGivesTheRowsOnScreenPerScope()
    {
        using var server = new LoopbackApiServer(request => Library(Short, (_, _) => (200, """{"items":[{"content_id":"more","type":"series"}]}"""))(request));
        using var client = SignedIn(server);
        using var shown = await LibraryNow("series")(client);
        Assert.Same(shown, await client.Landing.LibraryAsync("7", "series", Widths, shown));
        using var unscoped = await client.Landing.LibraryAsync("7", null, Widths, shown);
        Assert.NotSame(shown, unscoped);
        Assert.DoesNotContain(server.Requests, request => request.Path.StartsWith("/api/v2/settings/", StringComparison.Ordinal));
    }

    [Fact]
    public async Task ARefusedLibraryKeepsTheServersWords()
    {
        Answer refused = request => request.Path.EndsWith("/sections", StringComparison.Ordinal)
            ? (404, """{"type":"x/not_found","title":"Not found","detail":"No such library","status":404}""") : (200, "{}");
        var error = Assert.IsType<Problem>(await SameFailureAsync(refused, LibraryToday(null), LibraryNow(null)));
        Assert.Equal((404, "No such library"), (error.ResponseStatusCode, error.Detail));
    }

    [Fact]
    public async Task RandomLibrariesGiveTheSameRows()
    {
        var answers = new CatalogAnswerGenerator(new Random(31100));
        var (sections, scope) = ("", (string?)null);
        // Any row's refill gets a page of titles with their own ids and mixed types.
        const string Page = """{"items":[{"content_id":"r1","type":"movie"},{"content_id":"r2","type":"series"},{"content_id":"r3","type":"episode","item_source":"in_progress"},{"content_id":"r4","type":"book"}]}""";
        using var server = new LoopbackApiServer(request => request.Path switch
        {
            "/api/v2/library/7/sections" => (200, sections),
            "/api/v2/catalog" => (200, Page),
            _ => (200, "{}"),
        });
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        for (var i = 0; i < 40; i++)
        {
            (sections, scope) = (answers.Sections(), answers.Pick(null, "movie", "series"));
            using var rows = await SameAsync(server, old, client, LibraryToday(scope), LibraryNow(scope));
        }
    }
}
