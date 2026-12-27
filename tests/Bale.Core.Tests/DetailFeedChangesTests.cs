using System.Diagnostics;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>
/// The C# side of what a start of the player waits for, and of what is kept of a title. What counts as a change, and what a page's
/// reads wait for, is tested in native/bale-core/src/title_calls/memory/tests.rs.
/// </summary>
public sealed class DetailFeedChangesTests
{
    /// <summary>How long a read waits for the writes before it (native/bale-core/src/title_calls/memory.rs).</summary>
    internal static readonly TimeSpan Settle = TimeSpan.FromSeconds(1.5);

    /// <summary>Whether it is saved or refused, the player's start waits for its end and no longer.</summary>
    [Theory]
    [InlineData(204)]
    [InlineData(500)]
    public async Task AStartWaitsForATrackChoiceOnItsWay(int status)
    {
        var answer = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = AnswersAfter(answer.Task, status);
        using var client = GridFeedTests.SignedIn(server);
        var feed = client.Detail;
        await feed.WhenTrackChoicesSavedAsync().WaitAsync(Settle / 2);
        var write = SaveTrackAsync(feed);
        var settled = feed.WhenTrackChoicesSavedAsync();
        Assert.False(settled.IsCompleted);

        answer.SetResult();
        var failure = await Record.ExceptionAsync(() => write);
        Assert.Equal(status == 204, failure is null);
        await settled.WaitAsync(TimeSpan.FromSeconds(5));
        await feed.WhenTrackChoicesSavedAsync().WaitAsync(Settle / 2);
    }

    [Fact]
    public async Task ChoicesThatNeverEndAreWaitedForOnce()
    {
        var answer = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = AnswersAfter(answer.Task, 204);
        using var client = GridFeedTests.SignedIn(server);
        var writes = new[] { SaveTrackAsync(client.Detail), SaveTrackAsync(client.Detail) };
        // Measured from before the call: a busy computer can hold this thread up before it starts a timer to race against.
        var clock = Stopwatch.StartNew();
        await client.Detail.WhenTrackChoicesSavedAsync().WaitAsync(Settle * 1.9);
        Assert.True(clock.Elapsed > Settle * 0.9, $"waited only {clock.Elapsed}");
        Assert.All(writes, write => Assert.False(write.IsCompleted));
        answer.SetResult();
        await Task.WhenAll(writes);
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

    private static LoopbackApiServer AnswersAfter(Task ready, int status) => LoopbackApiServer.Of(async _ =>
    {
        await ready;
        return new(status, status == 204 ? "" : """{"title":"Down"}""");
    });

    private static Task SaveTrackAsync(DetailFeed feed) =>
        feed.SaveTrackPreferenceAsync(TitleTestSupport.TrackWrite("film", new Api.Models.SubtitlePreferenceUpdate()));
}
