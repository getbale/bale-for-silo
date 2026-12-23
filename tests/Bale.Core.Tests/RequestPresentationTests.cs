using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Requests;

namespace Bale.Core.Tests;

/// <summary>
/// How requests stand, in words and in what can be done about them, as the two pages of Requests show it for a server's
/// answers. The rules are Rust's (native/bale-core request_presentation.rs, request_detail.rs, request_calls/rows.rs).
/// </summary>
public sealed class RequestPresentationTests : IDisposable
{
    private readonly RequestsAnswers _answers = new();
    private readonly LoopbackApiServer _server;
    private readonly SiloClient _client;

    public RequestPresentationTests()
    {
        _server = _answers.Serve();
        _client = GridFeedTests.SignedIn(_server);
    }

    private RequestsFeed Feed => _client.Requests;

    public void Dispose()
    {
        _client.Dispose();
        _server.Dispose();
    }

    [Theory]
    [InlineData("pending", "completed", "failed", "Requested · Pending", "clock")]
    [InlineData("approved", "queued", "active", "Queued for download", "download")]
    [InlineData("processing", "completed", "active", "Adding to your library", "download")]
    [InlineData("partially_available", "downloading", "active", "Partly in your library", "download")]
    [InlineData("available", "downloading", "active", "In your library", "info")]
    [InlineData("declined", "pending", "active", "Declined", "info")]
    [InlineData("failed", "pending", "active", "Request failed", "info")]
    [InlineData("cancelled", "pending", "active", "Unavailable", "info")]
    [InlineData(null, "pending", "declined", "Declined", "info")]
    [InlineData(null, "completed", "active", "In your library", "info")]
    [InlineData("future_state", "downloading", "active", "Downloading", "download")]
    [InlineData(null, "future_status", "active", "On the way", "download")]
    public async Task MapsUserStateBeforeLegacyStatusAndOutcome(string? state, string status, string outcome, string words, string icon)
    {
        var own = Record("own", state, "2026-11-02");
        (own["status"], own["outcome"]) = (status, outcome);
        // The server names the viewer's request and says nothing else of the title: the pill goes by the request.
        var shown = await ShowAsync(Detail("""{"request_id":"own"}"""), own);
        Assert.Equal(new RequestDetailAction("status", words, icon, On: false, Focusable: false), shown.Actions[0]);
    }

    [Fact]
    public async Task ActiveMissingSeasonsOutrankLibraryAvailabilityAndUnknownStateFallsBack()
    {
        var detail = Detail("""{"state":"processing","status":"completed","requestable":false}""");
        (detail["availability"], detail["library_content_id"]) = ("available", "series");
        var shown = await ShowAsync(detail);
        Assert.Equal("status:Adding to your library:download", Row(shown));
        Assert.Null(shown.Library);
        detail["request"]!["state"] = "future_state";
        Assert.Equal("series", (await ShowAsync(detail)).Library);
        Assert.Equal("request:Request", Row(await ShowAsync(Detail())));
        Assert.Equal("status:Request limit reached:info", Row(await ShowAsync(Detail("""{"reason":"quota_exceeded"}"""))));
    }

    [Theory]
    [InlineData("true", "true", "available", true)]
    [InlineData("true", "false", "available", false)]
    [InlineData("false", "true", "available", false)]
    [InlineData("true", "true", "disabled", false)]
    [InlineData("true", "true", "not_configured", false)]
    [InlineData("true", "true", "unsupported", false)]
    [InlineData("true", "null", "available", false)]
    [InlineData("true", "true", null, false)]
    public async Task CapabilityFailsClosed(string enabled, string allowed, string? state, bool expected)
    {
        _answers.Features = (200, $$"""{"requests_enabled":{{enabled}},"allowed":{{allowed}},"state":{{(state is null ? "null" : $"\"{state}\"")}}}""");
        Assert.Equal(expected, (await Feed.RefreshCapabilityAsync()).Enabled);
    }

