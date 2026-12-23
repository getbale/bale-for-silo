using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox;
using Bale.Xbox.Services;
using static Bale.Core.Tests.PlaybackTestSupport;
using static Bale.Core.Tests.TitlePageTests;

namespace Bale.Core.Tests;

public class DebugNavigationFileTests
{
    private const string Movie = "movie-1";
    private const string Cached = """
        {"content_id":"movie-1","type":"movie","versions":[
          {"file_id":"file-hd","resolution":"1080p","codec_video":"h264","audio_tracks":[{},{}]}]}
        """;
    private const string Fresh = """
        {"content_id":"movie-1","type":"movie","versions":[
          {"file_id":"file-hd","resolution":"1080p","codec_video":"h264"},
          {"file_id":"file-uhd","resolution":"2160p","codec_video":"hevc","hdr":true,
           "video_tracks":[{"codec":"hevc","width":3840,"height":2160,"bit_depth":10,"dv_profile":8}]}]}
        """;

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void ExactPickRefreshesPreloadedInventoryAndSurvivesSummaryAndPlay(bool pretendHdr) => PageThread.Run(async () =>
    {
        using var server = Titles((200, Cached), (200, Fresh));
        using var client = GridFeedTests.SignedIn(server);
        var cached = await client.Detail.GetAsync(Movie);
        using var page = await OpenAsync(client, Movie, "movie");
        Assert.Same(cached, page.Inventory);
        page.Picks.Select(cached, PlaybackSelectorKind.Audio, new("", "", false, TrackIndex: 1));
        var request = new DebugNavigationRequest(Movie, "file-uhd", 0);

        var result = await page.DebugSelectPlaybackAsync(request, CancellationToken.None);

        Assert.Equal("200 OK", result.Status);
        Assert.Equal(new[] { Movie, Movie }, TitlesAsked(server));
        Assert.Equal(new PlaybackSelection("file-uhd"), page.Selection); // Clear old file's tracks, like the picker.
        Assert.Contains("file=file-uhd", page.DebugSelection);
        Assert.Equal(2, page.Inventory.Versions.Count);
        Assert.Equal("top", Assert.Single(page.View.Shown));
        // The debug refresh is page-local; the production cache and its version objects are unchanged.
        Assert.Same(cached, await client.Detail.GetAsync(Movie));
        Assert.Single(cached.Versions);

        await page.DebugOpenPlayerAsync(request);
        var handoff = page.Handoff!.Value;
        Assert.Same(page.Inventory, handoff.Detail);
        Assert.Equal("file-uhd", handoff.Selection.FileId);
        Assert.Equal(0, handoff.Start);
        Assert.True(handoff.Exact);
        // A small/SDR display and missing DV claims must not erase an explicit pick: the server may transcode.
        var device = DebugHdrPlayback.Capabilities(pretendHdr, ConsoleEvidence.Default);
        Assert.Empty(device.Hdr.DolbyVisionProfiles);
        var selected = PlaybackFormatting.SelectVersion(handoff.Detail.Versions, new(1080, device.VideoDecode), handoff.Selection.FileId);
        Assert.Equal("file-uhd", selected!.FileId);
        Assert.Equal("file-uhd", PlaybackStartBuilder.Build(handoff.Detail, handoff.Selection, "profile", "attempt", 0,
            device, Identity).FileId);
        Assert.Contains(PlaybackFormatting.SelectorOptions(PlaybackSelectorKind.Version, page.Inventory, page.Selection),
            option => option.FileId == "file-uhd");
    });

    [Theory]
    [InlineData("file-missing")]
    [InlineData("file-hd")]
    public void UnknownOrRemovedFileIs404OnlyAfterFreshReadAndNeverFallsBack(string file) => PageThread.Run(async () =>
    {
        using var server = Titles((200, Cached), (200, Fresh.Replace("file-hd", "file-replaced")));
        using var client = GridFeedTests.SignedIn(server);
        using var page = await OpenAsync(client, Movie, "movie");

        var result = await page.DebugSelectPlaybackAsync(new(Movie, file, null), CancellationToken.None);

        Assert.Equal("404 Not Found", result.Status);
        Assert.Contains("checked fresh server detail", result.Body);
        Assert.Equal(2, TitlesAsked(server).Length);
        Assert.Equal(PlaybackSelection.Auto, page.Selection);
        Assert.Null(page.Handoff);
        Assert.Empty(page.View.Shown);
    });

