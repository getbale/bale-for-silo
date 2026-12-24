using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;
using static Bale.Core.Tests.GridFeedTests;
using MediaCard = Bale.Core.Tests.Reference.MediaCard;

namespace Bale.Core.Tests;

// The rows under a title that lead away from it (native/bale-core/src/title_calls/rows.rs).
public sealed partial class TitleFeedTests
{
    /// <returns>Today's cards, which Rust's page has too; null when both failed the same way.</returns>
    private static async Task<IReadOnlyList<MediaCard>?> SameSimilarAsync(LoopbackApiServer server, SiloClient old, SiloClient client, string id)
    {
        IReadOnlyList<MediaCard>? today = null;
        BaleCorePage? page = null;
        await SameCallAsync<int?>(server, old, client, async c => (today = await TitleLoaderReference.Of(c).SimilarAsync(id)).Count, async c =>
        {
            (_, page) = await c.Settings.Native!.CallForPageAsync("title.similar", BaleCoreApiJson.Default.JsonElement,
                arguments: json => json.WriteString("id", id));
            return page!.Rows().Sum(row => row.Cards);
        });
        using (page) if (today is not null) RustPortCatalogDifferentialTests.AssertSameGridCards(today, page!);
        return today;
    }

    /// <summary>What the call says besides its page.</summary>
    private sealed record CollectionsAnswer(string Title, PageCard? Collection, Dictionary<string, string> LibraryTypes);

