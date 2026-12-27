using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>What tells a page that something changed while it was off the screen, and what its reads wait for.</summary>
public sealed class DetailFeedChangesTests : IDisposable
{
    private readonly TaskCompletionSource _answer = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private readonly LoopbackApiServer _server;
    private readonly SiloClient _client;
    private int _status = 204;

    /// <summary>How long a read waits for the writes before it (native/bale-core/src/title_calls/memory.rs).</summary>
    internal static readonly TimeSpan Settle = TimeSpan.FromSeconds(1.5);

    public DetailFeedChangesTests()
    {
        _server = LoopbackApiServer.Of(async _ =>
        {
            await _answer.Task;
            return new(_status, _status == 204 ? "" : """{"title":"Down"}""");
        });
        _client = GridFeedTests.SignedIn(_server);
    }

    private DetailFeed Feed => _client.Detail;

    [Theory]
    [InlineData("watchlist", 204)]
    [InlineData("favorite", 500)]
    [InlineData("watched", 204)]
    [InlineData("track", 204)]
    [InlineData("track", 500)]
    public async Task AWriteCountsWhenItStartsAndWhenItEndsAndIsWaitedFor(string what, int status)
    {
        _status = status;
        await Feed.WhenWritesSettledAsync().WaitAsync(Settle / 2);
        var before = Feed.Changes;
        var write = WriteAsync(what);
        var started = Feed.Changes;
        Assert.NotEqual(before, started);
        var settled = Feed.WhenWritesSettledAsync();
        Assert.False(settled.IsCompleted);

        _answer.SetResult();
        var failure = await Record.ExceptionAsync(() => write);
        Assert.Equal(status == 204, failure is null);
        Assert.NotEqual(started, Feed.Changes);
        await settled.WaitAsync(TimeSpan.FromSeconds(5));
        await Feed.WhenWritesSettledAsync().WaitAsync(Settle / 2);
    }

    [Fact]
    public async Task WritesThatNeverEndAreWaitedForOnce()
    {
        var writes = new[] { WriteAsync("favorite"), WriteAsync("watchlist"), WriteAsync("track") };
        var settled = Feed.WhenWritesSettledAsync();
        var early = Task.Delay(Settle * 0.9);
        var late = Task.Delay(Settle * 1.9);
        Assert.Same(early, await Task.WhenAny(settled, early));
        Assert.Same(settled, await Task.WhenAny(settled, late));
        Assert.All(writes, write => Assert.False(write.IsCompleted));
        _answer.SetResult();
        await Task.WhenAll(writes);
    }

    [Fact]
    public void TheEndOfPlaybackCounts()
    {
        var before = Feed.Changes;
        Feed.NoteChange();
        Assert.NotEqual(before, Feed.Changes);
    }

    /// <summary>A choice of track that starts while the title is read may be missing in the answer.</summary>
    [Fact]
    public async Task ATitleReadAgainHasEveryWriteUntilThen()
    {
        var reads = 0;
        var second = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = LoopbackApiServer.Of(async request =>
        {
            if (request.Method != "GET") return new(204);
            var read = Interlocked.Increment(ref reads);
            if (read == 2) await second.Task;
            return $$"""{"content_id":"film","type":"movie","title":"Read {{read}}"}""";
        });
        using var client = GridFeedTests.SignedIn(server);
        var feed = client.Detail;
        Assert.Equal("Read 1", (await feed.GetAsync("film")).Title);
        var again = feed.ReadAgainAsync("film");
        while (Volatile.Read(ref reads) < 2) await Task.Delay(1);
        await feed.SetFavoriteAsync("film", true);
        second.SetResult();
        Assert.Equal("Read 3", (await again.WaitAsync(TimeSpan.FromSeconds(5))).Title);
        Assert.Equal("Read 3", (await feed.GetAsync("film")).Title);
        Assert.Equal(3, reads);
    }

    /// <summary>One title's files can differ by the library it is opened from, so each has a place of its own; what is dropped is all of them.</summary>
    [Fact]
    public async Task ATitleIsKeptForEachLibrary()
    {
        using var server = new LoopbackApiServer(request => (200,
            $$"""{"content_id":"film","type":"movie","title":"{{request.Query.GetValueOrDefault("library_id", "all")}}","versions":[{"file_id":"1"}]}"""));
        using var client = GridFeedTests.SignedIn(server);
        var feed = client.Detail;
        for (var round = 1; round <= 2; round++)
        {
            for (var time = 0; time < 2; time++)
            {
                foreach (var library in new[] { null, "7", "8" })
                {
                    var title = await feed.GetAsync("film", library);
                    Assert.Equal((library ?? "all", library), (title.Title, title.LibraryId));
                }
            }
            Assert.Equal(3 * round, server.Requests.Length);
            feed.Forget("film");
        }
    }

    private Task WriteAsync(string what) => what switch
    {
        "watchlist" => Feed.SetWatchlistAsync("film", true),
        "favorite" => Feed.SetFavoriteAsync("film", true),
        "watched" => Feed.SetPlayedAsync("film", true),
        _ => Feed.SaveTrackPreferenceAsync(TitleTestSupport.TrackWrite("film", new Api.Models.SubtitlePreferenceUpdate())),
    };

    public void Dispose()
    {
        _answer.TrySetResult();
        _client.Dispose();
        _server.Dispose();
    }
}
