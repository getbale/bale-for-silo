using System.Net;
using System.Text;
using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Settings.HomeSections;

namespace Bale.Core.Tests;

/// <summary>silo-apple iosApp/Tests/ProfileHomeLayoutTests.swift: the override rule (upstream PR 878) and the editor's moves.</summary>
public class ProfileHomeLayoutTests
{
    private static ProfileSectionRow Row(string id, string type = "recently_added", string title = "Recently Added",
        bool featured = false, long itemLimit = 20, bool hidden = false, bool isCustom = false, long position = 0,
        string? config = null) =>
        new(id, type, title)
        {
            DefaultTitle = title,
            Featured = featured,
            ItemLimit = itemLimit,
            Hidden = hidden,
            IsCustom = isCustom,
            Customized = isCustom || hidden,
            Position = position,
            Config = SectionConfig.Canonical(config),
        };

    private static Func<string> Counter(string prefix = "ovr-")
    {
        var count = 0;
        return () => prefix + ++count;
    }

    [Fact]
    public void HidingAdminRowWithoutReorderingDoesNotPinPositions()
    {
        var a = Row("sec-a", title: "Continue Watching", position: 0);
        var b = Row("sec-b", position: 1);

        var overrides = ProfileHomeLayout.Overrides([a, b with { Hidden = true }], [a, b], [], () => "ovr-1");

        var only = Assert.Single(overrides);
        Assert.Equal("sec-b", only.SectionId);
        Assert.Null(only.Position);
        Assert.True(only.Hidden);
        Assert.False(only.IsUserAdded);
    }

    [Fact]
    public void ReorderingAdminRowsPinsAllPositions()
    {
        var a = Row("sec-a", position: 0);
        var b = Row("sec-b", position: 1);

        var overrides = ProfileHomeLayout.Overrides([b, a], [a, b], [], Counter());

        Assert.Equal(["sec-b", "sec-a"], overrides.Select(entry => entry.SectionId));
        Assert.Equal(new long?[] { 0, 1 }, overrides.Select(entry => entry.Position));
    }

    [Fact]
    public void AddingCustomRowPersistsFeaturedItemLimitAndConfigWithoutPinningAdminOrder()
    {
        var admin = Row("sec-a", position: 0);
        var custom = Row("custom-1", "format_showcase", "Dolby Vision Picks", featured: true, itemLimit: 30, isCustom: true,
            position: 1, config: """{"format":"dolby_vision"}""");

        var overrides = ProfileHomeLayout.Overrides([admin, custom], [admin], [], () => "unused");

        var added = Assert.Single(overrides);
        Assert.Equal("custom-1", added.Id);
        Assert.Equal(string.Empty, added.SectionId);
        Assert.True(added.IsUserAdded);
        Assert.Equal("format_showcase", added.UserSectionType);
        Assert.Equal("Dolby Vision Picks", added.UserTitle);
        Assert.True(added.Featured);
        Assert.Equal(30, added.ItemLimit);
        Assert.Equal(1, added.Position);
        Assert.Equal("dolby_vision", SectionConfig.String(added.UserConfig, "format"));
    }

    [Fact]
    public void RemovingCustomRowOmitsItsOverrideWhileKeepingRemovedAdminOverrides()
    {
        var admin = Row("sec-a", position: 0);
        var custom = Row("custom-1", isCustom: true, position: 1);
        SectionOverrideEntry[] saved =
        [
            new("custom-1", "", 1, false) { IsUserAdded = true, UserSectionType = "hidden_gems", UserTitle = "Hidden Gems" },
            new("ovr-removed", "sec-removed", null, false) { Removed = true },
        ];

        var overrides = ProfileHomeLayout.Overrides([admin], [admin, custom], saved, () => "unused");

        var kept = Assert.Single(overrides);
        Assert.Equal("ovr-removed", kept.Id);
        Assert.True(kept.Removed);
    }

    [Fact]
    public void PinnedAndMatchingCollectionRowDistinguishPersonalAndServerCollections()
    {
        var personal = ProfileHomeLayout.MakeCollectionRow("row-u", "My Sci-Fi", "col-1", isUserCollection: true, 0, 25, featured: true);
        var serverHidden = ProfileHomeLayout.MakeCollectionRow("row-l", "Marvel", "col-1", isUserCollection: false, 1) with { Hidden = true };
        ProfileSectionRow[] rows = [personal, serverHidden];

        Assert.Equal("row-u", ProfileHomeLayout.PinnedCollectionRow("col-1", true, rows)?.Id);
        Assert.Null(ProfileHomeLayout.PinnedCollectionRow("col-1", false, rows));
        Assert.Equal("row-l", ProfileHomeLayout.MatchingCollectionRow("col-1", false, rows)?.Id);
        Assert.Equal(25, personal.ItemLimit);
        Assert.True(personal.Featured);
    }

