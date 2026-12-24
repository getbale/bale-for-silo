namespace Bale.Core.Tests;

/// <summary>
/// Which file and tracks Play starts, and what a title's page says about them (native/bale-core/src/title_choice.rs and
/// title_page/picks.rs), against the C# rules they were ported from, on random walks: after every pick, answer, return and
/// change of the viewer's settings the page says the same, offers the same rows, saves the same and starts the same.
/// </summary>
public sealed class TitleChoiceDifferentialTests
{
    private const int Walks = 600;
    private const int Steps = 30;
    private const int Threads = 4;

    [Fact]
    public async Task EveryStepOfAWalkIsTheSame()
    {
        // Threads of their own: a walk waits for the answers of its server.
        var walkers = Enumerable.Range(0, Threads).Select(first => Task.Factory.StartNew(() => Walk(first), CancellationToken.None,
            TaskCreationOptions.LongRunning, TaskScheduler.Default));
        var seen = (await Task.WhenAll(walkers)).SelectMany(counts => counts).ToLookup(count => count.Key, count => count.Value);

        // Each kind of step, and what makes a rule matter, came often enough.
        var rare = TitlePageWalk.Counts.Kinds.Where(kind => seen[kind].Sum() < 100).Select(kind => $"{kind} {seen[kind].Sum()}");
        Assert.Empty(rare);
    }

    private static TitlePageWalk.Counts Walk(int first)
    {
        var seen = new TitlePageWalk.Counts();
        using var server = new TitleWalkServer();
        for (var seed = first; seed < Walks; seed += Threads)
        {
            using var walk = new TitlePageWalk(seed, server, seen);
            try
            {
                walk.Go(Steps);
            }
            catch (Exception ex)
            {
                Assert.Fail($"walk {seed}:\n  {walk.Path}\n{ex}");
            }
        }
        return seen;
    }
}