    [Fact]
    public async Task GroupsOwnRequestsAndUsesServerDiscoverOrderSkippingUnsupportedRows()
    {
        _answers.Mine =
        [
            Record("landed", "available", "2026-11-01"), Record("failed", "failed", "2026-11-02"),
            Record("old", "pending", "2026-10-01"), Record("new", "pending", "2026-10-02"),
            Record("cancelled", "cancelled", "2026-11-02"), Record("ebook", "pending", "2026-11-02", "ebook"),
        ];
        Discover("""[{"key":"second","type":"tmdb_chart"},{"key":"brands","type":"studios"},{"key":"first","type":"tmdb_list"},{"key":"empty","type":"tmdb_chart"}]""",
            Section("first", Result("movie", 1)), Section("second", Result("series", 2), Result("ebook", 3)),
            Section("brands", Result("movie", 4)), Section("empty", Result("ebook", 5)));
        using var rows = await Feed.LoadAsync();
        Assert.Equal([new("mine", 4), new("discover:second", 1), new("discover:first", 1)], rows.Rows);
        Assert.Equal(["request:new", "request:old", "request:failed", "request:landed"],
            Enumerable.Range(0, 4).Select(column => rows.Card(0, column)!.Key));
    }

    [Fact]
    public async Task LegacyDiscoveryInterleavesAndDeduplicatesMoviesAndSeries()
    {
        Discover("[]", Section("trending_movies", Result("movie", 1), Result("movie", 1), Result("movie", 3)),
            Section("trending_series", Result("series", 2), Result("series", 4)),
            Section("popular_movies", Result("movie", 9)), Section("upcoming_movies", Result("movie", 10)));
        using (var rows = await Feed.LoadAsync())
        {
            Assert.Equal(["Trending now", "Crowd favorites"], Drawing(rows).EnumerateArray().Select(row => row.GetProperty("title").GetString()));
            Assert.Equal([1L, 2L, 4L, 3L], Enumerable.Range(0, rows.Rows[0].Cards).Select(column => rows.Card(0, column)!.TmdbId));
        }
        Discover("[]");
        using var none = await Feed.LoadAsync();
        Assert.Empty(none.Rows);
    }

    [Theory]
    [InlineData(" MOVIE ", true)]
    [InlineData("series", true)]
    [InlineData("audiobooks", true)]
    [InlineData("audiobook", true)]
    [InlineData("ebook", false)]
    [InlineData("person", false)]
    public async Task FiltersLikeTvRequestPresentation(string type, bool expected)
    {
        _answers.Mine = [Record("own", "pending", "2026-11-02", type)];
        Discover("""[{"key":"shelf"}]""", Section("shelf", Result(type, 1)));
        using var rows = await Feed.LoadAsync();
        string[] shown = expected ? ["mine", "discover:shelf"] : [];
        Assert.Equal(shown, rows.Rows.Select(row => row.Key));
    }

    [Theory]
    [InlineData("quota_exceeded", "Request limit reached")]
    [InlineData("blocked", "You can't request media right now")]
    [InlineData("future_code", null)]
    [InlineData("one or more targets failed", "One or more targets failed")]
    [InlineData("  ", null)]
    public async Task FormatsReasonsWithoutLeakingServerTokens(string reason, string? expected)
    {
        var own = Record("own", "failed", "2026-11-02");
        (own["outcome"], own["last_error"]) = ("failed", reason);
        var shown = await ShowAsync(Detail(), own);
        Assert.Equal(expected is null ? "Request failed" : $"Request failed · {expected}", Details(shown));
    }