    [Fact]
    public async Task OverrideEncodingOmitsEmptySectionIdAndNilConfigObjects()
    {
        var entry = new SectionOverrideEntry("custom-1", "", 0, false)
        {
            Featured = true, ItemLimit = 15, IsUserAdded = true, UserSectionType = "mood_collection", UserTitle = "Date Night",
            UserConfig = """{"mood":"date_night"}""",
        };

        using var json = await SerializeAsync(HomeSectionsFeed.Write(entry));
        var root = json.RootElement;

        Assert.False(root.TryGetProperty("section_id", out _));
        Assert.False(root.TryGetProperty("config", out _));
        Assert.True(root.GetProperty("is_user_added").GetBoolean());
        Assert.Equal("mood_collection", root.GetProperty("user_section_type").GetString());
        Assert.Equal("Date Night", root.GetProperty("user_title").GetString());
        Assert.True(root.GetProperty("featured").GetBoolean());
        Assert.Equal(15, root.GetProperty("item_limit").GetInt32());
        Assert.Equal("date_night", root.GetProperty("user_config").GetProperty("mood").GetString());
        Assert.False(root.TryGetProperty("created_at", out _));
    }

    [Fact]
    public void ReorderVisibleSlotsKeepsHiddenRowsAnchored()
    {
        var a = Row("sec-a", position: 0);
        var h = Row("sec-h", hidden: true, position: 1);
        var b = Row("sec-b", position: 2);

        var swapped = HomeSectionsEditor.ReorderVisibleSlots([a, h, b], visible =>
        {
            (visible[0], visible[1]) = (visible[1], visible[0]);
            return true;
        });

        Assert.Equal(["sec-b", "sec-h", "sec-a"], swapped!.Select(row => row.Id));
    }

    [Fact]
    public void MoveToBottomOnLastVisibleRowIsNoOpAndSendsNoSave()
    {
        var editor = new HomeSectionsEditor(
            [Row("sec-a", title: "A"), Row("sec-h", title: "H", hidden: true, position: 1), Row("sec-b", title: "B", position: 2)],
            [new("ovr-h", "sec-h", null, true)]);

        Assert.False(editor.MoveToBottom("sec-b"));

        Assert.Equal(["sec-a", "sec-h", "sec-b"], editor.Rows.Select(row => row.Id));
        Assert.False(editor.HasChanges);
    }

    [Fact]
    public void AddingCustomRowAfterHiddenAdminRowDoesNotPinAdminOrder()
    {
        var a = Row("sec-a", position: 0);
        var h = Row("sec-h", hidden: true, position: 1);
        var b = Row("sec-b", position: 2);
        var custom = Row("custom-1", isCustom: true, position: 3);

        var overrides = ProfileHomeLayout.Overrides([a, h, b, custom], [a, h, b], [new("ovr-h", "sec-h", null, true)], () => "unused");

        var adminHidden = Assert.Single(overrides, entry => entry.SectionId == "sec-h");
        Assert.True(adminHidden.Hidden);
        Assert.Null(adminHidden.Position);
        Assert.DoesNotContain(overrides, entry => entry.SectionId is "sec-a" or "sec-b");
        Assert.Equal(3, overrides.Single(entry => entry.Id == "custom-1").Position);
    }

    [Fact]
    public void MoveVisibleToTopKeepsHiddenRowsAnchored()
    {
        var editor = new HomeSectionsEditor([Row("sec-a", position: 0), Row("sec-h", hidden: true, position: 1), Row("sec-b", position: 2)], []);

        Assert.True(editor.MoveToTop("sec-b"));

        Assert.Equal(["sec-b", "sec-h", "sec-a"], editor.Rows.Select(row => row.Id));
        Assert.Equal([false, true, false], editor.Rows.Select(row => row.Hidden));
    }

    [Fact]
    public void RecipePresenceDistinguishesUnfilteredFromFilteredRows()
    {
        var editor = new HomeSectionsEditor([Row("wl-movies", "watchlist", config: """{"media_type":"movie"}""")], []);

        Assert.False(editor.IsRecipePresent("watchlist", null));
        Assert.True(editor.IsRecipePresent("watchlist", """{"media_type":"movie"}"""));
        Assert.True(editor.IsRecipePresent("WATCHLIST", """{"media_type":"movie"}"""));
        Assert.False(editor.IsRecipePresent("watchlist", """{"media_type":"series"}"""));
    }

