namespace Bale.Core.Tests;

[CollectionDefinition(nameof(LeftCallTests), DisableParallelization = true)]
public sealed class LeftCallCollection;

/// <summary>
/// A call that is left while the server hangs: the viewer waits for nothing, no thread stays once the server answers, and
/// that answer makes Rust send nothing more. Alone in the process, for the count of its threads.
/// </summary>
[Collection(nameof(LeftCallTests))]
public sealed class LeftCallTests
{
    private static readonly TimeSpan Limit = TimeSpan.FromSeconds(20);

    /// <summary>Rust's threads that make a call: `bale-api`, one each.</summary>
    private static int CallThreads() => Directory.GetDirectories("/proc/self/task").Count(thread =>
    {
        try { return File.ReadAllText(thread + "/comm").StartsWith("bale-api", StringComparison.Ordinal); }
        catch (IOException) { return false; }
    });

    private static async Task UntilAsync(Func<bool> isSo, string what)
    {
        for (var end = DateTime.UtcNow + Limit; !isSo(); await Task.Delay(5))
            Assert.True(DateTime.UtcNow < end, what);
    }

    [Fact]
    public async Task AReadEndsWithWhoAsked()
    {
        if (!OperatingSystem.IsLinux()) return;
        var answers = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        // The login is refused: without having been left, the call would renew it and ask again.
        using var server = new LoopbackApiServer(request => request.Path == "/api/v2/auth/refresh"
            ? (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""")
            : (401, "{}")) { Wait = _ => answers.Task };
        using var client = GridFeedTests.SignedIn(server);
        // Of the tests before this one.
        await UntilAsync(() => CallThreads() == 0, "Other calls still run.");
        using var left = new CancellationTokenSource();
        var running = Assert.ThrowsAnyAsync<OperationCanceledException>(() => client.Browse.LoadLibraryTabsAsync(left.Token));
        await UntilAsync(() => server.Requests.Length == 1, "The server wasn't asked.");
        Assert.True(CallThreads() > 0);
        left.Cancel();
        // Nobody waits for the server.
        await running.WaitAsync(Limit);
        answers.SetResult();
        await UntilAsync(() => CallThreads() == 0, "A thread stayed.");
        Assert.Single(server.Requests);
    }
}