    [Fact]
    public void NoFileKeepsTheNormalCachedAutoPath() => PageThread.Run(async () =>
    {
        using var server = Titles((200, Cached));
        using var client = GridFeedTests.SignedIn(server);
        var cached = await client.Detail.GetAsync(Movie);
        using var page = await OpenAsync(client, Movie, "movie");
        Assert.Equal("200 OK", (await page.DebugSelectPlaybackAsync(new(Movie, null, null), CancellationToken.None)).Status);
        Assert.Single(TitlesAsked(server));
        Assert.Same(cached, page.Inventory);
        Assert.Equal(PlaybackSelection.Auto, page.Selection);
        Assert.Equal(0, page.FocusedAction); // Play has focus, ready for `play`.
    });

    [Fact]
    public void ATitleWithoutPlayIsAConflict() => PageThread.Run(async () =>
    {
        using var server = Titles((200, Cached.Replace("\"type\":\"movie\"", "\"type\":\"audiobook\"")));
        using var client = GridFeedTests.SignedIn(server);
        using var page = await OpenAsync(client, Movie, "audiobook");
        var result = await page.DebugSelectPlaybackAsync(new(Movie, null, null), CancellationToken.None);
        Assert.Equal("409 Conflict", result.Status);
        Assert.Equal(-1, page.FocusedAction);
        await page.DebugOpenPlayerAsync(new(Movie, null, null));
        Assert.Null(page.Handoff);
    });

    [Fact]
    public void DeletedContentReturns404FromTheAuthoritativeRead() => PageThread.Run(async () =>
    {
        using var server = Titles((200, Cached), (404, "{}"));
        using var client = GridFeedTests.SignedIn(server);
        using var page = await OpenAsync(client, Movie, "movie");
        var result = await page.DebugSelectPlaybackAsync(new(Movie, "file-uhd", null), CancellationToken.None);
        Assert.Equal("404 Not Found", result.Status);
        Assert.Contains("target no longer exists", result.Body);
        Assert.Equal(PlaybackSelection.Auto, page.Selection);
    });

    [Theory]
    [InlineData("other-content", false)]
    [InlineData("movie-1", true)]
    public void NeverSelectsFromAnotherContentOrAContainerResponse(string responseId, bool container) => PageThread.Run(async () =>
    {
        var response = Fresh.Replace("movie-1", responseId);
        if (container) response = response.Replace("\"type\":\"movie\"", "\"type\":\"series\"");
        using var server = Titles((200, Cached), (200, response));
        using var client = GridFeedTests.SignedIn(server);
        using var page = await OpenAsync(client, Movie, "movie");
        var result = await page.DebugSelectPlaybackAsync(new(Movie, "file-uhd", null), CancellationToken.None);
        Assert.Equal("409 Conflict", result.Status);
        Assert.Equal(PlaybackSelection.Auto, page.Selection);
        Assert.Single(page.Inventory.Versions);
    });

    /// <summary>Whichever of the two the route names, the page is the series' and Play's episode has the file.</summary>
    [Theory]
    [InlineData("show", "series")]
    [InlineData("1-1", "episode")]
    public void SeriesAndEpisodeRoutesRefreshOnlyTheActualPlayEpisode(string requestedId, string kind) => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = await OpenAsync(silo.Client, requestedId, kind);
        var line = page.Page.Line()!;
        Assert.Equal(("show", "1-1"), (line.Title.ContentId, line.Playing!.ContentId));
        var asked = silo.Asked.Length;

        var result = await page.DebugSelectPlaybackAsync(new(requestedId, "f", null), CancellationToken.None);