    [Fact]
    public void LibraryFilterListsCompareAsSets()
    {
        var row = Row("trend", "trending_on_server", config: """{"filter_library_ids":[3,1,3],"window":"7d"}""");

        Assert.True(HomeSectionsEditor.MatchesRecipe(row, "trending_on_server", SectionConfig.Canonical("""{"window":"7d","filter_library_ids":[1,3]}""")));
    }

    [Fact]
    public void RemovingCustomRowKeepsSurvivingCustomRowPositionWithoutPinningAdminOrder()
    {
        var a = Row("admin-a", position: 0);
        var x = Row("custom-x", isCustom: true, position: 1);
        var b = Row("admin-b", position: 2);
        var y = Row("custom-y", isCustom: true, position: 3);
        var c = Row("admin-c", position: 4);
        SectionOverrideEntry[] saved =
        [
            new("custom-x", "", 1, false) { IsUserAdded = true, UserSectionType = "collection", UserTitle = "X" },
            new("custom-y", "", 3, false) { IsUserAdded = true, UserSectionType = "collection", UserTitle = "Y" },
        ];

        var updated = ProfileHomeLayout.Overrides([a, b, y, c], [a, x, b, y, c], saved);

        var kept = Assert.Single(updated);
        Assert.Equal("custom-y", kept.Id);
        Assert.Equal(3, kept.Position);
    }

    [Fact]
    public void AppendingCustomRowOnSparseAdminPositionsLandsBelowEveryRow()
    {
        ProfileSectionRow[] baseline = [Row("admin-a", position: 0), Row("admin-b", position: 10), Row("admin-c", position: 20)];
        var x = Row("custom-x", isCustom: true, position: ProfileHomeLayout.NextAppendPosition(baseline));

        var overrides = ProfileHomeLayout.Overrides([.. baseline, x], baseline, []);

        var added = Assert.Single(overrides);
        Assert.Equal("custom-x", added.Id);
        Assert.Equal(21, added.Position);
    }

    [Fact]
    public void MovingNewCustomRowAboveAdminRowOrdersThePage()
    {
        var a = Row("admin-a", position: 0);
        var b = Row("admin-b", position: 10);
        var x = Row("custom-x", isCustom: true, position: 11);

        var overrides = ProfileHomeLayout.Overrides([a, x, b], [a, b], [], Counter());

        Assert.Equal(["admin-a", "custom-x", "admin-b"], overrides.Select(entry => entry.SectionId.Length == 0 ? entry.Id : entry.SectionId));
        Assert.Equal(new long?[] { 0, 1, 2 }, overrides.Select(entry => entry.Position));
    }

    [Fact]
    public void HidingAdminRowPreservesSavedCustomRowPosition()
    {
        var adminA = Row("sec-a", position: 0);
        var custom = Row("ov-custom-1", "collection", "My Picks", isCustom: true, position: 10, config: """{"user_collection_id":"col-1"}""");
        var adminB = Row("sec-b", "trending", "Trending", position: 20);
        SectionOverrideEntry[] saved =
        [
            new("ov-custom-1", "", 10, false)
            {
                ItemLimit = 20, IsUserAdded = true, UserSectionType = "collection", UserTitle = "My Picks",
                UserConfig = """{"user_collection_id":"col-1"}""",
            },
        ];

        var overrides = ProfileHomeLayout.Overrides([adminA with { Hidden = true }, custom, adminB], [adminA, custom, adminB], saved, () => "new-ov");

        Assert.Equal(10, overrides.Single(entry => entry.Id == "ov-custom-1").Position);
        var admin = overrides.Single(entry => entry.SectionId == "sec-a");
        Assert.True(admin.Hidden);
        Assert.Null(admin.Position);
    }

    [Fact]
    public void LastSavedOverrideForASectionWins()
    {
        var a = Row("sec-a", position: 0);
        SectionOverrideEntry[] saved = [new("old", "sec-a", null, true), new("new", "sec-a", null, false)];

        var overrides = ProfileHomeLayout.Overrides([a with { Hidden = true }], [a], saved);

        var kept = Assert.Single(overrides);
        Assert.Equal("new", kept.Id);
        Assert.True(kept.Hidden);
    }

