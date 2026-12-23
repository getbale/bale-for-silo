using Bale.Core.Detail;

namespace Bale.Core.Tests;

public class DetailWritesTests
{
    [Fact]
    public async Task AChangeShowsBeforeTheServerAnswersAndStays()
    {
        var writes = new DetailWrites();
        var answer = new TaskCompletionSource();
        var steps = new List<string>();
        var write = writes.RunAsync(() => steps.Add("shown"), () => answer.Task, _ => steps.Add("undone"));
        Assert.Equal(new[] { "shown" }, steps);
        Assert.True(writes.Running);
        answer.SetResult();
        Assert.True(await write);
        Assert.Equal(new[] { "shown" }, steps);
        Assert.False(writes.Running);
    }

    [Fact]
    public async Task ARefusedChangeGoesBackAndTheNextWriteRuns()
    {
        var writes = new DetailWrites();
        var on = false;
        Exception? told = null;
        var refused = new InvalidOperationException("refused");
        Assert.False(await writes.RunAsync(() => on = true, () => Task.FromException(refused), ex => { on = false; told = ex; }));
        Assert.False(on);
        Assert.Same(refused, told);
        // A write that fails before it is sent counts the same.
        Assert.False(await writes.RunAsync(() => on = true, () => throw refused, _ => on = false));
        Assert.False(on);
        Assert.True(await writes.RunAsync(() => on = true, () => Task.CompletedTask, _ => on = false));
        Assert.True(on);
    }

    [Fact]
    public async Task OneWriteRunsAtATime()
    {
        var writes = new DetailWrites();
        var answer = new TaskCompletionSource();
        var first = writes.RunAsync(() => { }, () => answer.Task, _ => { });
        var sent = false;
        Assert.False(await writes.RunAsync(() => sent = true, () => Task.CompletedTask, _ => sent = true));
        Assert.False(sent);
        answer.SetResult();
        Assert.True(await first);
        Assert.True(await writes.RunAsync(() => { }, () => Task.CompletedTask, _ => { }));
    }

    [Fact]
    public async Task AReadFromBeforeAWatchedWriteIsMadeAgain()
    {
        var writes = new DetailWrites();
        var answers = new Queue<TaskCompletionSource<string>>([new(), new()]);
        var (old, fresh) = (answers.First(), answers.Last());
        var read = writes.ReadAsync(() => answers.Dequeue().Task);
        var first = writes.WatchedLanded();
        Assert.True(writes.IsLatest(first));
        old.SetResult("unwatched");
        Assert.False(read.IsCompleted);
        fresh.SetResult("watched");
        Assert.Equal("watched", await read);
        // Nothing landed since: one read is enough.
        Assert.Equal("watched", await writes.ReadAsync(() => fresh.Task));

        // The first write's own re-read is old once a second one landed.
        Assert.True(writes.IsLatest(writes.WatchedLanded()));
        Assert.False(writes.IsLatest(first));
    }
}
