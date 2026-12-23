using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>What tells a page that something changed while it was off the screen, and what its reads wait for.</summary>
public sealed class DetailFeedChangesTests : IDisposable
{
    private readonly TaskCompletionSource _answer = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private readonly LoopbackApiServer _server;
    private readonly SiloClient _client;
    private int _status = 204;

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
        Assert.True(Feed.WhenWritesSettledAsync().IsCompletedSuccessfully);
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
        Assert.True(Feed.WhenWritesSettledAsync().IsCompletedSuccessfully);
    }

    [Fact]
    public async Task WritesThatNeverEndAreWaitedForOnce()
    {
        var writes = new[] { WriteAsync("favorite"), WriteAsync("watchlist"), WriteAsync("track") };
        var settled = Feed.WhenWritesSettledAsync();
        var early = Task.Delay(DetailFeed.TrackChoiceSettleTimeout * 0.9);
        var late = Task.Delay(DetailFeed.TrackChoiceSettleTimeout * 1.9);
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

    private Task WriteAsync(string what) => what switch
    {
        "watchlist" => Feed.SetWatchlistAsync("film", true),
        "favorite" => Feed.SetFavoriteAsync("film", true),
        "watched" => Feed.SetPlayedAsync("film", true),
        _ => Feed.SaveTrackPreferenceAsync(new("film", Subtitle: PlaybackTrackChoices.SubtitleOff())),
    };

    public void Dispose()
    {
        _answer.TrySetResult();
        _client.Dispose();
        _server.Dispose();
    }
}
