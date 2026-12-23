using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Requests;
using Problem = Bale.Core.Api.Models.Problem;

namespace Bale.Core.Tests;

/// <summary>Requests as the app uses them: the feed and its two pages in Rust, on a server under a path of its host.</summary>
public class RequestsFeedTests
{
    private const string Status = "/silo/api/v2/requests/status";
    private const string Mine = "/silo/api/v2/requests/mine";
    private const string Discover = "/silo/api/v2/requests/discover";
    private const string Movie = "/silo/api/v2/requests/detail/movie/1";

    private const string Enabled = """{"requests_enabled":true,"allowed":true,"state":"available","follow_supported":true}""";
    private const string RemovableEnabled = """{"requests_enabled":true,"allowed":true,"state":"available","remove_failed_supported":true}""";
    private const string EmptyMine = """{"items":[],"page":{"has_more":false}}""";
    private const string NoShelves = """{"items":[],"row_order":[]}""";
    private const string Created = """{"id":"r1","media_type":"movie","tmdb_id":1,"title":"A title","status":"pending","state":"pending","outcome":"active","updated_at":"2026-11-02T03:00:00Z"}""";
    private const string Detail = """{"media_type":"movie","tmdb_id":1,"title":"A title","availability":"missing","request":{"requestable":true}}""";
    private const string Pending = """{"id":"r1","media_type":"movie","tmdb_id":1,"state":"pending","status":"pending","outcome":"active"}""";
    private const string Others = """{"media_type":"movie","tmdb_id":1,"title":"A title","request":{"state":"pending","reason":"already_requested","request_id":"someone-else"}}""";
    private const string Follows = "/silo/api/v2/requests/follows/movie/1";
    private const string Following = """{"following":true,"requestable":false,"requested_by_viewer":false,"reason":"already_requested","state":"pending"}""";
    private const string Failed = """{"id":"r1","media_type":"movie","tmdb_id":1,"title":"Gone","status":"failed","state":"failed","outcome":"failed"}""";

    /// <summary>A Silo server that has no requests until a test says what an address answers.</summary>
    private sealed class Server : IDisposable
    {
        private readonly LoopbackApiServer _loopback;
        private readonly Dictionary<string, Queue<(int, string)>> _answers = new();

        public Server(string status = Enabled)
        {
            Answers(Status, (200, status));
            Answers(Mine, (200, EmptyMine));
            Answers(Discover, (200, NoShelves));
            Answers(Movie, (200, Detail));
            _loopback = new(Answer) { Wait = request => Waits(request) };
            Client = new SiloClient(new Uri(_loopback.Uri, "silo/"), new ClientIdentity("device", "TV", "xbox", "Bale"));
            Client.SignIn(new TokenPair { AccessToken = "token", RefreshToken = "refresh", ExpiresIn = 3600 }, "me", "proof");
        }

        public SiloClient Client { get; }
        public RequestsFeed Feed => Client.Requests;
        public LoopbackApiRequest[] Requests => _loopback.Requests;
        public LoopbackApiRequest[] Changes => Requests.Where(request => request.Method != "GET").ToArray();

        /// <summary>What the answer to a request waits for.</summary>
        public Func<LoopbackApiRequest, Task> Waits { get; set; } = _ => Task.CompletedTask;

        /// <summary>What an address answers from now on, one after the other; the last one stays.</summary>
        public void Answers(string path, params (int Status, string Json)[] answers)
        {
            lock (_answers) _answers[path] = new(answers);
        }

        public int Asked(string path) => Requests.Count(request => request.Path == path);

        private (int, string)? Answer(LoopbackApiRequest request)
        {
            lock (_answers)
            {
                if (!_answers.TryGetValue(request.Path, out var answers)) return (500, """{"title":"Not expected"}""");
                return answers.Count > 1 ? answers.Dequeue() : answers.Peek();
            }
        }

