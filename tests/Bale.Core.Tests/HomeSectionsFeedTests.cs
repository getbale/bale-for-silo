using System.Globalization;
using System.Text.Json;
using Bale.Core.Settings.HomeSections;
using Bale.Core.Tests.Reference;
using static Bale.Core.Tests.GridFeedTests;
using static Bale.Core.Tests.SettingsTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// The calls of Customize Home in Rust (native/bale-core/src/settings_calls/home_rows.rs, row_choices.rs) against today's
/// C#: one server answers both, and requests, results and failures must be the same.
/// </summary>
public sealed class HomeSectionsFeedTests
{
    private const string RowsPath = "/api/v2/profile/sections/settings";
    private const string OverridesPath = "/api/v2/profile/sections";
    private const string Down = """{"title":"Down"}""";

    private static readonly string[] Texts =
        ["\"\"", "\" \"", "\"Trending\"", "\"trending\"", "\"<b> & 'x' + \\\"y\\\"\"", "\"\\u00c4pple\\n\"", "\"\u65e5\u672c\"", "\"\ud83d\ude00\"", "null", "1", "{}", "[\"x\"]"];

    private static readonly string[] Flags = ["true", "false", "true", "false", "null", "\"true\"", "1", "{}"];

    private static readonly string[] Numbers = ["0", "1", "2", "20", "30", "1284", "-1", "9223372036854775807", "null", "\"5\"", "{}"];

    /// <summary>
    /// What the generated client leaves as it is: no number .NET writes another way, no text it takes for a date or an id,
    /// no name twice, no empty name.
    /// </summary>
    private static readonly string[] Configs =
    [
        "{}", "null", "1", "\"x\"", "true", "[]", "[1]", "{\"user_collection_id\":\"c1\"}", "{\"library_collection_id\":\"\u00e9 <&>\"}",
        "{ \"window\" : \"7d\", \"filter_library_ids\" : [ 3, 1, 3 ] }", "{\"filter_library_ids\":[3,\"1\"]}", "{\"filter_library_ids\":[]}",
        "{\"b\":\"t\",\"a\":{\"y\":[2,1],\"x\":1,\"filter_library_ids\":[2,1]}}", "{\"\uff5e\":1,\"\ud83d\ude00\":2,\"B\":3,\"a\":4}",
        "{\"min_rating\":7.5,\"on\":true,\"off\":false,\"none\":null,\"list\":[1,\"x\",null,[],{}],\"big\":9223372036854775807}",
    ];

    private static readonly string[] Categories =
    [
        "keep_watching", "personal", "watch_activity", "whats_new", "library_staples", "new", "fresh", "popular", "trending", "community", "social", "for_you",
        "personalized", "recommendations", "moods", "mood", "discovery", "curated", "seasonal", "editorial", "hand_picked", "KEEP_Watching", "keep__watching",
        "zany_extras", "Zany_Extras", "apples", "\u00c4pples", "zebras", "_", "",
    ];

    private static HomeSectionsFeedReference Today(SiloClient client) => new(GeneratedClient.Of(client), client.Grids);

    private static async Task<bool> Done(Task write)
    {
        await write;
        return true;
    }

    private static Task<ProfileLayoutRead?> SameLoadAsync(LoopbackApiServer server, SiloClient old, SiloClient client)
    {
        var both = server.Requests.Length + 2;
        return SameCallAsync(server, old, client, async c =>
        {
            try
            {
                return await Today(c).LoadAsync();
            }
            finally
            {
                // A refused read of the rows ends today's call while its other read may still be on the way.
                Assert.True(SpinWait.SpinUntil(() => server.Requests.Length >= both, TimeSpan.FromSeconds(10)));
            }
        }, c => c.HomeSections.LoadAsync());
    }

    private static Task SameSaveAsync(LoopbackApiServer server, SiloClient old, SiloClient client, IReadOnlyList<SectionOverrideEntry> overrides) =>
        SameCallAsync(server, old, client, c => Done(Today(c).SaveAsync(overrides)), c => Done(c.HomeSections.SaveAsync(overrides)));

