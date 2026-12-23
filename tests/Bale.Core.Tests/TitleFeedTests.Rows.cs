using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;
using static Bale.Core.Tests.GridFeedTests;
using static Bale.Core.Tests.ItemCollectionsTests;

namespace Bale.Core.Tests;

// The rows under a title that lead away from it (native/bale-core/src/title_calls/rows.rs). The page still shows those of DetailFeed.
public sealed partial class TitleFeedTests
{
    /// <returns>Today's cards, which Rust's page has too; null when both failed the same way.</returns>
    private static async Task<IReadOnlyList<MediaCard>?> SameSimilarAsync(LoopbackApiServer server, SiloClient old, SiloClient client, string id)
    {
        IReadOnlyList<MediaCard>? today = null;
        BaleCorePage? page = null;
        await SameCallAsync<int?>(server, old, client, async c => (today = await c.Detail.SimilarAsync(id)).Count, async c =>
        {
            (_, page) = await c.Settings.Native!.CallForPageAsync("title.similar", BaleCoreApiJson.Default.JsonElement,
                arguments: json => json.WriteString("id", id));
            return page!.Rows().Sum(row => row.Cards);
        });
        using (page) if (today is not null) RustPortCatalogDifferentialTests.AssertSameGridCards(today, page!);
        return today;
    }