        public void Dispose()
        {
            Client.Dispose();
            _loopback.Dispose();
        }
    }

    private static string OwnList(params string[] requests) => $$$"""{"items":[{{{string.Join(',', requests)}}}],"page":{"has_more":false}}""";

    /// <summary>The buttons of a title's page: "status:Requested · Pending" and so on.</summary>
    private static string[] Buttons(RequestDetail title) => title.Draw()!.Actions.Select(action => $"{action.Kind}:{action.Label}").ToArray();

    private static string? Heading(RequestDetail title) => title.Draw()!.Drawing.GetProperty("hero").GetProperty("title").GetString();

    private static JsonElement Drawing(RequestRows rows)
    {
        using var drawing = rows.Draw(RequestsFocus.First);
        return JsonElement.Parse(drawing.Span);
    }

    [Fact]
    public async Task StartsHiddenPreservesCapabilityOnFailureAndResetsPerProfile()
    {
        using var server = new Server();
        server.Answers(Status, (200, Enabled), (403, """{"detail":"No"}"""), (200, """{"requests_enabled":true,"state":"available"}"""));
        var feed = server.Feed;
        Assert.False(feed.Capability.Enabled);
        Assert.False(feed.Capability.Resolved);
        Assert.Null(feed.LastProbeError);
        Assert.Null(feed.LastProbeSummary);
        var capability = await feed.RefreshCapabilityAsync();
        Assert.True(capability.Enabled);
        Assert.Null(feed.LastProbeError);
        Assert.Equal("requests_enabled=true, allowed=true, state=available, follow_supported=true, remove_failed_supported=null", feed.LastProbeSummary);
        Assert.Equal(capability, await feed.RefreshCapabilityAsync());
        var error = Assert.IsType<Problem>(feed.LastProbeError);
        Assert.Equal(403, error.ResponseStatusCode);
        Assert.Equal("No", error.Detail);
        Assert.Null(feed.LastProbeSummary);
        feed.Reset();
        Assert.False(feed.Capability.Enabled);
        Assert.False(feed.Capability.FollowSupported);
        Assert.Null(feed.LastProbeError);
        Assert.Null(feed.LastProbeSummary);
        Assert.False((await feed.RefreshCapabilityAsync()).Enabled);
        Assert.True(feed.Capability.Resolved);
        Assert.Null(feed.LastProbeError);
        Assert.Equal("requests_enabled=true, allowed=null, state=available, follow_supported=null, remove_failed_supported=null", feed.LastProbeSummary);
    }

    [Fact]
    public async Task CapturesInitialProbeFailureAndClearsItAfterSuccess()
    {
        using var server = new Server();
        server.Answers(Status, (403, """{"detail":"No"}"""), (200, Enabled));
        var feed = server.Feed;
        Assert.Equal(new RequestsCapability(Resolved: true), await feed.RefreshCapabilityAsync());
        Assert.IsType<Problem>(feed.LastProbeError);
        Assert.Null(feed.LastProbeSummary);
        Assert.True((await feed.RefreshCapabilityAsync()).Enabled);
        Assert.Null(feed.LastProbeError);
        Assert.Equal("requests_enabled=true, allowed=true, state=available, follow_supported=true, remove_failed_supported=null", feed.LastProbeSummary);
    }

    [Fact]
    public async Task ReadsAllMineCursorsWithoutWritingAndCachesCompleteRead()
    {
        using var server = new Server();
        server.Answers(Mine, (200, """{"items":[],"page":{"has_more":true,"next_cursor":"next opaque"}}"""), (200, OwnList(Pending)));
        using var rows = await server.Feed.LoadAsync();
        Assert.Equal(new RequestRowFacts("mine", 1), Assert.Single(rows.Rows));
        Assert.Equal("Your requests", Drawing(rows).GetProperty("rows")[0].GetProperty("title").GetString());
        Assert.Equal(3, server.Requests.Length);
        Assert.Equal(1, server.Asked(Discover));

        // The list that was read to its end counts for a title too.
        using var title = await server.Feed.LoadDetailAsync("movie", 1);
        Assert.Equal(["status:Requested · Pending", "cancel:Cancel request"], Buttons(title));
        Assert.Equal(4, server.Requests.Length);
        Assert.Empty(server.Changes);
        var pages = server.Requests.Where(request => request.Path == Mine).ToArray();
        Assert.Equal(["limit=50"], pages[0].Parameters);
        Assert.Equal(["cursor=next opaque", "limit=50"], pages[1].Parameters.Order());
        Assert.Contains("cursor=next%20opaque", pages[1].Target);
    }