    private static string[] Quoted(params string[] texts) => texts.Select(text => $"\"{text}\"").ToArray();

    /// <summary>Mostly <paramref name="usual"/>.</summary>
    private static string[] Mostly(string usual, params string[] odd) => Enumerable.Repeat(usual, 12 * odd.Length).Concat(odd).ToArray();

    private static string Rows(Random rng) => OddItems(rng, 5, index => OddObject(rng,
        ("id", Mostly($"\"r{index}\"", "\"r0\"", "\"R1\"", "\" \"", "\"\"", "1")), ("section_type", Texts), ("title", Texts), ("default_title", Texts),
        ("featured", Flags), ("item_limit", Numbers), ("hidden", Flags), ("is_custom", Flags), ("customized", Flags), ("position", Numbers), ("config", Configs)));

    private static string Overrides(Random rng) => OddItems(rng, 5, index => OddObject(rng,
        ("id", Mostly($"\"o{index}\"", Texts)), ("section_id", Texts), ("position", Numbers), ("hidden", Flags), ("removed", Flags), ("section_type", Texts),
        ("title", Texts), ("featured", Flags), ("item_limit", Numbers), ("is_user_added", Flags), ("user_section_type", Texts), ("user_title", Texts),
        ("config", Configs), ("user_config", Configs), ("created_at", ["\"2026-12-01T00:00:00Z\"", "\"soon\"", "null"])));

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    [InlineData(3)]
    public async Task OddLayoutsAreReadAndSavedTheSame(int seed)
    {
        var rng = new Random(70_000 + seed);
        string rows = "", overrides = "";
        using var server = new LoopbackApiServer(request => request.Method != "GET" ? (204, "") : (200, request.Path == RowsPath ? rows : overrides));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        var read = 0;
        for (var round = 0; round < 200; round++)
        {
            (rows, overrides) = (Rows(rng), Overrides(rng));
            if (await SameLoadAsync(server, old, client) is not { } layout) continue;
            read += layout.Rows.Count + layout.Saved.Count;
            await SameSaveAsync(server, old, client, layout.Saved);
        }
        Assert.True(read > 300, "Most layouts have to be readable.");
    }

    [Theory]
    [InlineData(200, "")]
    [InlineData(404, """{"title":"Not found","detail":"no such profile"}""")]
    [InlineData(403, "")]
    [InlineData(422, """{"title":"Invalid","detail":"unknown field"}""")]
    [InlineData(500, Down)]
    public async Task EveryCallFailsTheSame(int status, string json)
    {
        foreach (var odd in new[] { RowsPath, OverridesPath, "both" })
        {
            using var server = new LoopbackApiServer(request => request.Method != "GET" || request.Path == odd || odd == "both" ? (status, json)
                : (200, """{"items":[{"id":"a"},{"id":"a"}]}"""));
            using var old = SignedIn(server);
            using var client = SignedIn(server);
            await SameLoadAsync(server, old, client);
            await SameSaveAsync(server, old, client, []);
            await SameSaveAsync(server, old, client, [new("o1", "r1", 3, true)]);
            await SameCallAsync(server, old, client, c => Done(Today(c).ResetAsync()), c => Done(c.HomeSections.ResetAsync()));
        }
    }

    [Theory]
    [InlineData(RowsPath)]
    [InlineData(OverridesPath)]
    public async Task APageOfAProxyIsNoLayout(string path)
    {
        using var server = new LoopbackApiServer(request => (200, request.Method != "GET" || request.Path == path ? "<html>" : """{"items":[{"id":"a"}]}"""));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        // Nothing of a write's answer is read.
        await SameSaveAsync(server, old, client, []);
        await SameCallAsync(server, old, client, c => Done(Today(c).ResetAsync()), c => Done(c.HomeSections.ResetAsync()));
        await Assert.ThrowsAnyAsync<JsonException>(() => Today(old).LoadAsync());
        await Assert.ThrowsAnyAsync<JsonException>(() => client.HomeSections.LoadAsync());
    }