    [Fact]
    public async Task FormatsDatesQualityAndArtwork()
    {
        Assert.Equal("Nov 2", RequestPresentation.Day(DateTimeOffset.Parse("2026-11-02T03:00:00Z"), TimeZoneInfo.Utc, CultureInfo.GetCultureInfo("en-US")));
        var own = Record("own", "pending", "2026-11-02");
        own["targets"] = JsonNode.Parse("""[{"quality":"1080p","status":"downloading"},{"quality":"4K","status":"queued"}]""");
        Assert.EndsWith(" · 1080p downloading · 4K queued", Details(await ShowAsync(Detail(), own)));
        own["targets"]!.AsArray().RemoveAt(1);
        Assert.EndsWith(" · 1080p", Details(await ShowAsync(Detail(), own)));

        var pictures = await PicturesAsync("/poster.jpg", "/backdrop.jpg");
        Assert.Equal(("https://image.tmdb.org/t/p/w500/poster.jpg", "https://image.tmdb.org/t/p/w780/backdrop.jpg"), pictures);
        Assert.Equal(("https://example.com/poster.jpg", null), await PicturesAsync("https://example.com/poster.jpg", " "));
        Assert.Equal((null, null), await PicturesAsync("file:///private", null));
    }

    [Fact]
    public async Task PrimaryActionAndFollowGatingMatchOfficialDetailState()
    {
        await Feed.RefreshCapabilityAsync();
        Assert.Equal("request:Request", Row(await ShowAsync(Detail())));
        Assert.Equal("requesting:Requesting…", Row(await ShowAsync(Detail(), submitting: true)));
        await LeaveOpenAsync(title => Feed.CreateAsync(title.NewRequest()!));
        Assert.Equal("status:Not confirmed yet:clock", Row(await ShowAsync(Detail())));

        var others = Detail("""{"state":"pending","status":"pending","reason":"already_requested"}""");
        Assert.Equal("status:Requested · Pending:clock | follow:Notify me when available", Row(await ShowAsync(others)));
        others["request"]!["requested_by_viewer"] = true;
        Assert.Equal("status:Requested · Pending:clock", Row(await ShowAsync(others)));
        others["request"]!["requested_by_viewer"] = false;
        Assert.Contains("follow:", Row(await ShowAsync(others)));
        await WithoutFollowAsync(async () => Assert.Equal("status:Requested · Pending:clock", Row(await ShowAsync(others))));
        others["request"]!["state"] = "available";
        others["library_content_id"] = "library";
        Assert.Equal("open:Open in Library", Row(await ShowAsync(others)));
    }

    [Fact]
    public async Task OwnRecordPreventsDuplicateAndEndedRequestOffersRequestAgain()
    {
        await Feed.RefreshCapabilityAsync();
        var detail = Detail();
        var own = Record("own", "processing", "2026-11-02");
        own["status"] = "completed";
        Assert.Equal("status:Adding to your library:download", Row(await ShowAsync(detail, own)));
        using (var title = await OpenAsync(detail, own)) Assert.Null(title.NewRequest());

        (own["state"], own["status"]) = ("pending", "pending");
        Assert.Equal("own", (await ShowAsync(detail, own)).Cancel);
        Assert.Null((await ShowAsync(detail, own, cancelling: true)).Cancel);
        await LeaveOpenAsync(_ => Feed.CancelAsync("own"), own);
        Assert.Null((await ShowAsync(detail, own)).Cancel);

        (own["state"], own["outcome"], own["outcome_reason"]) = ("declined", "declined", "quota_exceeded");
        var ended = await ShowAsync(detail, own);
        Assert.Equal("request-again:Request Again", Row(ended));
        Assert.Equal("Declined · Request limit reached", Details(ended));
        var landed = await ShowAsync(Detail("""{"state":"available"}"""), own);
        Assert.Equal("status:In your library:info", Row(landed));
        Assert.Equal("", Details(landed));
    }