    [Theory]
    [InlineData("""{"items":[],"page":{"has_more":true}}""")]
    [InlineData("""{"items":[],"page":{}}""")]
    [InlineData("""{"page":{"has_more":false}}""")]
    public async Task RejectsIncompleteMineWithoutCachingIt(string json)
    {
        using var server = new Server();
        server.Answers(Mine, (200, json), (200, EmptyMine));
        await Assert.ThrowsAsync<InvalidDataException>(() => server.Feed.LoadAsync());
        (await server.Feed.LoadDetailAsync("movie", 1)).Dispose();
        Assert.Equal(2, server.Asked(Mine));
        (await server.Feed.LoadDetailAsync("movie", 1)).Dispose();
        Assert.Equal(2, server.Asked(Mine));
        using var rows = await server.Feed.LoadAsync();
        Assert.Empty(rows.Rows);
    }

    [Fact]
    public async Task RejectsRepeatedMineCursor()
    {
        const string page = """{"items":[],"page":{"has_more":true,"next_cursor":"same"}}""";
        using var server = new Server();
        server.Answers(Mine, (200, page));
        var error = await Assert.ThrowsAsync<InvalidDataException>(() => server.Feed.LoadAsync());
        Assert.Contains("invalid request pagination", error.Message);
        Assert.Equal(2, server.Asked(Mine));
    }

    [Fact]
    public async Task LoadsDetailEvenWhenOptionalOwnReadFails()
    {
        using var server = new Server();
        await server.Feed.RefreshCapabilityAsync();
        server.Answers(Mine, (403, """{"detail":"No"}"""));
        using var title = await server.Feed.LoadDetailAsync("movie", 1);
        var drawn = title.Draw()!;
        Assert.Equal("A TITLE", drawn.Drawing.GetProperty("hero").GetProperty("title").GetString());
        Assert.Null(drawn.Cancel);
        Assert.Equal(["request:Request"], Buttons(title));
        Assert.Empty(server.Changes);
    }