    private static readonly JsonSerializerOptions FromRust = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
        RespectRequiredConstructorParameters = true,
    };

    private static async Task<(CollectionsAnswer? Answer, BaleCorePage? Page)> CollectionsInRustAsync(SiloClient client, string id = "m", string type = "movie")
    {
        var (answer, page) = await client.Settings.Native!.CallForPageAsync("title.collections", BaleCoreApiJson.Default.JsonElement, arguments: json =>
        {
            json.WriteString("id", id);
            json.WriteString("type", type);
        });
        return (answer.Deserialize<CollectionsAnswer>(FromRust), page);
    }

    /// <summary>The collections row from both, after the same reads in the same order.</summary>
    /// <returns>Today's row, which Rust's answer and page have too; null when there is none, or both failed the same way.</returns>
    private static async Task<ItemCollectionsRow?> SameCollectionsAsync(LoopbackApiServer server, SiloClient old, SiloClient client, string id = "m",
        string type = "movie")
    {
        ItemCollectionsRow? today = null;
        CollectionsAnswer? answer = null;
        BaleCorePage? page = null;
        var before = server.Requests.Length;
        await SameCallAsync(server, old, client, async c =>
        {
            try
            {
                today = await TitleLoaderReference.Of(c).CollectionsAsync(id, type);
            }
            catch (InvalidOperationException error)
            {
                // How every call in Rust says what its answer lacks.
                throw new InvalidDataException(error.Message);
            }
            return today is null ? null : Facts(today.Title, today.IsPreview, today.LibraryTypes);
        }, async c =>
        {
            (answer, page) = await CollectionsInRustAsync(c, id, type);
            return answer is null ? null : Facts(answer.Title, answer.Collection is not null, answer.LibraryTypes);
        });
        var paths = server.Requests[before..].Select(request => request.Path).ToArray();
        Assert.Equal(paths[..(paths.Length / 2)], paths[(paths.Length / 2)..]);
        Assert.Equal(today is null, page is null);
        if (today is null) return null;

        var cards = new MediaRow("", "", today.IsPreview ? "" : CollectionRowsReference.SectionType, false, CardShape.Poster, today.Cards);
        using (page) RustPortCatalogDifferentialTests.AssertSameRows([LandingRow.Of(cards)], page!);
        if (today.Collection is { } collection) RustPortCatalogDifferentialTests.AssertSameCard(new LandingCard(collection), answer!.Collection);
        return today;

        static string[] Facts(string title, bool isPreview, IEnumerable<KeyValuePair<string, string>> libraryTypes) =>
            [title, isPreview.ToString(), string.Join('\n', libraryTypes.OrderBy(library => library.Key, StringComparer.Ordinal))];
    }

    private static async Task<(ItemCollectionsRow? Row, string Reads)> SameCollectionsAsync(Answer answer, string id = "m", string type = "movie")
    {
        using var server = new LoopbackApiServer(request => answer(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        var row = await SameCollectionsAsync(server, old, client, id, type);
        return (row, string.Join(' ', server.Requests.Select(request => request.Path.Split('/')[^1]).Distinct()));
    }

    internal const string Capable = """{"revision":"r","state":"available","provider":"postgres","item_collections":true}""";
    private const string Libraries = """{"items":[{"id":"3","type":"movies"},{"id":"4","type":"shows"},{"id":"9","type":"ebooks"}]}""";

    private static string Card(string id, string title = "", string source = "library", string? library = "3", string? creator = null) =>
        $$"""{"id":"{{id}}","source":"{{source}}","title":"{{(title.Length > 0 ? title : "Collection " + id)}}","item_count":3"""
        + (library is null ? "" : $$""","library_id":"{{library}}" """.TrimEnd())
        + (creator is null ? "" : $$""","creator_profile_id":"{{creator}}" """.TrimEnd())
        + $$""","poster_url":"/p/{{id}}.jpg"}""";

    private static string Title(string id, string type = "movie") =>
        $$"""{"content_id":"{{type}}:{{id}}","type":"{{type}}","title":"Title {{id}}","year":2001,"poster_url":"/p/{{id}}.jpg"}""";

    private static string Body(IEnumerable<string> cards, IEnumerable<string>? preview = null) =>
        $$"""{"items":[{{string.Join(",", cards)}}],"preview_items":[{{string.Join(",", preview ?? [])}}]}""";

    /// <summary>A server where these collections hold the title; everything else can be replaced by the end of its path.</summary>
    private static Answer HeldBy(string collections, params (string Path, int Status, string Json)[] others) => request =>
        others.FirstOrDefault(other => request.Path.EndsWith(other.Path, StringComparison.Ordinal)) is { Path: not null } other
            ? (other.Status, other.Json)
            : (200, request.Path switch
            {
                "/api/v2/catalog/search/capabilities" => Capable,
                "/api/v2/user/libraries" => Libraries,
                _ => collections,
            });

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    public async Task RandomRowsUnderATitleAreTheSame(int seed)
    {
        var answers = new CatalogAnswerGenerator(new Random(70_000 + seed));
        Answer answer = _ => null;
        using var server = new LoopbackApiServer(request => answer(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        var kinds = new HashSet<string>();
        for (var i = 0; i < 300; i++)
        {
            var similar = answers.Similar();
            answer = _ => (200, similar);
            await SameSimilarAsync(server, old, client, answers.Pick("m", "c0", "c1", "s1", "a b/c?d=é&%41"));
            answer = HeldBy(answers.ItemCollections(), ("/libraries", 200, answers.Libraries()));
            var row = await SameCollectionsAsync(server, old, client, answers.Pick(Ids), answers.Pick("movie", "series", " Movie ", "SERIES"));
            kinds.Add(row is null ? "none" : row.IsPreview ? "preview" : "also in");
        }
        Assert.Equal(["also in", "none", "preview"], kinds.Order(StringComparer.Ordinal));
    }

    [Theory]
    [InlineData("""{"items":[{"content_id":"m","type":"movie"},{"content_id":"z","type":"movie"},{"content_id":"b","type":"ebook"},{"content_id":"b","type":"movie"},{"type":"movie"},{"content_id":"a","type":"audiobook"},{"content_id":"z","type":"movie"}]}""", "z", "b", "a")]
    [InlineData("""{"items":[{"content_id":"m","type":"movie"}]}""")]
    [InlineData("""{"items":null}""")]
    [InlineData("{}")]
    [InlineData("null")]
    [InlineData("[]")]
    [InlineData("")]
    public async Task SimilarTitlesAreThoseTvCanOpenEachOnce(string json, params string[] ids)
    {
        using var server = new LoopbackApiServer(_ => (200, json));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        Assert.Equal(ids, (await SameSimilarAsync(server, old, client, "m"))!.Select(card => card.ContentId));
        Assert.All(server.Requests, request => Assert.Equal("/api/v2/recommendations/similar/m", request.Path));
    }

    [Theory]
    [InlineData(404, """{"title":"Not found","detail":"No such title"}""")]
    [InlineData(500, """{"title":"Down"}""")]
    public async Task RefusedSimilarTitlesKeepTheServersWords(int status, string json)
    {
        using var server = new LoopbackApiServer(_ => (status, json));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        Assert.Null(await SameSimilarAsync(server, old, client, "m"));
    }

    private static string Personal(string id, string? creator = null) => Card(id, source: "user", library: null, creator: creator);

    /// <summary>
    /// Android TV cb2c32d8a (ItemCollectionsRowTest.kt, TvMediaTypeFiltersTest.kt; server faa406d listCatalogItemCollections): what the
    /// server says, the row as its title with its cards, and what was read for it.
    /// </summary>
    public static TheoryData<string, string?, string> CollectionRowCases => new()
    {
        { Body(Enumerable.Range(1, 15).Select(index => Card("c" + index))),
            "Also in: " + string.Join(", ", Enumerable.Range(1, 15).Select(index => "Collection c" + index)), "libraries" },
        { Body([Card("c", "Studio", library: "4")], Enumerable.Range(1, 8).Select(index => Title("t" + index))),
            "Studio: Title t1, Title t2, Title t3, Title t4, Title t5, Title t6", "libraries" },
        // The limit comes first; then go repeats and what TV can't open.
        { Body([Card("c")], [Title("1"), Title("1"), Title("2", "ebook"), Title("3"), Title("4"), Title("5"), Title("6")]),
            "Collection c: Title 1, Title 3, Title 4, Title 5", "libraries" },
        { Body([Card("c")]), "Also in: Collection c", "libraries" },
        { Body([]), null, "" },
        { Body([], [Title("t")]), null, "" },
        { Body([Personal("mine", "me"), Personal("ours")]), "Also in: Collection mine, Collection ours", "" },
        { Body([Card("c"), Personal("shared", "other")]), "Also in: Collection c, Collection shared", "libraries" },
        // A preview shows its collection only as a heading.
        { Body([Personal("shared", "other")], [Title("t")]), "Collection shared: Title t", "" },
        { Body([Card("c"), Card("", source: "user"), Card("no", library: null), Card("no", source: "elsewhere"), Card("c", "Repeat")],
            ["""{"content_id":" ","type":"movie"}""", Title("t")]), "Collection c: Title t", "libraries" },
        // The same id of the server's and of a profile's.
        { Body([Card("1"), Personal("1"), Card("1", library: "4")]), "Also in: Collection 1, Collection 1", "libraries" },
        // Two can be opened and one shows: no preview.
        { Body([Card("books", library: "9"), Card("films", library: "03")], [Title("t")]), "Also in: Collection films", "libraries" },
        { Body([Card("books", library: "9")], [Title("t")]), null, "libraries" },
        { Body([Card("shelf")], [Title("b", "ebook")]), "Also in: Collection shelf", "libraries" },
    };

    [Theory]
    [MemberData(nameof(CollectionRowCases))]
    public async Task ACollectionsRowIsTheSame(string collections, string? expected, string read)
    {
        var (row, reads) = await SameCollectionsAsync(HeldBy(collections));
        Assert.Equal(expected, row is null ? null : row.Title + ": " + string.Join(", ", row.Cards.Select(card => card.Title)));
        Assert.Equal(("capabilities collections " + read).TrimEnd(), reads);
    }

    [Fact]
    public async Task TheConsoleToolListsTheSameRow()
    {
        var answer = HeldBy(Body([Card("c", "Studio")], [Title("a"), Title("b")]));
        using var server = new LoopbackApiServer(request => answer(request));
        using var client = SignedIn(server);
        var preview = await client.Detail.CollectionsRowAsync("m", "movie");
        Assert.Equal(("Studio", true), (preview!.Title, preview.IsPreview));
        Assert.Equal(["movie:a", "movie:b"], preview.Cards.Select(card => card.ContentId));
        // CatalogRepository sizes the cards as a poster rail; Bale's title page has no library to send.
        var asked = Assert.Single(server.Requests, request => request.Path == "/api/v2/catalog/items/m/collections");
        Assert.Equal(["poster_width=260"], asked.Parameters);

        answer = HeldBy(Body([Card("c", "Studio"), Personal("mine", "me")]));
        var alsoIn = await client.Detail.CollectionsRowAsync("m", "movie");
        Assert.Equal(("Also in", false), (alsoIn!.Title, alsoIn.IsPreview));
        Assert.Equal(["Studio", "Collection mine"], alsoIn.Cards.Select(card => card.Title));

        answer = HeldBy(Body([]));
        Assert.Null(await client.Detail.CollectionsRowAsync("m", "movie"));
    }

    [Fact]
    public async Task TheRowInRustReadsNoProfiles()
    {
        var answer = HeldBy(Body([Personal("1", "me"), Personal("2", "other")]));
        using var server = new LoopbackApiServer(request => answer(request));
        using var client = SignedIn(server);
        var (_, page) = await CollectionsInRustAsync(client);
        page!.Dispose();
        Assert.DoesNotContain(server.Requests, request => request.Path.EndsWith("/profiles", StringComparison.Ordinal));
    }

    [Theory]
    [InlineData("episode")]
    [InlineData("season")]
    [InlineData("audiobook")]
    [InlineData("")]
    [InlineData("movie", " ")]
    public async Task OnlyAMovieOrSeriesAsksForItsCollections(string type, string id = "m") =>
        Assert.Equal((null, ""), await SameCollectionsAsync(HeldBy(Body([Card("c")])), id, type));

    [Theory]
    [InlineData("""{"item_collections":false}""")]
    [InlineData("""{"item_collections":"true"}""")]
    [InlineData("{}")]
    [InlineData("null")]
    [InlineData("")]
    public async Task AServerWithoutTheReadIsNotAskedForCollections(string capabilities) =>
        Assert.Equal((null, "capabilities"), await SameCollectionsAsync(HeldBy(Body([Card("c")]), ("/capabilities", 200, capabilities))));

    [Theory]
    [InlineData("/capabilities", 403, """{"title":"Forbidden","detail":"Not for this profile"}""")]
    [InlineData("/capabilities", 500, """{"title":"Down"}""")]
    [InlineData("/collections", 404, """{"title":"Not found","detail":"No such title"}""")]
    [InlineData("/collections", 200, "{}")]
    [InlineData("/collections", 200, "")]
    [InlineData("/collections", 200, """{"items":[]}""")]
    [InlineData("/collections", 200, """{"items":null,"preview_items":[]}""")]
    [InlineData("/libraries", 500, """{"title":"Down"}""")]
    [InlineData("/libraries", 200, "<html>")]
    public async Task AFailedReadFailsTheCollectionsRow(string path, int status, string json)
    {
        var answer = HeldBy(Body([Card("c"), Personal("shared", "other")]), (path, status, json));
        using var server = new LoopbackApiServer(request => answer(request));
        using var client = SignedIn(server);
        await Assert.ThrowsAnyAsync<Exception>(() => CollectionsInRustAsync(client));
        // Today's message for an empty answer has the title's id in it.
        if (json.Length > 0) await SameCollectionsAsync(answer);
    }

    [Theory]
    [InlineData("/capabilities")]
    [InlineData("/collections")]
    [InlineData("/libraries")]
    public async Task ARejectedLoginIsRenewedOnceAndThenEndsTheCollectionsRow(string path)
    {
        var held = HeldBy(Body([Card("c"), Personal("shared", "other")]));
        Answer Rejecting(string? accepted) => request =>
            request.Path == "/api/v2/auth/refresh" ? (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""")
            : request.Path.EndsWith(path, StringComparison.Ordinal) && request.Bearer != accepted ? (401, """{"title":"Unauthorized","detail":"Not you"}""")
            : held(request);
        using var server = new LoopbackApiServer(request => Rejecting("new")(request));
        using var client = SignedIn(server);
        var (answer, page) = await CollectionsInRustAsync(client);
        page!.Dispose();
        Assert.Equal("Also in", answer!.Title);

        using var rejecting = new LoopbackApiServer(request => Rejecting(null)(request));
        using var ended = SignedIn(rejecting);
        var error = await Assert.ThrowsAsync<Problem>(() => CollectionsInRustAsync(ended));
        Assert.Equal((401, "Not you"), (error.ResponseStatusCode, error.Detail));
    }
}