    [Fact]
    public void EditorMovesStayInsideTheVisibleGroupAndShowsHiddenRowsAfterIt()
    {
        var editor = new HomeSectionsEditor([Row("a"), Row("h", hidden: true, position: 1), Row("b", position: 2), Row("c", position: 3)], []);

        Assert.False(editor.CanMove("a", -1));
        Assert.False(editor.Move("c", 1));
        Assert.True(editor.Move("b", -1));

        Assert.Equal(["b", "h", "a", "c"], editor.Rows.Select(row => row.Id));
        Assert.Equal(["b", "a", "c", "h"], editor.DisplayRows.Select(row => row.Id));
        Assert.True(editor.HasChanges);
    }

    [Fact]
    public void GrabbedRowGoesBackWhereItWas()
    {
        var editor = new HomeSectionsEditor([Row("a"), Row("b", position: 1), Row("c", position: 2)], []);
        var before = editor.Rows;

        editor.Move("c", -1);
        editor.Move("c", -1);
        editor.Restore(before);

        Assert.Equal(["a", "b", "c"], editor.Rows.Select(row => row.Id));
        Assert.False(editor.HasChanges);
    }

    [Fact]
    public void HiddenRowMovedToTopIsShownFirst()
    {
        var editor = new HomeSectionsEditor([Row("a"), Row("h", hidden: true, position: 1)], []);

        Assert.True(editor.MoveToTop("h"));

        Assert.Equal(["h", "a"], editor.Rows.Select(row => row.Id));
        Assert.False(editor.Rows[0].Hidden);
    }

    [Fact]
    public void AddingARecipeShowsAMatchingHiddenRowElseAppendsAYoursRow()
    {
        var editor = new HomeSectionsEditor([Row("a", position: 0), Row("fav", "favorites", "Favorites", hidden: true, position: 5)], [], () => "new-1");

        Assert.Equal("fav", editor.AddRecipe("favorites", "Favorites", null));
        Assert.False(editor.Rows.Single(row => row.Id == "fav").Hidden);

        Assert.Equal("new-1", editor.AddRecipe("hidden_gems", "Hidden Gems", "{}"));
        var added = editor.Rows[^1];
        Assert.True(added.IsCustom);
        Assert.Equal(6, added.Position);
        Assert.Equal("{}", added.Config);
        Assert.True(editor.IsRecipePresent("hidden_gems", "{}"));
    }

    [Fact]
    public void AddingACollectionAppendsAPinnedYoursRowAndDeleteRemovesOnlyYoursRows()
    {
        var editor = new HomeSectionsEditor([Row("a")], [], () => "row-1");

        Assert.Equal("row-1", editor.AddCollection("col-9", "Weekend", isUserCollection: true));
        Assert.True(editor.IsCollectionPresent("col-9", isUserCollection: true));
        Assert.False(editor.IsCollectionPresent("col-9", isUserCollection: false));

        Assert.False(editor.RemoveCustom("a"));
        Assert.True(editor.RemoveCustom("row-1"));
        Assert.False(editor.HasChanges);
    }

    [Fact]
    public void SavingMakesTheCurrentRowsTheBaseline()
    {
        var editor = new HomeSectionsEditor([Row("a"), Row("b", position: 1)], [], Counter());
        editor.Move("b", -1);
        var overrides = editor.Overrides();

        editor.MarkSaved(overrides);

        Assert.False(editor.HasChanges);
        Assert.Equal(overrides, editor.Saved);
    }

    [Fact]
    public void ConfigsKeepTheirKeysAndCanonicalOrder()
    {
        Assert.Null(SectionConfig.Canonical(null));
        Assert.Equal("""{"a":{"x":1,"y":[2,1]},"b":"t"}""", SectionConfig.Canonical("""{"b":"t","a":{"y":[2,1],"x":1}}"""));
        var wire = SectionConfig.ToWire("""{"user_collection_id":"c","n":3,"f":1.5,"on":true,"list":[1,"x"],"nested":{"k":null}}""");
        Assert.Equal("""{"f":1.5,"list":[1,"x"],"n":3,"nested":{"k":null},"on":true,"user_collection_id":"c"}""", SectionConfig.FromWire(wire));
    }