    [Fact]
    public async Task RequestDetailRowHasOnePrimaryPlaceAndOneLabelledSecondAction()
    {
        await Feed.RefreshCapabilityAsync();
        Assert.Equal("request:Request", Row(await ShowAsync(Detail())));
        Assert.Equal("requesting:Requesting…", Row(await ShowAsync(Detail(), submitting: true)));
        await LeaveOpenAsync(title => Feed.CreateAsync(title.NewRequest()!));
        var unconfirmed = await ShowAsync(Detail());
        Assert.Equal("status:Not confirmed yet:clock", Row(unconfirmed));
        Assert.False(unconfirmed.Actions[0].Focusable);

        // Someone else's request: the pill, then Notify (or Stop notifying) when following is supported.
        var others = Detail("""{"state":"pending","status":"pending","reason":"already_requested"}""");
        Assert.Equal("status:Requested · Pending:clock | follow:Notify me when available", Row(await ShowAsync(others)));
        others["request"]!["following"] = true;
        Assert.Equal("status:Requested · Pending:clock | follow:Stop notifying me:on", Row(await ShowAsync(others)));
        await WithoutFollowAsync(async () => Assert.Equal("status:Requested · Pending:clock", Row(await ShowAsync(others))));
        others["request"]!["state"] = "processing";
        Assert.Equal("status:On the way:download | follow:Stop notifying me:on", Row(await ShowAsync(others)));

        // Your own pending request: the pill and Cancel request, which stays while it cancels (PM-Req-3).
        var detail = Detail("""{"state":"pending","status":"pending","requested_by_viewer":true,"request_id":"own"}""");
        var own = Record("own", "pending", "2026-11-02");
        var waiting = await ShowAsync(detail, own);
        Assert.Equal("status:Requested · Pending:clock | cancel:Cancel request", Row(waiting));
        Assert.True(waiting.Actions[1].Focusable);
        Assert.Equal(Row(waiting), Row(await ShowAsync(detail, own, cancelling: true)));
        await LeaveOpenAsync(_ => Feed.CancelAsync("own"), own);
        Assert.Equal("status:Requested · Pending:clock", Row(await ShowAsync(detail, own)));

        // Ended: Request Again; in the library: Open in Library.
        (own["state"], own["outcome"]) = ("declined", "declined");
        Assert.Equal("request-again:Request Again", Row(await ShowAsync(Detail(), own)));
        var landed = Detail("""{"state":"available"}""");
        landed["library_content_id"] = "library";
        Assert.Equal("open:Open in Library", Row(await ShowAsync(landed)));
    }

    [Fact]
    public async Task RequestDetailDetailsLineIsTheCreditThenTheRequestFacts()
    {
        Assert.Equal("Directed by A director", Details(await ShowAsync(Directed())));
        Assert.Equal("Directed by A director · Requested by another member",
            Details(await ShowAsync(Directed("""{"state":"pending","status":"pending","reason":"already_requested"}"""))));

        var own = Record("own", "pending", "2026-11-02");
        own["targets"] = JsonNode.Parse("""[{"quality":"1080p"}]""");
        var day = RequestPresentation.Day(DateTimeOffset.Parse("2026-11-02T00:00:00Z"));
        Assert.Equal($"Directed by A director · Requested {day} · 1080p", Details(await ShowAsync(
            Directed("""{"state":"pending","status":"pending","requested_by_viewer":true,"request_id":"own"}"""), own)));

        (own["state"], own["outcome"], own["outcome_reason"]) = ("declined", "declined", "quota_exceeded");
        Assert.Equal("Directed by A director · Declined · Request limit reached", Details(await ShowAsync(Directed(), own)));
        (own["state"], own["outcome"], own["outcome_reason"]) = ("failed", "failed", null);
        Assert.Equal("Directed by A director · Request failed", Details(await ShowAsync(Directed(), own)));
    }

    [Theory]
    [InlineData("movie", "2026 · Movie")]
    [InlineData("series", "2026 · Series")]
    public async Task RequestsLandingHeroMetadataNamesTheType(string type, string expected)
    {
        var title = Result(type, 7);
        (title["year"], title["vote_average"]) = (2026, 7.1);
        Discover("""[{"key":"shelf"}]""", Section("shelf", title));
        using var rows = await Feed.LoadAsync();
        var hero = Drawing(rows)[0].GetProperty("cards")[0].GetProperty("hero");
        Assert.Equal(expected, hero.GetProperty("metadata")[0].GetString());
        Assert.Single(hero.GetProperty("ratings").EnumerateArray());
    }

