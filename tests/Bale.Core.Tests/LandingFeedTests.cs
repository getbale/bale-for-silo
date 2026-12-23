using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Settings;
using Bale.Core.Tests.Reference;
using Microsoft.Kiota.Abstractions;
using TokenPair = Bale.Core.Auth.TokenPair;

namespace Bale.Core.Tests;

/// <summary>
/// The landing pages' reads in Rust (native/bale-core/src/landing_calls.rs) against the C# loaders they replaced: one server
/// answers both, and rows, cards and requests must be the same.
/// </summary>
public sealed partial class LandingFeedTests
{
    private const string Contract = """{"api_version":1,"manifest_revision":17,"supports_batched_effective":true}""";
    private const string Refresh = "/api/v2/auth/refresh";
    private static readonly ArtworkWidths Widths = new(208, 1920, 880, 372);

    private delegate (int Status, string Json)? Answer(LoopbackApiRequest request);

    private sealed record Loaded(IReadOnlyList<LandingRow> Rows, bool Incomplete = false);

    private static SiloClient SignedIn(LoopbackApiServer server)
    {
        var client = new SiloClient(server.Uri, new ClientIdentity("device", "Test Xbox", "xbox", "Bale"));
        client.SignIn(new TokenPair { AccessToken = "old", RefreshToken = "refresh", ExpiresIn = 3600 }, "me", "proof");
        return client;
    }

    /// <summary>
    /// What a server was asked, whatever the order. The settings are left out (Rust reads them on every Home, C# only for
    /// a progress row).
    /// </summary>
    private static string[] Asked(IEnumerable<LoopbackApiRequest> requests) => requests
        .Where(request => !request.Path.StartsWith("/api/v2/settings/", StringComparison.Ordinal))
        .Select(request => $"{request.Method} {request.Path} " + string.Join(' ', Parameters(request).Order(StringComparer.Ordinal)))
        .Order(StringComparer.Ordinal).ToArray();

    private static IEnumerable<string> Parameters(LoopbackApiRequest request) =>
        request.Target.Split('?').Skip(1).SelectMany(query => query.Split('&')).Select(Uri.UnescapeDataString);