    [Fact]
    public async Task TheFeedReadsBothListsAndSavesTheWholeSetForHome()
    {
        var requests = new List<(string Method, string Path, string Query, string? Body)>();
        using var handler = new RouteHandler(async request =>
        {
            var body = request.Content is null ? null : await request.Content.ReadAsStringAsync();
            requests.Add((request.Method.Method, request.RequestUri!.AbsolutePath, request.RequestUri.Query, body));
            return request.RequestUri.AbsolutePath switch
            {
                "/api/v2/profile/sections/settings" => (HttpStatusCode.OK, """
                    {"items":[
                      {"id":"sec-a","section_type":"recently_added","title":"A","default_title":"A","featured":false,"item_limit":20,"hidden":false,"is_custom":false,"customized":false,"position":0},
                      {"id":"mine","section_type":"collection","title":"Mine","default_title":"","featured":false,"item_limit":20,"hidden":false,"is_custom":true,"customized":true,"position":1,"config":{"user_collection_id":"c1","filter_library_ids":[2,1]}}
                    ]}
                    """),
                "/api/v2/profile/sections" when request.Method == HttpMethod.Get => (HttpStatusCode.OK, """
                    {"items":[{"id":"mine","section_id":"","hidden":false,"removed":false,"section_type":"","title":"","is_user_added":true,"user_section_type":"collection","user_title":"Mine","position":1,"user_config":{"user_collection_id":"c1"},"created_at":"2026-12-01T00:00:00Z"}]}
                    """),
                _ => (HttpStatusCode.NoContent, ""),
            };
        });
        using var client = Create(handler);

        var read = await client.HomeSections.LoadAsync();
        Assert.Equal(["sec-a", "mine"], read.Rows.Select(row => row.Id));
        Assert.Equal("c1", read.Rows[1].UserCollectionId);
        Assert.Equal("""{"filter_library_ids":[1,2],"user_collection_id":"c1"}""", read.Rows[1].Config);
        Assert.True(Assert.Single(read.Saved).IsUserAdded);

        var editor = new HomeSectionsEditor(read.Rows, read.Saved, Counter());
        editor.Move("mine", -1);
        await client.HomeSections.SaveAsync(editor.Overrides());
        await client.HomeSections.ResetAsync();

        Assert.All(requests, request => Assert.Contains("scope=home", request.Query));
        var put = requests.Single(request => request.Method == "PUT");
        using var body = JsonDocument.Parse(put.Body!);
        var sent = body.RootElement.GetProperty("overrides").EnumerateArray().ToList();
        Assert.Equal(2, sent.Count);
        Assert.Equal("mine", sent[0].GetProperty("id").GetString());
        Assert.Equal(0, sent[0].GetProperty("position").GetInt32());
        Assert.Equal("c1", sent[0].GetProperty("user_config").GetProperty("user_collection_id").GetString());
        Assert.False(sent[0].TryGetProperty("created_at", out _));
        Assert.Equal("sec-a", sent[1].GetProperty("section_id").GetString());
        Assert.Equal(1, sent[1].GetProperty("position").GetInt32());
        Assert.Contains(requests, request => request.Method == "DELETE" && request.Path == "/api/v2/profile/sections");
    }

    [Fact]
    public async Task TheFeedRefusesALayoutWithRepeatedIds()
    {
        using var handler = new RouteHandler(request => Task.FromResult(request.RequestUri!.AbsolutePath.EndsWith("/settings")
            ? (HttpStatusCode.OK, """{"items":[{"id":"a","section_type":"x","title":"A","default_title":"","featured":false,"item_limit":20,"hidden":false,"is_custom":false,"customized":false,"position":0},{"id":"a","section_type":"x","title":"A","default_title":"","featured":false,"item_limit":20,"hidden":false,"is_custom":false,"customized":false,"position":1}]}""")
            : (HttpStatusCode.OK, """{"items":[]}""")));
        using var client = Create(handler);

        await Assert.ThrowsAsync<InvalidDataException>(() => client.HomeSections.LoadAsync());
    }

    [Fact]
    public void RecipeChoicesFollowTheOfficialPickerFilterAndGroupOrder()
    {
        var catalog = new Api.Models.RecipeCatalog
        {
            Categories =
            [
                Category("popular", Recipe("most_watched", "most_watched")),
                Category("keep_watching", Recipe("continue_watching", "continue_watching"), Recipe("next_up", "next_up"),
                    Recipe("collection", "collection"), Recipe("favorites", "favorites", adminOnly: true)),
                Category("zany_extras", Recipe("random", "random"), Recipe("most_watched", "most_watched")),
            ],
        };

        var choices = HomeSectionsFeed.RecipeChoices(catalog.Categories);

        Assert.Equal(["continue_watching", "most_watched", "random"], choices.Select(choice => choice.Key));
        Assert.Equal(["Keep Watching", "Popular", "Zany Extras"], choices.Select(choice => choice.Group));

        static Api.Models.RecipeCategory Category(string name, params Api.Models.RecipeDefinition[] recipes) =>
            new() { Category = name, Recipes = [.. recipes] };
        static Api.Models.RecipeDefinition Recipe(string type, string key, bool adminOnly = false) =>
            new() { Type = type, AdminOnly = adminOnly, Presets = [new() { Key = key, DisplayName = key }] };
    }