    [Fact]
    public async Task CreatesOnlyOnExplicitCallWithOfficialPayloadAndAppliesServerRecord()
    {
        using var server = new Server();
        server.Answers(Movie, (200, """{"media_type":"movie","tmdb_id":1,"tvdb_id":42,"imdb_id":"tt0000001","year":2026,"title":"A title","availability":"missing","request":{"requestable":true}}"""));
        server.Answers("/silo/api/v2/requests", (201, Created));
        var feed = server.Feed;
        await feed.RefreshCapabilityAsync();
        NewRequest press;
        using (var before = await feed.LoadDetailAsync("movie", 1)) press = before.NewRequest()!;

        // Not while it isn't known that the viewer may.
        feed.Reset();
        using var title = await feed.LoadDetailAsync("movie", 1);
        Assert.Null(title.NewRequest());
        Assert.False((await feed.CreateAsync(press)).Succeeded);
        Assert.Empty(server.Changes);

        await feed.RefreshCapabilityAsync();
        Assert.True((await feed.CreateAsync(title.NewRequest()!)).Succeeded);
        var request = Assert.Single(server.Changes);
        Assert.Equal("POST", request.Method);
        Assert.Equal("/silo/api/v2/requests", request.Target);
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse(request.Body), JsonNode.Parse(
            """{"media_type":"movie","tmdb_id":1,"tvdb_id":42,"imdb_id":"tt0000001","title":"A title","year":2026}""")), request.Body);

        // The page that is open knows at once, without another read.
        Assert.Equal("r1", title.Draw()!.Cancel);
        Assert.Equal(["status:Requested · Pending", "cancel:Cancel request"], Buttons(title));
        Assert.Null(title.NewRequest());
        Assert.False((await feed.CreateAsync(press)).Succeeded);
        Assert.Single(server.Changes);
    }

    [Fact]
    public async Task UnconfirmedSubmitNeverAutomaticallyRetriesAndHoldsAcrossDetailReads()
    {
        using var server = new Server();
        server.Answers("/silo/api/v2/requests", (503, "{}"));
        var feed = server.Feed;
        await feed.RefreshCapabilityAsync();
        using var before = await feed.LoadDetailAsync("movie", 1);
        var press = before.NewRequest()!;
        var result = await feed.CreateAsync(press);
        Assert.True(result.Unconfirmed);
        Assert.Equal(RequestPresentation.UnconfirmedSubmit, result.Message);
        using var title = await feed.LoadDetailAsync("movie", 1, forceMine: true);
        Assert.Equal(["status:Not confirmed yet"], Buttons(title));
        Assert.Null(title.NewRequest());
        Assert.False((await feed.CreateAsync(press)).Succeeded);
        Assert.Equal("POST", Assert.Single(server.Changes).Method);
    }

    [Fact]
    public async Task CancelSendsEmptyBodyOnlyAfterExplicitCallAndCannotRepeatUncertainOutcome()
    {
        using var server = new Server();
        server.Answers(Mine, (200, OwnList(Pending)));
        server.Answers("/silo/api/v2/requests/r1/cancel", (504, "{}"));
        var feed = server.Feed;
        await feed.RefreshCapabilityAsync();
        using var rows = await feed.LoadAsync();
        Assert.Equal(new RequestOffer(RequestOffer.Cancel, "r1", "Waiting for approval"), rows.Card(0, 0)!.Offer);
        Assert.Empty(server.Changes);
        var result = await feed.CancelAsync("r1");
        Assert.Null(rows.Card(0, 0)!.Offer);
        Assert.True(result.Unconfirmed);
        Assert.Equal(RequestPresentation.UnconfirmedCancel, result.Message);
        Assert.False((await feed.CancelAsync("r1")).Succeeded);
        var request = Assert.Single(server.Changes);
        Assert.Equal(("POST", "/silo/api/v2/requests/r1/cancel", "{}"), (request.Method, request.Target, request.Body));
    }

    [Fact]
    public async Task FollowAndUnfollowAreExplicitAndPreserveTheStableState()
    {
        using var server = new Server();
        server.Answers(Movie, (200, Others));
        // The viewer's own request ended. It shows only while the title doesn't name another one, so also that must last.
        server.Answers(Mine, (200, OwnList(Pending.Replace("pending", "declined").Replace("active", "declined"))));
        server.Answers(Follows, (200, Following), (204, ""));
        var feed = server.Feed;
        await feed.RefreshCapabilityAsync();
        using var title = await feed.LoadDetailAsync("movie", 1);
        Assert.Equal(["status:Requested · Pending", "follow:Notify me when available"], Buttons(title));
        Assert.Empty(server.Changes);
        Assert.Equal(new(true, "We'll let you know when it's available"), await feed.FollowAsync(title, on: true));
        Assert.Equal(["status:Requested · Pending", "follow:Stop notifying me"], Buttons(title));
        Assert.True(title.Draw()!.Actions[1].On);
        Assert.Equal(new(true, "Notification turned off"), await feed.FollowAsync(title, on: false));
        Assert.Equal(["status:Requested · Pending", "follow:Notify me when available"], Buttons(title));
        Assert.False(title.Draw()!.Actions[1].On);
        Assert.Equal([("PUT", Follows), ("DELETE", Follows)], server.Changes.Select(request => (request.Method, request.Target)));
    }

    /// <summary>The page read its title again before the server answered "Notify me": the answer shows all the same.</summary>
    [Fact]
    public async Task AFollowShowsOnTheTitleThatWasReadMeanwhile()
    {
        var answers = new TaskCompletionSource();
        using var server = new Server { Waits = request => request.Method == "PUT" ? answers.Task : Task.CompletedTask };
        server.Answers(Movie, (200, Others), (200, Others.Replace("A title", "Its new title")));
        server.Answers(Follows, (200, Following));
        var feed = server.Feed;
        await feed.RefreshCapabilityAsync();
        using var title = await feed.LoadDetailAsync("movie", 1);
        var follow = feed.FollowAsync(title, on: true);
        title.Renew(await feed.LoadDetailAsync("movie", 1, forceMine: true));
        Assert.Equal("ITS NEW TITLE", Heading(title));
        Assert.Equal(["status:Requested · Pending", "follow:Notify me when available"], Buttons(title));
        answers.SetResult();
        Assert.True((await follow).Succeeded);
        Assert.Equal("ITS NEW TITLE", Heading(title));
        Assert.Equal(["status:Requested · Pending", "follow:Stop notifying me"], Buttons(title));
    }

    [Fact]
    public async Task ATitleWhosePageIsGoneShowsNothingWhateverComesLater()
    {
        using var server = new Server();
        server.Answers(Movie, (200, Others));
        server.Answers(Follows, (200, Following));
        var feed = server.Feed;
        await feed.RefreshCapabilityAsync();
        var title = await feed.LoadDetailAsync("movie", 1);
        title.Dispose();
        title.Renew(await feed.LoadDetailAsync("movie", 1));
        Assert.True((await feed.FollowAsync(title, on: true)).Succeeded);
        Assert.Null(title.Draw());
        Assert.Null(title.NewRequest());
        Assert.Null(title.Reader());
        Assert.Equal(new Uri?[] { null }, title.Pictures(["p"]));
    }

    [Fact]
    public async Task RemoveIsOfferedOnlyForFailedRequestsThatDeliveredNothingOnServersThatTakeIt()
    {
        using var old = new Server(Enabled);
        old.Answers(Mine, (200, OwnList(Failed)));
        await old.Feed.RefreshCapabilityAsync();
        using var oldRows = await old.Feed.LoadAsync();
        Assert.Null(oldRows.Card(0, 0)!.Offer);
        Assert.False((await old.Feed.RemoveFailedAsync("r1")).Succeeded);
        Assert.Empty(old.Changes);

        static string WithTarget(string id, string status) =>
            Failed.Replace("\"r1\"", $"\"{id}\"").Replace("}", $$""","targets":[{"status":"{{status}}"}]}""");
        using var server = new Server(RemovableEnabled);
        server.Answers(Mine, (200, OwnList(Failed, WithTarget("r2", "failed"), WithTarget("r3", "completed"), Pending.Replace("\"r1\"", "\"r4\""))));
        await server.Feed.RefreshCapabilityAsync();
        Assert.True(server.Feed.Capability.RemoveFailedSupported);
        using var rows = await server.Feed.LoadAsync();
        var offers = Enumerable.Range(0, 4).Select(column => rows.Card(0, column)!).ToDictionary(card => card.Key, card => card.Offer?.Action);
        Assert.Equal(RequestOffer.Remove, offers["request:r1"]);
        Assert.Equal(RequestOffer.Remove, offers["request:r2"]);
        Assert.Null(offers["request:r3"]);
        Assert.Equal(RequestOffer.Cancel, offers["request:r4"]);
        foreach (var kept in new[] { "r3", "r4" }) Assert.False((await server.Feed.RemoveFailedAsync(kept)).Succeeded);
        Assert.Empty(server.Changes);
    }

    [Fact]
    public async Task RemovalDeletesOnceDropsTheRowAndConfirms()
    {
        using var server = new Server(RemovableEnabled);
        server.Answers(Mine, (200, OwnList(Failed)));
        server.Answers("/silo/api/v2/requests/r1", (204, ""));
        var feed = server.Feed;
        await feed.RefreshCapabilityAsync();
        using var rows = await feed.LoadAsync();
        Assert.Equal(new RequestOffer(RequestOffer.Remove, "r1", "Request failed"), rows.Card(0, 0)!.Offer);

        Assert.Equal(new(true, "Request removed"), await feed.RemoveFailedAsync("r1"));

        await AssertForgottenAsync(server, rows);
        var request = Assert.Single(server.Changes);
        Assert.Equal(("DELETE", "/silo/api/v2/requests/r1", ""), (request.Method, request.Target, request.Body));
    }

    [Fact]
    public async Task RemovalElsewhereDropsTheRowSilently()
    {
        using var server = new Server(RemovableEnabled);
        server.Answers(Mine, (200, OwnList(Failed)));
        server.Answers("/silo/api/v2/requests/r1", (404, """{"type":"urn:silo:problem:not_found","status":404}"""));
        var feed = server.Feed;
        await feed.RefreshCapabilityAsync();
        using var rows = await feed.LoadAsync();

        Assert.Equal(new(true), await feed.RemoveFailedAsync("r1"));

        await AssertForgottenAsync(server, rows);
    }

    /// <summary>The request is gone from the viewer's own, without another read of them.</summary>
    private static async Task AssertForgottenAsync(Server server, RequestRows rows)
    {
        Assert.Null(rows.Card(0, 0)!.Offer);
        using var title = await server.Feed.LoadDetailAsync("movie", 1);
        Assert.Equal(["request:Request"], Buttons(title));
        Assert.Equal(1, server.Asked(Mine));
        Assert.False((await server.Feed.RemoveFailedAsync("r1")).Succeeded);
        Assert.Single(server.Changes);
    }

    [Fact]
    public async Task ConflictKeepsTheRowAndSaysWhyAndUncertainAnswersAreNeverResent()
    {
        using var server = new Server(RemovableEnabled);
        server.Answers(Mine, (200, OwnList(Failed)));
        server.Answers("/silo/api/v2/requests/r1", (409, """{"type":"urn:silo:problem:conflict","status":409}"""), (504, "{}"));
        var feed = server.Feed;
        await feed.RefreshCapabilityAsync();
        using var rows = await feed.LoadAsync();

        var conflict = await feed.RemoveFailedAsync("r1");
        Assert.False(conflict.Succeeded);
        Assert.Equal(RequestPresentation.RemoveConflict, conflict.Message);
        Assert.Equal(RequestOffer.Remove, rows.Card(0, 0)!.Offer?.Action);

        var uncertain = await feed.RemoveFailedAsync("r1");
        Assert.True(uncertain.Unconfirmed);
        Assert.Equal(RequestPresentation.UnconfirmedRemove, uncertain.Message);
        Assert.Equal(["DELETE", "DELETE"], server.Changes.Select(request => request.Method));
    }

    [Fact]
    public void DistinguishesDefiniteErrorsFromUncertainTransportOrResponseFailures()
    {
        Assert.False(RequestsFeed.IsUncertain(new Problem { ResponseStatusCode = 409, Type = "urn:silo:problem:conflict" }));
        Assert.True(RequestsFeed.IsUncertain(new Problem { ResponseStatusCode = 504 }));
        Assert.True(RequestsFeed.IsUncertain(new InvalidDataException("Incomplete")));
        Assert.True(RequestsFeed.IsUncertain(new HttpRequestException("Disconnected")));
        Assert.Equal("Not allowed", RequestsFeed.ErrorMessage(new Problem { Detail = "Not allowed" }));
    }
}