    [Theory]
    [InlineData(null, null, null, "Directed by A director")]
    [InlineData("pending", "active", "1080p", "Directed by A director · Requested · Pending · 1080p")]
    [InlineData("processing", "active", "4K", "Directed by A director · On the way · 4K")]
    [InlineData("declined", "declined", null, "Directed by A director · Declined · Request limit reached")]
    [InlineData("failed", "failed", null, "Directed by A director · Request failed · Request limit reached")]
    [InlineData("available", null, null, "Directed by A director · In your library")]
    [InlineData("pending", null, null, "Directed by A director · Requested by another member")]
    public async Task RequestsLandingDetailsLineUsesTheRequestDetailStatus(string? status, string? outcome, string? quality, string expected)
    {
        var detail = Directed();
        JsonObject? own = null;
        if (outcome is not null)
        {
            own = Record("own", status!, "2026-11-02");
            (own["outcome"], own["status"], own["outcome_reason"]) = (outcome, status, "quota_exceeded");
            if (quality is not null) own["targets"] = new JsonArray(new JsonObject { ["quality"] = quality });
        }
        else if (status == "available") detail["availability"] = status;
        else if (status is not null) detail["request"] = new JsonObject { ["state"] = status, ["reason"] = "already_requested" };
        Discover("""[{"key":"shelf"}]""", Section("shelf", Result("movie", 1)));
        using var title = await OpenAsync(detail, own);
        using var rows = await Feed.LoadAsync();
        using var hero = rows.SetTitle("tmdb:movie:1", title, logo: null)!;
        Assert.Equal(expected, JsonElement.Parse(hero.Span).GetProperty("details").GetString());
    }

    [Fact]
    public async Task TheListsJsonHasTheShapeTheDllReads()
    {
        var title = Result("movie", 1);
        title["title"] = "A title: the sequel";
        Discover("[]", Section("trending_movies", title));
        using var rows = await Feed.LoadAsync();
        using var drawing = rows.Draw(RequestsFocus.First);
        var root = JsonElement.Parse(drawing.Span);
        Assert.Equal(JsonValueKind.Null, root.GetProperty("badge_style").ValueKind);
        var row = root.GetProperty("rows")[0];
        Assert.Equal("Trending now", row.GetProperty("title").GetString());
        Assert.Equal("poster", row.GetProperty("shape").GetString());
        var card = row.GetProperty("cards")[0];
        Assert.Equal("tmdb:movie:1", card.GetProperty("id").GetString());
        var hero = card.GetProperty("hero");
        Assert.Equal("A TITLE", hero.GetProperty("title").GetString());
        Assert.Equal("THE SEQUEL", hero.GetProperty("subtitle").GetString());
        Assert.Equal(JsonValueKind.Array, hero.GetProperty("ratings").ValueKind);
    }