    [Fact]
    public async Task ThePickerListsEachCollectionOfTheShownLibrariesOnce()
    {
        using var server = new LoopbackApiServer(request => request.Path["/api/v2/".Length..] switch
        {
            "user/libraries" => (200, """
                {"items":[{"id":"1","name":"Films","type":"movies"},{"id":"2","name":"Shows","type":"series"},
                 {"id":"3","name":"Books","type":"ebooks"},{"id":"4","name":"Broken","type":"movies"}]}
                """),
            "collections" => (200, """{"items":[{"id":"u1","name":"Mine","item_count":2}]}"""),
            "library/1/collections" => (200, """
                {"groups":[{"name":"Sagas","collections":[{"id":"c1","title":"Zebra"},{"id":"","title":"No id"}]},
                 {"name":"Personal","kind":"user_collections","collections":[{"id":"u1","title":"Mine"},{"id":"u2","title":"Shared"}]}]}
                """),
            "library/2/collections" => (200, """{"collections":[{"id":"c1","title":"Zebra"},{"id":"c2","title":"alpha"}]}"""),
            _ => (500, """{"title":"Down"}"""),
        });
        using var client = new SiloClient(server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));

        var catalog = await client.HomeSections.AddRowCatalogAsync();

        Assert.Equal([new CollectionChoice("u1", "Mine", true, "2 titles")], catalog.Personal);
        Assert.Equal([new("c2", "alpha", false, "Shows"), new("u2", "Shared", true, "Films"), new("c1", "Zebra", false, "Films")], catalog.Server);
        Assert.Equal(HomeSectionsFeed.CuratedRecipes, catalog.Recipes);
        Assert.DoesNotContain(server.Requests, request => request.Path.Contains("library/3", StringComparison.Ordinal));
    }

    private static SiloClient Create(HttpMessageHandler handler)
    {
        ServerAddress.TryParse("silo.example.com", out var server);
        return new SiloClient(server, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"), handler);
    }

    private static async Task<JsonDocument> SerializeAsync(Api.Models.SectionOverrideWrite write)
    {
        using var writer = new Microsoft.Kiota.Serialization.Json.JsonSerializationWriter();
        writer.WriteObjectValue(null, write);
        using var stream = writer.GetSerializedContent();
        return await JsonDocument.ParseAsync(stream);
    }

    private sealed class RouteHandler(Func<HttpRequestMessage, Task<(HttpStatusCode Status, string Body)>> respond) : HttpMessageHandler
    {
        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            var (status, body) = await respond(request);
            return new(status) { Content = new StringContent(body, Encoding.UTF8, "application/json") };
        }
    }
}

/// <summary>The editor's sizes match the generator's x-home-edit renders for Xbox (ui-layout-pages.py home_editor).</summary>
public class HomeSectionsLayoutTests
{
    [Fact]
    public void XboxSizesMatchTheRenders()
    {
        var layout = Bale.Core.Layout.HomeSectionsLayout.Xbox;
        var tokens = layout.Tokens;

        Assert.Equal(110.5, layout.TitleTop);
        Assert.Equal(162.5, layout.ListTop);
        Assert.Equal(60, layout.CardHeight);
        Assert.Equal(8, layout.CardGap);
        Assert.Equal(16, layout.CardPadding);
        Assert.Equal(20, layout.CardRadius);
        Assert.Equal((78, 44), (layout.ThumbWidth, layout.ThumbHeight));
        Assert.Equal(6, layout.ThumbRadius);
        Assert.Equal(497, layout.HintTop);
        Assert.Equal(481, layout.ListBottom);
        Assert.Equal(240, layout.OptionsWidth);
        Assert.Equal(16, layout.OptionsRadius);
        Assert.Equal(70, tokens.ContentLeft + layout.HiddenHeadingInset);
        Assert.Equal(852, tokens.ContentWidth);
        Assert.Equal(110.5 + (tokens.PageTitle.LineHeight - tokens.TabHeight) / 2, layout.PillsTop);
    }
}