    /// <summary>The next save would take from the server what can't be kept.</summary>
    [Theory]
    [InlineData("""{"n":1e400}""")]
    [InlineData("""{"text":"\ud800"}""")]
    public async Task ALayoutWithAConfigThatCantBeKeptIsRefusedToo(string config)
    {
        foreach (var odd in new[] { RowsPath, OverridesPath })
        {
            using var server = new LoopbackApiServer(request =>
                (200, request.Path == odd ? $$"""{"items":[{"id":"a","config":{{config}}}]}""" : """{"items":[]}"""));
            using var old = SignedIn(server);
            using var client = SignedIn(server);
            await Assert.ThrowsAnyAsync<Exception>(() => Today(old).LoadAsync());
            await Assert.ThrowsAsync<JsonException>(() => client.HomeSections.LoadAsync());
        }
    }

    /// <summary>The generated client writes no name for an empty one: today such a layout can't be saved.</summary>
    [Fact]
    public async Task AConfigWithAnEmptyNameIsSavedToo()
    {
        using var server = new LoopbackApiServer(request => request.Method != "GET" ? (204, "")
            : (200, request.Path == RowsPath ? """{"items":[]}""" : """{"items":[{"id":"o1","config":{"b":1,"":5}}]}"""));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        var layout = await SameLoadAsync(server, old, client);
        Assert.Equal("""{"":5,"b":1}""", Assert.Single(layout!.Saved).Config);
        await Assert.ThrowsAsync<JsonException>(() => Today(old).SaveAsync(layout.Saved));
        await client.HomeSections.SaveAsync(layout.Saved);
        Assert.Contains("""{"":5,"b":1}""", server.Requests[^1].Body, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData(1, "en-US")]
    [InlineData(2, "sv-SE")]
    [InlineData(3, "tr-TR")]
    public async Task OddChoicesAreReadTheSame(int seed, string culture)
    {
        CultureInfo.CurrentCulture = new CultureInfo(culture);
        var rng = new Random(71_000 + seed);
        var generator = new CatalogAnswerGenerator(rng);
        (int, string) recipes = default, own = default, libraries = default;
        var collections = new (int, string)[7];
        using var server = new LoopbackApiServer(request => request.Path["/api/v2/".Length..] switch
        {
            "sections/recipes" => recipes,
            "collections" => own,
            "user/libraries" => libraries,
            var library => collections[(library.GetHashCode() & int.MaxValue) % collections.Length],
        });
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        for (var round = 0; round < 150; round++)
        {
            recipes = OrFailed(OddItems(rng, 6, _ => OddObject(rng, ("category", Quoted(Categories)), ("recipes", [Recipes(), Recipes()])), "categories"));
            own = OrFailed(OddItems(rng, 4, index => OddObject(rng, ("id", Quoted("1", "2", "\u00e9", $"u{index}", "")), ("name", Texts),
                ("item_count", ["0", "1", "2", "1284", "-1", "null", "\"5\"", "{}"]))));
            libraries = OrFailed(OddItems(rng, 5, index => OddObject(rng, ("id", Mostly($"\"{index}\"", "\"a/b\"", "\" \"", "\"\"", "1")), ("name", Texts),
                ("type", ["\"movies\"", "\"series\"", "\"mixed\"", "\"audiobooks\"", "\"ebooks\"", "\"Movies\"", "\"\"", "null", "1"]))));
            for (var i = 0; i < collections.Length; i++) collections[i] = OrFailed(generator.CollectionShelves());
            await SameCallAsync(server, old, client, c => Today(c).AddRowCatalogAsync(), c => c.HomeSections.AddRowCatalogAsync());
        }

        (int, string) OrFailed(string json) => rng.Next(100) switch { < 5 => (500, Down), < 10 => (200, "<html>"), _ => (200, json) };

        string Recipes() => OddList(rng, 4, _ => OddObject(rng,
            ("type", Quoted("trending", "watchlist", "Next_Up", "next_up", "collection", "collection_posters", "custom_filter", "")), ("admin_only", Flags),
            ("presets", [Presets(), Presets()]), ("name", Texts)));

        string Presets() => OddList(rng, 3, _ => OddObject(rng,
            ("key", Mostly($"\"k{rng.Next(40)}\"", "\"\"", "\" \"", "1")), ("display_name", Texts), ("description_short", Texts), ("default_params", Configs)));
    }

    [Fact]
    public async Task EveryHeadingIsTheSame()
    {
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        var recipes = string.Join(',', Categories.Select((category, index) =>
            $$"""{"category":"{{category}}","recipes":[{"type":"trending","presets":[{"key":"{{index}}"}]}]}"""));
        var catalog = await SameCallAsync(request => request.Path == "/api/v2/sections/recipes" ? (200, $$"""{"categories":[{{recipes}}]}""") : (200, "{}"),
            client => Today(client).AddRowCatalogAsync(), client => client.HomeSections.AddRowCatalogAsync());
        Assert.Equal(["Keep Watching", "What's New", "Popular", "For You", "Moods & Discovery", "", "Apples", "\u00c4pples", "Your Collections", "Zany Extras", "Zebras"],
            catalog!.Recipes.Select(recipe => recipe.Group).Distinct());
        Assert.Equal(Categories.Length, catalog.Recipes.Count);
    }

    [Fact]
    public void TheCuratedRecipesAreTheSame() => Assert.Equal(HomeSectionsFeedReference.CuratedRecipes, HomeSectionsFeed.CuratedRecipes);

    [Fact]
    public async Task ARejectedLoginIsRenewedTheSame()
    {
        await RenewedAsync((server, old, client) => SameSaveAsync(server, old, client, [new("o1", "", null, false) { UserConfig = "{\"a\":1}" }]));
        await RenewedAsync((_, old, client) => SameReadAsync(Today(old).LoadAsync, client.HomeSections.LoadAsync));
        await RenewedAsync((_, old, client) => SameReadAsync(Today(old).AddRowCatalogAsync, client.HomeSections.AddRowCatalogAsync));

        static async Task RenewedAsync(Func<LoopbackApiServer, SiloClient, SiloClient, Task> call)
        {
            using var server = new LoopbackApiServer(request => request.Path == "/api/v2/auth/refresh"
                ? (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""")
                : request.Bearer != "new" ? (401, """{"title":"Unauthorized"}""")
                : (200, """{"items":[{"id":"1","type":"movies","name":"Films"}],"collections":[{"id":"c1","title":"Sagas"}]}"""));
            using var old = SignedIn(server);
            using var client = SignedIn(server);
            await call(server, old, client);
            Assert.Equal(2, server.Requests.Count(request => request.Path == "/api/v2/auth/refresh"));
        }

        // How often today's client asks depends on which of its requests start during the renewal, so only the results count.
        static async Task SameReadAsync<T>(Func<CancellationToken, Task<T>> today, Func<CancellationToken, Task<T>> now) =>
            Assert.Equal(JsonSerializer.Serialize(await today(default)), JsonSerializer.Serialize(await now(default)));
    }

    [Fact]
    public async Task ALoginThatCantBeRenewedLeavesTheCuratedRecipes()
    {
        using var server = new LoopbackApiServer(_ => (401, """{"title":"Unauthorized"}"""));
        using var client = SignedIn(server);
        var catalog = await client.HomeSections.AddRowCatalogAsync();
        Assert.Equal(HomeSectionsFeed.CuratedRecipes, catalog.Recipes);
        Assert.Empty(catalog.Personal);
        Assert.Empty(catalog.Server);
    }

    [Fact]
    public async Task WhoNoLongerWaitsGetsNoChoices()
    {
        using var server = new LoopbackApiServer(_ => null);
        using var api = Connect(server);
        using var cancel = new CancellationTokenSource(TimeSpan.FromMilliseconds(100));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => new HomeSectionsFeed(api).AddRowCatalogAsync(cancel.Token));
    }
}