    [Fact]
    public async Task ReturnSendsRailPositionsAndStablePictureKeysTogether()
    {
        var focus = RequestsFocus.First.MovedTo("discover:shelf", "tmdb:movie:2", new(0, 1), slot: 1);
        var keys = await SignedAsync("first");
        Assert.Equal(3, keys.Distinct().Count());
        // A server signs its addresses anew with every answer: they are the same pictures.
        Assert.Equal(keys, await SignedAsync("second"));

        // The second card's poster, logo and backdrop.
        async Task<string[]> SignedAsync(string signature)
        {
            var landed = Result("movie", 2);
            (landed["availability"], landed["library_content_id"]) = ("available", "library");
            (landed["poster_path"], landed["backdrop_path"]) = ($"https://art.example/poster.jpg?{signature}", $"https://art.example/wide.jpg?{signature}");
            _answers.Titles["movie/2"] = (200, landed.ToJsonString());
            Discover("""[{"key":"shelf"}]""", Section("shelf", Result("movie", 1), landed));
            using var rows = await Feed.LoadAsync();
            using var title = await Feed.LoadDetailAsync("movie", 2);
            rows.SetTitle("tmdb:movie:2", title, new Uri($"https://art.example/logo.png?{signature}"))!.Dispose();
            var rail = Drawing(rows, focus)[0];
            Assert.Equal(1, rail.GetProperty("column").GetInt32());
            Assert.Equal(1, rail.GetProperty("slot").GetInt32());
            var card = rail.GetProperty("cards")[1];
            var hero = card.GetProperty("hero");
            var shown = new[] { card.GetProperty("picture"), hero.GetProperty("logo"), hero.GetProperty("backdrop") }.Select(key => key.GetString()!).ToArray();
            Assert.All(rows.Pictures(shown), address => Assert.Equal("?" + signature, address!.Query));
            return shown;
        }
    }

    [Fact]
    public async Task RustRequestDetailJsonCarriesTheRowTheAlertAndTheRail()
    {
        await Feed.RefreshCapabilityAsync();
        var detail = Detail("""{"state":"pending","status":"pending","requested_by_viewer":true,"request_id":"own"}""");
        (detail["overview"], detail["year"]) = ("Overview", 2024);
        var kept = JsonNode.Parse("""{"media_type":"movie","tmdb_id":3,"title":"Kept","availability":"available","library_content_id":"lib"}""");
        detail["recommendations"] = new JsonArray(Result("movie", 2), kept, Result("person", 4));
        using var title = await OpenAsync(detail, Record("own", "pending", "2026-11-02"));
        var shown = title.Draw(alert: "Couldn't cancel")!;
        var root = shown.Drawing;
        Assert.Equal("A TITLE", root.GetProperty("hero").GetProperty("title").GetString());
        Assert.Equal("Couldn't cancel", root.GetProperty("hero").GetProperty("alert").GetString());
        Assert.StartsWith("Requested ", root.GetProperty("hero").GetProperty("details").GetString());
        var actions = root.GetProperty("actions");
        Assert.Equal(["status", "cancel"], actions.EnumerateArray().Select(action => action.GetProperty("kind").GetString()));
        Assert.Equal("clock", actions[0].GetProperty("icon").GetString());
        Assert.False(actions[1].TryGetProperty("icon", out _));
        var section = root.GetProperty("sections")[0];
        Assert.Equal("More like this", section.GetProperty("title").GetString());
        var cards = section.GetProperty("cards");
        Assert.Equal(2, cards.GetArrayLength());
        Assert.False(cards[0].GetProperty("watched").GetBoolean());
        Assert.True(cards[1].GetProperty("watched").GetBoolean());
        Assert.Empty(cards[1].GetProperty("badges").EnumerateArray());
        Assert.Equal([new("tmdb:movie:2", null, "movie", 2), new("tmdb:movie:3", "lib", "movie", 3)], shown.Cards);
        // One rail that stays where it is: no kind, and none of the title page's marks.
        Assert.False(section.TryGetProperty("kind", out _));
        Assert.False(section.TryGetProperty("play_sign", out _));
        // No recommendations: no section, so no heading.
        var plain = (await ShowAsync(Detail())).Drawing;
        Assert.Empty(plain.GetProperty("sections").EnumerateArray());
        Assert.False(plain.GetProperty("hero").TryGetProperty("alert", out _));
    }

    /// <summary>The title's page as the server has the title and the viewer's own request now.</summary>
    private Task<RequestDetail> OpenAsync(JsonObject detail, JsonObject? own = null)
    {
        _answers.Titles["movie/1"] = (200, detail.ToJsonString());
        _answers.Mine = own is null ? [] : [own];
        return Feed.LoadDetailAsync("movie", 1, forceMine: true);
    }