    /// <summary>Reads through both, compares them and gives the new rows.</summary>
    private static async Task<LandingRows> SameAsync(Answer answer, Func<SiloClient, Task<Loaded>> today, Func<SiloClient, Task<LandingRows>> now)
    {
        using var server = new LoopbackApiServer(request => answer(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        return await SameAsync(server, old, client, today, now);
    }

    private static async Task<LandingRows> SameAsync(LoopbackApiServer server, SiloClient old, SiloClient client,
        Func<SiloClient, Task<Loaded>> today, Func<SiloClient, Task<LandingRows>> now)
    {
        var before = server.Requests.Length;
        var expected = await today(old);
        var asked = server.Requests;
        var rows = await now(client);
        RustPortCatalogDifferentialTests.AssertSameRows(expected.Rows, rows.Page);
        Assert.Equal(expected.Incomplete, rows.Incomplete);
        Assert.Equal(Asked(asked.Skip(before)), Asked(server.Requests.Skip(asked.Length)));
        return rows;
    }

    /// <summary>Both fail with the same exception.</summary>
    private static async Task<ApiException> SameFailureAsync(Answer answer, Func<SiloClient, Task<Loaded>> today, Func<SiloClient, Task<LandingRows>> now)
    {
        using var server = new LoopbackApiServer(request => answer(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        var expected = await Assert.ThrowsAnyAsync<ApiException>(() => today(old));
        var error = await Assert.ThrowsAnyAsync<ApiException>(() => now(client));
        Assert.Equal(expected.GetType(), error.GetType());
        Assert.Equal(expected.ResponseStatusCode, error.ResponseStatusCode);
        Assert.Equal(((expected as Problem)?.Title, (expected as Problem)?.Detail), ((error as Problem)?.Title, (error as Problem)?.Detail));
        return error;
    }

    private static async Task<Loaded> HomeTodayAsync(SiloClient client) => new(await LandingLoaderReference.Of(client).HomeAsync(Widths));
    private static Task<LandingRows> HomeNowAsync(SiloClient client) => client.Landing.HomeAsync(Widths);
    private static Task<LandingRows> SameHomeAsync(Answer answer) => SameAsync(answer, HomeTodayAsync, HomeNowAsync);

    private static async Task<Loaded> ForYouTodayAsync(SiloClient client) => new(await LandingLoaderReference.Of(client).ForYouAsync(Widths));
    private static Task<LandingRows> ForYouNowAsync(SiloClient client) => client.Landing.ForYouAsync(Widths);
    private static Task<LandingRows> SameForYouAsync(string json) => SameAsync(_ => (200, json), ForYouTodayAsync, ForYouNowAsync);

    private static string Settings(bool titleArt, bool hide) => JsonSerializer.Serialize(new
    {
        items = new[] { new { key = "ui.title_art", value = titleArt }, new { key = "catalog.hide_unwatched_episode_images", value = hide } },
    });

    /// <summary>A Home with these sections; everything else can be replaced by path.</summary>
    private static Answer Home(string sections, params (string Path, int Status, string Json)[] others) => request =>
        others.FirstOrDefault(other => request.Path.EndsWith(other.Path, StringComparison.Ordinal)) is { Path: not null } other
            ? (other.Status, other.Json)
            : request.Path switch
            {
                "/api/v2/home/sections" => (200, sections),
                "/api/v2/settings/contract/capabilities" => (200, Contract),
                "/api/v2/settings/values/effective" => (200, Settings(true, false)),
                "/api/v2/user/libraries" => (200, """{"items":[{"id":"1","type":"movies"},{"id":"9","type":"ebooks"},{"id":" ","type":"movies"},{"id":"2"}]}"""),
                "/api/v2/profiles" => (200, """{"items":[{"id":"me","name":"Me"},{"id":"other","name":"Alex"}]}"""),
                _ => (200, "{}"),
            };

    private const string Progress = """
        {"sections":[
          {"id":"next","title":"Next","section_type":"next_up","total_count":2,"items":[
            {"content_id":"e","type":"episode","title":"Pilot","series_title":"Show","series_id":"s","backdrop_url":"/still.jpg","series_poster_url":"/poster.jpg"},
            {"content_id":"f","type":"episode","title":"Two","series_id":"t","backdrop_url":"/still2.jpg","series_backdrop_url":"/wide.jpg","position_seconds":7}]},
          {"id":"go","section_type":"continue_watching","items":[{"content_id":"m","type":"movie","logo_url":"/logo.png","poster_url":"/p.jpg","item_source":"in_progress"}]},
          {"id":"empty","items":[]},
          {"id":"recent","title":"Recent","featured":true,"items":[{"content_id":"x","type":"movie","poster_url":"/x.jpg"}]}]}
        """;

    [Theory]
    [InlineData("{}")]
    [InlineData("""{"section_item_limit_max":null}""")]
    [InlineData("""{"section_item_limit_max":0}""")]
    [InlineData("""{"section_item_limit_max":-1}""")]
    [InlineData("""{"section_item_limit_max":10}""", "10")]
    [InlineData("""{"section_item_limit_max":100}""", "20")]
    public async Task HomeSendsOnlyTheAdvertisedRowCap(string capabilities, string? limit = null)
    {
        using var server = new LoopbackApiServer(request => Home(Progress, ("/home/capabilities", 200, capabilities))(request));
        using var client = SignedIn(server);
        using var first = await client.Landing.HomeAsync(Widths);
        using var second = await client.Landing.HomeAsync(Widths);
        var asked = server.Requests.Where(request => request.Path.StartsWith("/api/v2/home/", StringComparison.Ordinal)).ToArray();
        // The capabilities are read once.
        Assert.Equal(new[] { "/api/v2/home/capabilities", "/api/v2/home/sections", "/api/v2/home/sections" }, asked.Select(request => request.Path));
        Assert.All(asked.Skip(1), request => Assert.Equal(limit is null ? null : "item_limit=" + limit,
            Parameters(request).SingleOrDefault(parameter => parameter.StartsWith("item_limit", StringComparison.Ordinal))));
        using var same = await SameHomeAsync(Home(Progress, ("/home/capabilities", 200, capabilities)));
    }

    [Theory]
    [InlineData(true, true, "poster", "logo")]
    [InlineData(true, false, "still", "logo")]
    [InlineData(false, true, "poster", "poster")]
    [InlineData(false, false, "still", "poster")]
    public async Task ProgressCardsFollowTheArtworkSettings(bool titleArt, bool hide, string episode, string movie)
    {
        using var rows = await SameHomeAsync(Home(Progress, ("/effective", 200, Settings(titleArt, hide))));
        Assert.Equal((episode, movie), (rows.Card(0, 0)!.Art!.Kind, rows.Card(1, 0)!.Art!.Kind));
        Assert.Equal(new[] { "next", "go", "recent" }, rows.Rows.Select(row => row.Id));
    }

    [Theory]
    [InlineData("/contract/capabilities", 500)]
    [InlineData("/contract/capabilities", 404)]
    [InlineData("/effective", 403)]
    [InlineData("/effective", 404)]
    public async Task HomeWithoutItsSettingsUsesWhatWasKnown(string path, int status)
    {
        using var never = await SameHomeAsync(Home(Progress, (path, status, "{}")));

        var fails = false;
        using var server = new LoopbackApiServer(request => (fails
            ? Home(Progress, ("/effective", status, "{}")) : Home(Progress, ("/effective", 200, Settings(false, true))))(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        await HomeTodayAsync(old);
        using var first = await HomeNowAsync(client);
        fails = true;
        var expected = await HomeTodayAsync(old);
        using var rows = await HomeNowAsync(client);
        RustPortCatalogDifferentialTests.AssertSameRows(expected.Rows, rows.Page);
        // C# remembers what Home read, as after a read of its own.
        Assert.Equal(await old.Settings.RefreshTitleArtAsync(), await client.Settings.RefreshTitleArtAsync());
        Assert.Equal(await old.Settings.RefreshEpisodeImagesAsync(), await client.Settings.RefreshEpisodeImagesAsync());
        Assert.Equal(status == 404 ? EpisodeImagePreference.Unsupported : EpisodeImagePreference.HideUnwatched, client.Settings.KnownArtwork().EpisodeImages);
    }

    [Fact]
    public async Task HomesSettingsAreNotRememberedForTheNextProfile()
    {
        using var read = new SemaphoreSlim(0);
        using var release = new ManualResetEventSlim();
        using var server = new LoopbackApiServer(request =>
        {
            if (request.Path.EndsWith("/effective", StringComparison.Ordinal))
            {
                read.Release();
                release.Wait(TimeSpan.FromSeconds(10));
            }
            return Home(Progress, ("/effective", 200, Settings(false, true)))(request);
        });
        using var client = SignedIn(server);
        var home = HomeNowAsync(client);
        Assert.True(await read.WaitAsync(TimeSpan.FromSeconds(10)));
        client.Settings.Reset();
        release.Set();
        using var rows = await home;
        Assert.Equal((null, EpisodeImagePreference.Unknown), (client.Settings.KnownArtwork().TitleArt, client.Settings.KnownArtwork().EpisodeImages));
    }

    private const string Collections = """
        {"id":"picks","title":"Our Picks","section_type":"collection_posters","featured":true,"total_count":5,"items":[],"collections":[
          {"id":"10","source":"library","title":"Heists","item_count":3,"library_id":"1","poster_url":"/p/10.jpg","backdrop_url":"/b/10.jpg"},
          {"id":"11","source":"library","title":"Reading","item_count":1,"library_id":"9","poster_url":"/p/11.jpg"},
          {"id":"10","source":"user","title":"Mine","item_count":0,"creator_profile_id":"me"},
          {"id":"12","source":"user","title":"Shared","item_count":1200,"creator_profile_id":"other","poster_url":"/p/12.jpg"},
          {"id":"13","source":"library","title":"No library"},
          {"id":"","source":"user","title":"Blank"},
          {"id":"10","source":"library","title":"Duplicate","library_id":"1"}]}
        """;

    [Theory]
    [InlineData(200, """{"items":[{"id":"1","type":"movies"},{"id":"9","type":"ebooks"}]}""", "Heists", "Mine", "Shared")]
    [InlineData(200, "{}", "Mine", "Shared")]
    [InlineData(200, "<html>", "Mine", "Shared")]
    [InlineData(500, "{}", "Mine", "Shared")]
    public async Task HomeShowsServerCollectionsOfTheShownLibraries(int status, string libraries, params string[] titles)
    {
        using var rows = await SameHomeAsync(Home("{\"sections\":[" + Collections + "]}", ("/user/libraries", status, libraries)));
        var row = Assert.Single(rows.Rows);
        Assert.True(row is { Collections: true, Featured: false, ExploreAll: false });
        Assert.Equal(titles, Enumerable.Range(0, row.Cards).Select(column => rows.Card(0, column)!.Title));
    }

    [Fact]
    public async Task OnlyAServerCollectionNeedsTheLibraries()
    {
        const string Personal = """{"id":"p","section_type":"collection_posters","collections":[{"id":"1","source":"user"},{"id":"2","source":"library"}]}""";
        using var server = new LoopbackApiServer(request => Home("{\"sections\":[" + Personal + "]}")(request));
        using var client = SignedIn(server);
        using var rows = await HomeNowAsync(client);
        Assert.Single(rows.Rows);
        Assert.DoesNotContain(server.Requests, request => request.Path is "/api/v2/user/libraries" or "/api/v2/profiles");
    }

    [Theory]
    [InlineData("/home/capabilities")]
    [InlineData("/home/sections")]
    [InlineData("/user/libraries")]
    [InlineData("/settings/contract/capabilities")]
    [InlineData("/settings/values/effective")]
    public async Task ARejectedLoginIsRenewedOnceAndEndsHomeAfterThat(string path)
    {
        var sections = Progress.Replace("""{"id":"empty","items":[]}""", Collections);
        var home = Home(sections);
        Answer renewable = request => request.Path == Refresh ? (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""")
            : request.Path.EndsWith(path, StringComparison.Ordinal) && request.Bearer != "new" ? (401, "{}") : home(request);
        using var server = new LoopbackApiServer(request => renewable(request));
        using var client = SignedIn(server);
        using var rows = await HomeNowAsync(client);
        Assert.Equal(4, rows.Rows.Count);
        Assert.Equal("new", client.AccessToken);
        Assert.Single(server.Requests, request => request.Path == Refresh);

        Answer rejected = request => request.Path == Refresh ? renewable(request)
            : request.Path.EndsWith(path, StringComparison.Ordinal) ? (401, """{"title":"Unauthorized","detail":"Not you"}""") : home(request);
        using var rejecting = new LoopbackApiServer(request => rejected(request));
        using var ended = SignedIn(rejecting);
        var error = await Assert.ThrowsAsync<Problem>(() => HomeNowAsync(ended));
        Assert.Equal((401, "Not you"), (error.ResponseStatusCode, error.Detail));
        // The C# settings read swallows a 401; the next request then ends the session.
        if (!path.StartsWith("/settings/", StringComparison.Ordinal)) await SameFailureAsync(rejected, HomeTodayAsync, HomeNowAsync);
    }

    [Theory]
    [InlineData("/home/capabilities")]
    [InlineData("/home/sections")]
    public async Task ARefusedReadKeepsTheServersWords(string path)
    {
        var refused = Home(Progress, (path, 403, """{"type":"x/forbidden","title":"Forbidden","detail":"Not for this profile","status":403}"""));
        var error = Assert.IsType<Problem>(await SameFailureAsync(refused, HomeTodayAsync, HomeNowAsync));
        Assert.Equal("Not for this profile", error.Detail);
        Assert.Equal(400, (await SameFailureAsync(_ => (400, """{"title":"Bad request","status":400}"""), ForYouTodayAsync, ForYouNowAsync)).ResponseStatusCode);
    }

    [Theory]
    [InlineData("/home/sections")]
    [InlineData("/settings/values/effective")]
    public async Task AStoppedReadEndsAtOnce(string path)
    {
        using var server = new LoopbackApiServer(request => request.Path.EndsWith(path, StringComparison.Ordinal) ? null : Home(Progress)(request));
        using var client = SignedIn(server);
        using var cancel = new CancellationTokenSource(TimeSpan.FromMilliseconds(200));
        var error = await Assert.ThrowsAnyAsync<OperationCanceledException>(() => client.Landing.HomeAsync(Widths, null, cancel.Token));
        Assert.Equal(cancel.Token, error.CancellationToken);
    }

    [Fact]
    public async Task AnUnchangedAnswerGivesTheRowsOnScreen()
    {
        var title = "Recent";
        using var server = new LoopbackApiServer(request => Home(Progress.Replace("Recent", title))(request));
        using var client = SignedIn(server);
        using var shown = await client.Landing.HomeAsync(Widths);
        Assert.Same(shown, await client.Landing.HomeAsync(Widths, shown));
        using var smaller = await client.Landing.HomeAsync(Widths with { Poster = 100 }, shown);
        Assert.NotSame(shown, smaller);

        title = "recent";
        using var changed = await client.Landing.HomeAsync(Widths, shown);
        Assert.NotSame(shown, changed);
        Assert.Equal(("Recent", "recent"), (shown.Rows[2].Title, changed.Rows[2].Title));

        // Edited rows are not what the server said, even when the edit changed nothing.
        using var edited = changed.WithoutDismissed(changed, 2, 0);
        Assert.Equal(changed.Rows, edited.Rows);
        using var replaced = await client.Landing.HomeAsync(Widths, edited);
        Assert.NotSame(edited, replaced);
        using var flagged = replaced.WithFlags(new("x", InWatchlist: true, Favorite: false, Played: false, ClearProgress: false));
        using var restored = flagged.WithCardsFrom(replaced, "x");
        Assert.Equal((true, false), (flagged.Card(2, 0)!.InWatchlist, restored.Card(2, 0)!.InWatchlist));
    }

    [Fact]
    public async Task RandomAnswersGiveTheSameRows()
    {
        var answers = new CatalogAnswerGenerator(new Random(31000));
        var (sections, discover, titleArt, hide) = ("", "", true, false);
        using var server = new LoopbackApiServer(request => request.Path.EndsWith("/discover", StringComparison.Ordinal)
            ? (200, discover) : Home(sections, ("/effective", 200, Settings(titleArt, hide)))(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        for (var i = 0; i < 40; i++)
        {
            (sections, discover, titleArt, hide) = (answers.Sections(), answers.Discover(), i % 3 != 0, i % 2 == 0);
            using var home = await SameAsync(server, old, client, HomeTodayAsync, HomeNowAsync);
            using var forYou = await SameAsync(server, old, client, ForYouTodayAsync, ForYouNowAsync);
        }
    }

    [Theory]
    [InlineData("{}", 0)]
    [InlineData("""{"items":[]}""", 0)]
    [InlineData("""{"items":[{"key":"empty","items":[]}]}""", 0)]
    [InlineData("""{"items":[{"key":"reading","items":[{"content_id":"b","type":"ebook"},{"content_id":"c","type":"comic"}]}]}""", 0)]
    [InlineData("""{"items":[{"key":"b","items":[{"content_id":"b","type":"ebook"}]},{"key":"mixed","items":[{"content_id":"m","type":"movie"},{"content_id":"c","type":"comic"},{"content_id":"s","type":"series"}]},{"key":"audio","items":[{"content_id":"a","type":"audiobook"}]}]}""", 2)]
    public async Task ForYouShowsItsVisibleRowsInTheServersOrder(string json, int rows)
    {
        using var forYou = await SameForYouAsync(json);
        Assert.Equal(rows, forYou.Rows.Count);
    }

    [Fact]
    public async Task ForYouRowsHaveNeitherExploreAllNorTheSectionCap()
    {
        using var rows = await SameForYouAsync(JsonSerializer.Serialize(new
        {
            items = new[] { new { key = "discovery", title = "For you", kind = "recommendations",
                items = Enumerable.Range(1, 25).Select(id => new { content_id = id.ToString(), type = "movie" }) } },
        }));
        Assert.Equal((25, false), (Assert.Single(rows.Rows).Cards, rows.Rows[0].ExploreAll));

        using var server = new LoopbackApiServer(_ => (200, """{"items":[{"key":"k","items":[{"content_id":"1"}]}]}"""));
        using var client = SignedIn(server);
        using var shown = await ForYouNowAsync(client);
        Assert.Same(shown, await client.Landing.ForYouAsync(Widths, shown));
    }
}