        Assert.Equal("200 OK", result.Status);
        // The seasons around the shown one may still be on their way.
        Assert.Equal("GET catalog/items/1-1", Assert.Single(silo.Asked[asked..], request => request.StartsWith("GET catalog/items/", StringComparison.Ordinal)));
        var refreshed = page.Page.Line()!;
        Assert.Same(line.Title, refreshed.Title);
        Assert.Equal("1-1", refreshed.Playing!.ContentId);
        Assert.NotSame(line.Playing, refreshed.Playing);
        Assert.Equal("f", page.Selection.FileId);
        Assert.Equal(PlaybackSelection.Auto, page.Picks.For(line.Title));
    });

    [Fact]
    public void ExactPickCanCrossTheNormalPickersEditionScope() => PageThread.Run(async () =>
    {
        var response = Fresh
            .Replace("\"file_id\":\"file-hd\"", "\"file_id\":\"file-hd\",\"edition_key\":\"standard\",\"edition_raw\":\"Standard\"")
            .Replace("\"file_id\":\"file-uhd\"", "\"file_id\":\"file-uhd\",\"edition_key\":\"alternate\",\"edition_raw\":\"Alternate\"");
        using var server = Titles((200, response), (200, response));
        using var client = GridFeedTests.SignedIn(server);
        using var page = await OpenAsync(client, Movie, "movie");
        page.Picks.Select(page.Inventory, PlaybackSelectorKind.Version, new("", "", false, FileId: "file-hd"));
        Assert.DoesNotContain(PlaybackFormatting.SelectorOptions(PlaybackSelectorKind.Version, page.Inventory, page.Selection),
            option => option.FileId == "file-uhd"); // Normal Version is deliberately scoped to Standard.

        Assert.Equal("200 OK", (await page.DebugSelectPlaybackAsync(new(Movie, "file-uhd", null), CancellationToken.None)).Status);

        Assert.Equal("file-uhd", page.Selection.FileId);
        Assert.Contains(PlaybackFormatting.SelectorOptions(PlaybackSelectorKind.Version, page.Inventory, page.Selection),
            option => option.FileId == "file-uhd");
    });

    [Theory]
    [InlineData("navigation")]
    [InlineData("target")]
    [InlineData("generation")]
    [InlineData("tracks")]
    [InlineData("profile")]
    [InlineData("client")]
    [InlineData("cancel")]
    [InlineData("flags")]
    public void RefreshCannotApplyAfterNavigationProfileOrChoiceChanges(string change) => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var otherClient = Create(new StubHandler());
        using var page = await OpenAsync(silo.Client, "show", "series");
        var before = page.Page.Line()!;
        var finish = silo.Hold("catalog/items/1-1");
        using var cancel = new CancellationTokenSource();
        var asked = silo.Asked.Length;
        var pending = page.DebugSelectPlaybackAsync(new("show", "f", null), cancel.Token);
        await UntilAsync(() => silo.Asked.Length > asked);
        switch (change)
        {
            case "navigation": page.Leave(); break;
            case "target": page.Page.Tell(new TitlePageEvent.Focus("episodes", "1-2", Column: 1)); break;
            case "generation":
                silo.Hold("catalog/series/show/seasons");
                page.Page.Retry();
                break;
            case "tracks": page.PickATrack(); break;
            case "profile": silo.Client.UseProfile("other-profile"); break;
            case "client": Session.Client = otherClient; break;
            case "cancel": cancel.Cancel(); break;
            case "flags": page.Page.Tell(new TitlePageEvent.Toggle("favorite")); break;
        }
        finish.SetResult();
        if (change == "cancel") await Assert.ThrowsAnyAsync<OperationCanceledException>(() => pending);
        else
        {
            var result = await pending.WaitAsync(TimeSpan.FromSeconds(5));
            Assert.Equal(change == "flags" ? "200 OK" : "409 Conflict", result.Status);
        }
        if (change == "flags")
        {
            Assert.Contains(page.Page.More(), row => row.Label == "Remove from Favorites");
            Assert.Equal("f", page.Selection.FileId);
            Assert.NotSame(before.Playing, page.Inventory);
        }
        else
        {
            Assert.Equal(PlaybackSelection.Auto, page.Picks.For(before.Playing));
            Assert.Equal(-1, page.FocusedAction);
            if (change is not ("target" or "generation")) Assert.Same(before.Playing, page.Inventory);
        }
    });

    /// <summary>What the debug server waits for before it answers `open`.</summary>
    [Fact]
    public void APageIsLoadedOnceItsSeasonsPlaysTitleAndAutoAreKnown() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        var (seasons, episode) = (silo.Hold("catalog/series/show/seasons"), silo.Hold("catalog/items/1-1"));
        Session.Client = silo.Client;
        using var page = new RustDetailPage(silo.Client, "show", "series");
        Assert.Equal("loading", page.DebugNavigationState);
        await UntilAsync(() => page.Page.Progress().State == "loaded");
        Assert.Equal("loading", page.DebugNavigationState);
        seasons.SetResult();
        await UntilAsync(() => page.Page.Progress().SeasonsRead);
        Assert.Equal("loading", page.DebugNavigationState);
        Assert.Equal("409 Conflict", (await page.DebugSelectPlaybackAsync(new("show", null, null), CancellationToken.None)).Status);
        episode.SetResult();
        await UntilAsync(() => page.DebugNavigationState == "loaded");
        page.Leave();
        Assert.Equal("loading", page.DebugNavigationState);
    });

    [Theory]
    [InlineData(404, "not-found")]
    [InlineData(500, "failed")]
    public void AFailedPageSaysSo(int status, string state) => PageThread.Run(async () =>
    {
        using var server = Titles((status, "{}"));
        using var client = GridFeedTests.SignedIn(server);
        using var page = new RustDetailPage(client, Movie, "movie");
        await UntilAsync(() => page.DebugNavigationState != "loading");
        Assert.Equal(state, page.DebugNavigationState);
    });

    /// <summary>The signed-in page with all its parts; what it has shown until then is of no interest.</summary>
    private static async Task<RustDetailPage> OpenAsync(SiloClient client, string id, string kind)
    {
        Session.Client = client;
        var page = new RustDetailPage(client, id, kind);
        await UntilAsync(() => page.DebugNavigationState == "loaded");
        page.View.Shown.Clear();
        return page;
    }

    private const string Items = "/api/v2/catalog/items/";

    /// <summary>A server that gives these answers for titles one after the other, and has nothing for a page's rows.</summary>
    private static LoopbackApiServer Titles(params (int Status, string Json)[] answers)
    {
        var asked = 0;
        return new(request => !IsTitle(request) ? (200, "{}")
            : Interlocked.Increment(ref asked) is var count && count <= answers.Length ? answers[count - 1] : (500, "{}"));
    }

    private static bool IsTitle(LoopbackApiRequest request) =>
        request.Path.StartsWith(Items, StringComparison.Ordinal) && !request.Path[Items.Length..].Contains('/');

    private static string[] TitlesAsked(LoopbackApiServer server) =>
        server.Requests.Where(IsTitle).Select(request => request.Path[Items.Length..]).ToArray();

    [Fact]
    public async Task PlannerRefusalIsAPlayabilityConflictWithoutLeakingServerProse()
    {
        var handler = new StubHandler().Enqueue(Capabilities).Enqueue("""
            {"outcome":"adaptation_unavailable","terminal":{"reason":"no_compatible_plan","message":"private diagnostic"}}
            """);
        using var client = Create(handler);
        var decision = await client.Playback.StartAsync(Start(new("file-uhd")), new Installation());
        var failure = DebugNavigationRequest.PlaybackFailure(decision)!.Value;
        Assert.Equal("409 Conflict", failure.Status);
        Assert.Contains("not playable with the current client claims", failure.Body);
        Assert.DoesNotContain("private diagnostic", failure.Body);
        Assert.DoesNotContain("unknown", failure.Body);
        Assert.False(PlaybackMessages.ValidatePlayable(decision).IsPlayable);
        Assert.Null(DebugNavigationRequest.PlaybackFailure(new() { Outcome = "playable", SessionId = "session", PlaybackPlan = new() }));
        Assert.Null(DebugNavigationRequest.PlaybackFailure(new())); // Invalid server replies keep the generic 500.
    }
}