    private async Task<RequestDrawing> ShowAsync(JsonObject detail, JsonObject? own = null, bool submitting = false, bool cancelling = false)
    {
        using var title = await OpenAsync(detail, own);
        return title.Draw(submitting, cancelling)!;
    }

    /// <summary>A press on the title's page that a proxy answers: nobody says what became of it.</summary>
    private async Task LeaveOpenAsync(Func<RequestDetail, Task<RequestMutationResult>> press, JsonObject? own = null)
    {
        _answers.Change = (504, "");
        using var title = await OpenAsync(Detail(), own);
        Assert.True((await press(title)).Unconfirmed);
    }

    private async Task WithoutFollowAsync(Func<Task> check)
    {
        _answers.Features = (200, RequestsAnswers.Enabled.Replace("\"follow_supported\":true", "\"follow_supported\":false"));
        await Feed.RefreshCapabilityAsync();
        await check();
        _answers.Features = (200, RequestsAnswers.Enabled);
        await Feed.RefreshCapabilityAsync();
    }

    /// <summary>The addresses that a card's poster and its hero's backdrop come from.</summary>
    private async Task<(string? Poster, string? Backdrop)> PicturesAsync(string? poster, string? backdrop)
    {
        var title = Result("movie", 1);
        (title["poster_path"], title["backdrop_path"]) = (poster, backdrop);
        Discover("""[{"key":"shelf"}]""", Section("shelf", title));
        using var rows = await Feed.LoadAsync();
        // The shelf is the last row: the viewer's own requests come first.
        var card = Drawing(rows).EnumerateArray().Last().GetProperty("cards")[0];
        return (Address(card.GetProperty("picture")), Address(card.GetProperty("hero").GetProperty("backdrop")));

        string? Address(JsonElement key) => key.GetString() is { } name ? rows.Pictures([name])[0]!.AbsoluteUri : null;
    }

    private void Discover(string order, params JsonObject[] sections) =>
        _answers.Discover = (200, new JsonObject { ["items"] = new JsonArray(sections), ["row_order"] = JsonNode.Parse(order) }.ToJsonString());

    /// <summary>The rows as bale_ui reads them.</summary>
    private static JsonElement Drawing(RequestRows rows, RequestsFocus? focus = null)
    {
        using var drawing = rows.Draw(focus ?? RequestsFocus.First);
        return JsonElement.Parse(drawing.Span).GetProperty("rows");
    }

    /// <summary>The buttons: "status:Requested · Pending:clock | follow:Stop notifying me:on" and so on.</summary>
    private static string Row(RequestDrawing shown) => string.Join(" | ", shown.Actions.Select(action =>
        $"{action.Kind}:{action.Label}{(action.Icon is { } icon ? $":{icon}" : "")}{(action.On ? ":on" : "")}"));

    private static string Details(RequestDrawing shown) => shown.Drawing.GetProperty("hero").GetProperty("details").GetString()!;

    private static JsonObject Detail(string request = """{"requestable":true}""") => new()
    {
        ["media_type"] = "movie", ["tmdb_id"] = 1, ["title"] = "A title", ["request"] = JsonNode.Parse(request), ["availability"] = "missing",
    };

    private static JsonObject Directed(string request = """{"requestable":true}""")
    {
        var detail = Detail(request);
        detail["director"] = "A director";
        return detail;
    }

    private static JsonObject Record(string id, string? state, string date, string type = "movie") => new()
    {
        ["id"] = id, ["media_type"] = type, ["tmdb_id"] = 1, ["state"] = state, ["status"] = "pending", ["outcome"] = "active",
        ["created_at"] = date + "T00:00:00Z",
    };

    private static JsonObject Result(string type, long id) => new()
    {
        ["media_type"] = type, ["tmdb_id"] = id, ["title"] = "Title", ["request"] = new JsonObject { ["requestable"] = true },
    };

    private static JsonObject Section(string key, params JsonNode[] titles) =>
        new() { ["key"] = key, ["title"] = key, ["results"] = new JsonArray(titles) };
}
