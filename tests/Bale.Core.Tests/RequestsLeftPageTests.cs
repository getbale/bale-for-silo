using Bale.Core.Requests;

namespace Bale.Core.Tests;

[CollectionDefinition(nameof(RequestsLeftPageTests), DisableParallelization = true)]
public sealed class RequestsLeftPageCollection;

/// <summary>
/// A page of Requests that is left while the server hangs: the viewer waits for nothing, no thread stays once the server
/// answers, and that answer makes Rust send nothing more. Alone in the process, for the count of its threads.
/// </summary>
[Collection(nameof(RequestsLeftPageTests))]
public sealed class RequestsLeftPageTests
{
    private static readonly TimeSpan Limit = TimeSpan.FromSeconds(20);

    /// <summary>A server that hangs when it is told to, and whose every answer would let the call go on to another request.</summary>
    private sealed class HangingServer : IDisposable
    {
        private readonly LoopbackApiServer _loopback;
        private TaskCompletionSource _answers = new();

        public HangingServer()
        {
            _answers.SetResult();
            _loopback = new(request => request.Path switch
            {
                "/api/v2/auth/refresh" => (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}"""),
                "/api/v2/requests/status" => (200, """{"requests_enabled":true,"allowed":true,"state":"available"}"""),
                _ => (401, "{}"),
            }) { Wait = _ => _answers.Task };
            Client = GridFeedTests.SignedIn(_loopback);
        }

        public SiloClient Client { get; }
        public RequestsFeed Feed => Client.Requests;
        public LoopbackApiRequest[] Requests => _loopback.Requests;

        public void Hang() => _answers = new(TaskCreationOptions.RunContinuationsAsynchronously);
        public void Answer() => _answers.SetResult();

        public void Dispose()
        {
            Client.Dispose();
            _loopback.Dispose();
        }
    }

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

    /// <summary>Leaves during a call that has sent <paramref name="requests"/>, and lets the server answer them only then.</summary>
    /// <param name="next">Another viewer comes, whose first call this is: the old call ends without a word from its page.</param>
    private static async Task LeaveAsync(HangingServer server, int requests, Func<CancellationToken, Task> call, Func<Task>? next = null)
    {
        // Of the tests before this one.
        await UntilAsync(() => CallThreads() == 0, "Other calls still run.");
        server.Hang();
        var before = server.Requests.Length;
        using var left = new CancellationTokenSource();
        var running = call(left.Token);
        await UntilAsync(() => server.Requests.Length == before + requests, "The server wasn't asked.");
        Assert.True(CallThreads() > 0);
        if (next is null)
        {
            left.Cancel();
            // The page doesn't wait for the server.
            await running.WaitAsync(Limit);
            server.Answer();
        }
        else
        {
            var first = next();
            requests++;
            await UntilAsync(() => server.Requests.Length == before + requests, "The next viewer's call wasn't sent.");
            server.Answer();
            await Task.WhenAll(running, first).WaitAsync(Limit);
        }
        await UntilAsync(() => CallThreads() == 0, "A thread stayed.");
        Assert.Equal(before + requests, server.Requests.Length);
    }

    [Fact]
    public async Task AReadEndsWithItsPage()
    {
        if (!OperatingSystem.IsLinux()) return;
        using var server = new HangingServer();
        await LeaveAsync(server, 1, token => Assert.ThrowsAnyAsync<OperationCanceledException>(() => server.Feed.RefreshCapabilityAsync(token)));
        Func<Task> next = () =>
        {
            server.Feed.Reset();
            return server.Feed.RefreshCapabilityAsync();
        };
        await LeaveAsync(server, 1, _ => Assert.ThrowsAnyAsync<OperationCanceledException>(() => server.Feed.RefreshCapabilityAsync()), next);
    }
}