    /// <summary>What the call says besides its page.</summary>
    private sealed record CollectionsAnswer(string Title, PageCard? Collection, string[] Captions, Dictionary<string, string> LibraryTypes);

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
                today = await c.Detail.CollectionsAsync(Movie(id) with { Type = type });
            }
            catch (InvalidOperationException error)
            {
                // How every call in Rust says what its answer lacks.
                throw new InvalidDataException(error.Message);
            }
            // The second line of a preview's titles is no caption of the row.
            return today is null ? null : Facts(today.Title, today.IsPreview,
                today.IsPreview ? [] : today.Cards.Select(card => card.Subtitle), today.LibraryTypes);
        }, async c =>
        {
            (answer, page) = await CollectionsInRustAsync(c, id, type);
            return answer is null ? null : Facts(answer.Title, answer.Collection is not null, answer.Captions, answer.LibraryTypes);
        });
        var paths = server.Requests[before..].Select(request => request.Path).ToArray();
        Assert.Equal(paths[..(paths.Length / 2)], paths[(paths.Length / 2)..]);
        Assert.Equal(today is null, page is null);
        if (today is null) return null;

        var cards = new MediaRow("", "", today.IsPreview ? "" : CollectionRows.SectionType, false, CardShape.Poster, today.Cards);
        using (page) RustPortCatalogDifferentialTests.AssertSameRows([LandingRow.Of(cards)], page!);
        if (today.Collection is { } collection) RustPortCatalogDifferentialTests.AssertSameCard(new LandingCard(collection), answer!.Collection);
        return today;

        static string[] Facts(string title, bool isPreview, IEnumerable<string?> captions, IEnumerable<KeyValuePair<string, string>> libraryTypes) =>
            [title, isPreview.ToString(), string.Join('\n', captions), string.Join('\n', libraryTypes.OrderBy(library => library.Key, StringComparer.Ordinal))];
    }

    private static async Task<(ItemCollectionsRow? Row, string Reads)> SameCollectionsAsync(Answer answer, string id = "m", string type = "movie",
        string? profile = "me")
    {
        using var server = new LoopbackApiServer(request => answer(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        foreach (var c in new[] { old, client })
            if (profile != "me") c.UseProfile(profile);
        var row = await SameCollectionsAsync(server, old, client, id, type);
        return (row, string.Join(' ', server.Requests.Select(request => request.Path.Split('/')[^1]).Distinct()));
    }

    /// <summary>A server where these collections hold the title; everything else can be replaced by the end of its path.</summary>
    private static Answer HeldBy(string collections, params (string Path, int Status, string Json)[] others) => request =>
        others.FirstOrDefault(other => request.Path.EndsWith(other.Path, StringComparison.Ordinal)) is { Path: not null } other
            ? (other.Status, other.Json)
            : (200, request.Path switch
            {
                "/api/v2/catalog/search/capabilities" => Capable,
                "/api/v2/user/libraries" => Libraries,
                "/api/v2/profiles" => """{"items":[{"id":"me","name":"Me"},{"id":"other","name":"Alex"},{"id":"third","name":" "}]}""",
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
            answer = HeldBy(answers.ItemCollections(), ("/libraries", 200, answers.Libraries()), ("/profiles", 200, answers.Profiles()));
            var row = await SameCollectionsAsync(server, old, client, answers.Pick(Ids), answers.Pick("movie", "series", " Movie ", "SERIES"));
            kinds.Add(row is null ? "none" : row.IsPreview ? "preview"
                : row.Cards.Any(card => card.Subtitle!.StartsWith("by ", StringComparison.Ordinal)) ? "another's" : "also in");
        }
        Assert.Equal(["also in", "another's", "none", "preview"], kinds.Order(StringComparer.Ordinal));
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

    private static string Personal(string id, string? creator = null, long count = 3) => Card(id, source: "user", library: null, creator: creator, count: count);

    /// <summary>
    /// The rows <see cref="ItemCollectionsTests"/> names: what the server says, the row as its title with a preview's titles or with
    /// the line under each collection, and what was read for it.
    /// </summary>
    public static TheoryData<string, string?, string> CollectionRowCases => new()
    {
        { Body(Enumerable.Range(1, 15).Select(index => Card("c" + index))), "Also in: " + string.Join(", ", Enumerable.Repeat("3 items", 15)), "libraries" },
        { Body([Card("c", "Studio", library: "4")], Enumerable.Range(1, 8).Select(index => Title("t" + index))),
            "Studio: Title t1, Title t2, Title t3, Title t4, Title t5, Title t6", "libraries" },
        // The limit comes first; then go repeats and what TV can't open.
        { Body([Card("c")], [Title("1"), Title("1"), Title("2", "ebook"), Title("3"), Title("4"), Title("5"), Title("6")]),
            "Collection c: Title 1, Title 3, Title 4, Title 5", "libraries" },
        { Body([Card("c", count: 1)]), "Also in: 1 item", "libraries" },
        { Body([]), null, "" },
        { Body([], [Title("t")]), null, "" },
        { Body([Personal("mine", "me"), Personal("ours")]), "Also in: 3 items, 3 items", "" },
        { Body([Card("c", count: 1), Personal("shared", "other", 1200)]), "Also in: 1 item, by Alex", "libraries profiles" },
        { Body([Personal("unknown", "gone", 1200), Personal("nameless", "third", -1)]), "Also in: 1,200 items, 0 items", "profiles" },
        // A preview shows its collection only as a heading.
        { Body([Personal("shared", "other")], [Title("t")]), "Collection shared: Title t", "" },
        { Body([Card("c"), Card("", source: "user"), Card("no", library: null), Card("no", source: "elsewhere"), Card("c", "Repeat")],
            ["""{"content_id":" ","type":"movie"}""", Title("t")]), "Collection c: Title t", "libraries" },
        // The same id of the server's and of a profile's.
        { Body([Card("1"), Personal("1"), Card("1", library: "4")]), "Also in: 3 items, 3 items", "libraries" },
        // Two can be opened and one shows: no preview.
        { Body([Card("books", library: "9"), Card("films", library: "03")], [Title("t")]), "Also in: 3 items", "libraries" },
        { Body([Card("books", library: "9")], [Title("t")]), null, "libraries" },
        { Body([Card("shelf")], [Title("b", "ebook")]), "Also in: 3 items", "libraries" },
    };

    [Theory]
    [MemberData(nameof(CollectionRowCases))]
    public async Task ACollectionsRowIsTheSame(string collections, string? expected, string read)
    {
        var (row, reads) = await SameCollectionsAsync(HeldBy(collections));
        Assert.Equal(expected, row is null ? null : row.Title + ": " + string.Join(", ", row.Cards.Select(card => row.IsPreview ? card.Title : card.Subtitle)));
        Assert.Equal(("capabilities collections " + read).TrimEnd(), reads);
    }

    [Theory]
    [InlineData("me", "3 items, by Alex", "capabilities collections profiles")]
    [InlineData("other", "by Me, 3 items", "capabilities collections profiles")]
    [InlineData(null, "3 items, 3 items", "capabilities collections")]
    public async Task ACollectionNamesItsMakerToOtherProfiles(string? profile, string captions, string read)
    {
        var (row, reads) = await SameCollectionsAsync(HeldBy(Body([Personal("1", "me"), Personal("2", "other")])), profile: profile);
        Assert.Equal((captions, read), (string.Join(", ", row!.Cards.Select(card => card.Subtitle)), reads));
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
    [InlineData(500, """{"title":"Down"}""")]
    [InlineData(200, "<html>")]
    [InlineData(200, "{}")]
    [InlineData(200, "")]
    public async Task WithoutTheProfilesACollectionShowsItsCount(int status, string json)
    {
        var (row, _) = await SameCollectionsAsync(HeldBy(Body([Card("c", count: 1), Personal("shared", "other", 1200)]), ("/profiles", status, json)));
        Assert.Equal(["1 item", "1,200 items"], row!.Cards.Select(card => card.Subtitle));
    }

    [Theory]
    [InlineData("/capabilities")]
    [InlineData("/collections")]
    [InlineData("/libraries")]
    [InlineData("/profiles")]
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
        Assert.Equal(["3 items", "by Alex"], answer!.Captions);

        using var rejecting = new LoopbackApiServer(request => Rejecting(null)(request));
        using var ended = SignedIn(rejecting);
        var error = await Assert.ThrowsAsync<Problem>(() => CollectionsInRustAsync(ended));
        Assert.Equal((401, "Not you"), (error.ResponseStatusCode, error.Detail));
    }
}
