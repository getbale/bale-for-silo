using System.Collections.Concurrent;
using System.Text;
using System.Text.Json;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// The debug server's `open` and `play` with an exact file, on a stand-in for a title's page. What the page itself does with them
/// is tested in native/bale-app/src/title_page/tests/told.rs.
/// </summary>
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
    public async Task AnExactPickReadsTheFilesOfNowAndSurvivesThePlayersPlan(bool pretendHdr)
    {
        using var server = Titles((200, Cached), (200, Fresh));
        using var client = GridFeedTests.SignedIn(server);
        Assert.Null((await client.Detail.GetAsync(Movie)).Files.Played("file-uhd"));
        var page = new FakePage();
        var navigation = page.Navigate(client);

        Assert.Equal(("200 OK", ""), await navigation.SelectPlaybackAsync(new(Movie, "file-uhd", 0), CancellationToken.None));

        Assert.Equal([Movie, Movie], TitlesAsked(server));
        Assert.Equal(["""pick_file {"file":"file-uhd"}"""], page.Told);
        Assert.Equal("Selection: content=movie-1 file=file-uhd\n", navigation.Selection);
        Assert.Equal(1, page.PlayFocused);
        // The page finds the title with that file where it reads its titles.
        var title = await client.Detail.GetAsync(Movie);
        Assert.NotNull(title.Files.Played("file-uhd"));
        Assert.Equal(2, TitlesAsked(server).Length);
        // Missing DV claims must not erase an explicit pick: the server may transcode. A small display doesn't either
        // (native/bale-core/src/formatting/tests/display_match.rs).
        var device = DebugHdrPlayback.Capabilities(pretendHdr, ConsoleEvidence.Default);
        Assert.Empty(device.Hdr.DolbyVisionProfiles);
        Assert.Equal("file-uhd", PlaybackStartBuilder.Build(title, new("file-uhd"), "profile", "attempt", 0, device, Identity).FileId);
    }

    [Theory]
    [InlineData("file-missing")]
    [InlineData("file-hd")]
    public async Task UnknownOrRemovedFileIs404OnlyAfterFreshReadAndNeverFallsBack(string file)
    {
        using var server = Titles((200, Cached), (200, Fresh.Replace("file-hd", "file-replaced")));
        using var client = GridFeedTests.SignedIn(server);
        await client.Detail.GetAsync(Movie);
        var page = new FakePage();

        var result = await page.Navigate(client).SelectPlaybackAsync(new(Movie, file, null), CancellationToken.None);

        Assert.Equal("404 Not Found", result.Status);
        Assert.Contains("checked fresh server detail", result.Body);
        Assert.Equal(2, TitlesAsked(server).Length);
        page.AssertUntouched();
    }

    [Fact]
    public async Task NoFileKeepsTheNormalCachedAutoPath()
    {
        using var server = Titles((200, Cached));
        using var client = GridFeedTests.SignedIn(server);
        await client.Detail.GetAsync(Movie);
        var page = new FakePage();
        var navigation = page.Navigate(client);
        Assert.Equal(("200 OK", ""), await navigation.SelectPlaybackAsync(new(Movie, null, null), CancellationToken.None));
        Assert.Single(TitlesAsked(server));
        Assert.Empty(page.Told);
        Assert.Equal("Selection: content=movie-1 file=auto\n", navigation.Selection);
        Assert.Equal(1, page.PlayFocused); // Ready for `play`.
    }

    [Fact]
    public async Task ATitleWithoutPlayIsAConflict()
    {
        using var server = Titles();
        using var client = GridFeedTests.SignedIn(server);
        var page = new FakePage { Play = null };
        var navigation = page.Navigate(client);
        Assert.Equal(("409 Conflict", "Detail has no Play\n"), await navigation.SelectPlaybackAsync(new(Movie, null, null), CancellationToken.None));
        Assert.Equal("409 Conflict", (await navigation.SelectPlaybackAsync(new(Movie, "file-hd", null), CancellationToken.None)).Status);
        Assert.Empty(TitlesAsked(server));
        page.AssertUntouched();
    }

    [Theory]
    [InlineData("loading")]
    [InlineData("not-found")]
    [InlineData("failed")]
    public async Task APageThatIsNotLoadedIsAConflict(string state)
    {
        using var server = Titles();
        using var client = GridFeedTests.SignedIn(server);
        var page = new FakePage { State = state };
        Assert.Equal(("409 Conflict", "Detail is not ready\n"),
            await page.Navigate(client).SelectPlaybackAsync(new(Movie, null, null), CancellationToken.None));
        page.AssertUntouched();
    }

    [Fact]
    public async Task AnotherContentThanThePagesIsAConflict()
    {
        using var server = Titles();
        using var client = GridFeedTests.SignedIn(server);
        var page = new FakePage();
        Assert.Equal("409 Conflict", (await page.Navigate(client).SelectPlaybackAsync(new("other", null, null), CancellationToken.None)).Status);
        page.AssertUntouched();
    }

    [Fact]
    public async Task DeletedContentReturns404FromTheAuthoritativeRead()
    {
        using var server = Titles((200, Cached), (404, "{}"));
        using var client = GridFeedTests.SignedIn(server);
        await client.Detail.GetAsync(Movie);
        var page = new FakePage();
        var result = await page.Navigate(client).SelectPlaybackAsync(new(Movie, "file-uhd", null), CancellationToken.None);
        Assert.Equal("404 Not Found", result.Status);
        Assert.Contains("target no longer exists", result.Body);
        page.AssertUntouched();
    }

    [Theory]
    [InlineData("other-content", false)]
    [InlineData("movie-1", true)]
    public async Task NeverSelectsFromAnotherContentOrAContainerResponse(string responseId, bool container)
    {
        var response = Fresh.Replace("movie-1", responseId);
        if (container) response = response.Replace("\"type\":\"movie\"", "\"type\":\"series\"");
        using var server = Titles((200, response));
        using var client = GridFeedTests.SignedIn(server);
        var page = new FakePage();
        var result = await page.Navigate(client).SelectPlaybackAsync(new(Movie, "file-uhd", null), CancellationToken.None);
        Assert.Equal("409 Conflict", result.Status);
        page.AssertUntouched();
    }

    /// <summary>Whichever of the two the route names, the page is the series' and Play's episode has the file.</summary>
    [Theory]
    [InlineData("show")]
    [InlineData("1-1")]
    public async Task SeriesAndEpisodeRoutesReadOnlyTheActualPlayEpisodeAgain(string requestedId)
    {
        using var server = Titles((200, """{"content_id":"1-1","type":"episode","series_id":"show","versions":[{"file_id":"f"}]}"""));
        using var client = GridFeedTests.SignedIn(server);
        var page = new FakePage { Content = "show", Play = "1-1" };
        Assert.Equal("200 OK", (await page.Navigate(client).SelectPlaybackAsync(new(requestedId, "f", null), CancellationToken.None)).Status);
        Assert.Equal(["1-1"], TitlesAsked(server));
    }

    [Fact]
    public async Task ThePagesLibraryIsAskedForItsFiles()
    {
        using var server = Titles((200, Fresh));
        using var client = GridFeedTests.SignedIn(server);
        var page = new FakePage();
        Assert.Equal("200 OK", (await page.Navigate(client, "7").SelectPlaybackAsync(new(Movie, "file-uhd", null), CancellationToken.None)).Status);
        Assert.Equal("7", Assert.Single(server.Requests, IsTitle).Query["library_id"]);
    }

    [Theory]
    [InlineData("left")]
    [InlineData("target")]
    [InlineData("generation")]
    [InlineData("tracks")]
    [InlineData("cancel")]
    [InlineData("flags")]
    public async Task AReadCannotApplyAfterThePageChanged(string change)
    {
        var (asked, answer) = (Signal(), Signal());
        using var server = LoopbackApiServer.Of(async _ =>
        {
            asked.TrySetResult();
            await answer.Task;
            return new(200, Fresh);
        });
        using var client = GridFeedTests.SignedIn(server);
        var page = new FakePage();
        using var cancel = new CancellationTokenSource();
        var pending = page.Navigate(client).SelectPlaybackAsync(new(Movie, "file-uhd", null), cancel.Token);
        await asked.Task.WaitAsync(Soon);
        switch (change)
        {
            // Also what a page says whose viewer has gone.
            case "left": page.HasLeft = true; break;
            case "target": page.Play = "other"; break;
            case "generation": page.State = "loading"; break;
            case "tracks": page.Picks++; break;
            case "cancel": cancel.Cancel(); break;
            // The description says nothing of the title's flags: they don't matter for what plays.
            case "flags": break;
        }
        answer.SetResult();
        if (change == "cancel") await Assert.ThrowsAnyAsync<OperationCanceledException>(() => pending);
        else Assert.Equal(change == "flags" ? "200 OK" : "409 Conflict", (await pending.WaitAsync(Soon)).Status);
        if (change != "flags") page.AssertUntouched();
    }

    [Fact]
    public async Task APageThatChangesBeforeItHasTheFileIsAConflict()
    {
        using var server = Titles((200, Fresh));
        using var client = GridFeedTests.SignedIn(server);
        var page = new FakePage { TakesFiles = false };
        var pending = page.Navigate(client).SelectPlaybackAsync(new(Movie, "file-uhd", null), CancellationToken.None);
        while (page.Told.Length == 0) await Task.Delay(1);
        Assert.False(pending.IsCompleted);
        page.HasLeft = true;
        Assert.Equal("409 Conflict", (await pending.WaitAsync(Soon)).Status);
        Assert.Equal(0, page.PlayFocused);
    }

    [Theory]
    [InlineData(0.0, """play {"start":0}""")]
    [InlineData(12.5, """play {"start":12.5}""")]
    [InlineData(null, """play {"start":null}""")]
    public async Task PlayWaitsUntilThePageHasOpenedThePlayer(double? start, string told)
    {
        using var server = Titles();
        using var client = GridFeedTests.SignedIn(server);
        var page = new FakePage { IsOpening = true };
        var opening = page.Navigate(client).OpenPlayerAsync(new(Movie, null, start), CancellationToken.None);
        Assert.Equal([told], page.Told);
        Assert.False(opening.IsCompleted);
        page.IsOpening = false;
        await opening.WaitAsync(Soon);
    }

    /// <summary>The line is the one that native/bale-app/src/title_page/tests/told.rs expects of a page.</summary>
    [Fact]
    public void APagesDescriptionIsRead()
    {
        Assert.Equal(new DebugTitleState("loaded", "show", "1-1", null, "1-1", null, false, 0, false), DebugTitleState.Read(
            "Detail: state=loaded content=show episode=1-1 library=none play=1-1 file=auto cast=false picks=0 opening=false"));
        Assert.Equal(new DebugTitleState("loaded", "film", null, "7", "film", "uhd", true, 3, true), DebugTitleState.Read(
            "Detail: state=loaded content=film episode=none library=7 play=film file=uhd cast=true picks=3 opening=true"));
        Assert.Equal(new DebugTitleState("loading"), DebugTitleState.Read(string.Empty));
    }

    private static readonly TimeSpan Soon = TimeSpan.FromSeconds(10);

    private static TaskCompletionSource Signal() => new(TaskCreationOptions.RunContinuationsAsynchronously);

    /// <summary>What a title's page says, and what it was told.</summary>
    private sealed class FakePage
    {
        private readonly ConcurrentQueue<string> _told = new();

        public string State { get; set; } = "loaded";
        public string Content { get; set; } = Movie;
        public string? Play { get; set; } = Movie;
        public int Picks { get; set; }
        public bool IsOpening { get; set; }
        public bool HasLeft { get; set; }

        /// <summary>Whether a file that it is told shows at once.</summary>
        public bool TakesFiles { get; init; } = true;

        public string[] Told => _told.ToArray();
        public int PlayFocused { get; private set; }

        private string? _file;

        public DebugTitleNavigation Navigate(SiloClient client, string? library = null) => new(client, library, Describe, Tell, () => PlayFocused++);

        public void AssertUntouched()
        {
            Assert.Empty(Told);
            Assert.Null(_file);
            Assert.Equal(0, PlayFocused);
        }

        private string Describe() => HasLeft ? string.Empty
            : $"Detail: state={State} content={Content} episode=none library=none play={Play ?? "none"} file={_file ?? "auto"}"
                + $" cast=false picks={Picks} opening={(IsOpening ? "true" : "false")}";

        private void Tell(string what, Action<Utf8JsonWriter> write)
        {
            using var bytes = new MemoryStream();
            using (var json = new Utf8JsonWriter(bytes))
            {
                json.WriteStartObject();
                write(json);
                json.WriteEndObject();
            }
            var said = Encoding.UTF8.GetString(bytes.ToArray());
            if (what == "pick_file" && TakesFiles) _file = JsonDocument.Parse(said).RootElement.GetProperty("file").GetString();
            _told.Enqueue($"{what} {said}");
        }
    }

    private const string Items = "/api/v2/catalog/items/";

    /// <summary>A server that gives these answers for titles one after the other.</summary>
    private static LoopbackApiServer Titles(params (int Status, string Json)[] answers)
    {
        var asked = 0;
        return new(_ => Interlocked.Increment(ref asked) is var count && count <= answers.Length ? answers[count - 1] : (500, "{}"));
    }

    private static bool IsTitle(LoopbackApiRequest request) => request.Path.StartsWith(Items, StringComparison.Ordinal);

    private static string[] TitlesAsked(LoopbackApiServer server) =>
        server.Requests.Where(IsTitle).Select(request => request.Path[Items.Length..]).ToArray();

    [Fact]
    public async Task PlannerRefusalIsAPlayabilityConflictWithoutLeakingServerProse()
    {
        var handler = new StubHandler().Enqueue(Capabilities).Enqueue("""
            {"outcome":"adaptation_unavailable","terminal":{"reason":"no_compatible_plan","message":"private diagnostic"}}
            """);
        using var server = new HandlerServer(handler);
        using var client = Create(server);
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
