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

    private const string Pending = """{"id":"r1","media_type":"movie","tmdb_id":1,"status":"pending","outcome":"active"}""";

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
                RequestsAnswers.Refresh => (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}"""),
                "/api/v2/requests/status" => (200, RequestsAnswers.Enabled),
                "/api/v2/requests/mine" => (200, request.Target.Contains("cursor") ? $$"""{"items":[{{Pending}}],"page":{"has_more":false} }"""
                    : """{"items":[],"page":{"has_more":true,"next_cursor":"2"}}"""),
                "/api/v2/requests/discover" => (200, """{"items":[]}"""),
                "/api/v2/requests/detail/movie/2" => (200, """{"media_type":"movie","tmdb_id":2,"title":"T","request":{"requestable":true}}"""),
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
        await LeaveAsync(server, 2, token => Assert.ThrowsAnyAsync<OperationCanceledException>(() => server.Feed.LoadAsync(token)));
        await LeaveAsync(server, 1, token => Assert.ThrowsAnyAsync<OperationCanceledException>(() => server.Feed.LoadDetailAsync("movie", 2, true, token)));
        await LeaveAsync(server, 1, token => Assert.ThrowsAnyAsync<OperationCanceledException>(() => server.Feed.RefreshCapabilityAsync(token)));
        Func<Task> next = () =>
        {
            server.Feed.Reset();
            return server.Feed.RefreshCapabilityAsync();
        };
        await LeaveAsync(server, 2, _ => Assert.ThrowsAnyAsync<OperationCanceledException>(() => server.Feed.LoadAsync()), next);
        await LeaveAsync(server, 1, _ => Assert.ThrowsAnyAsync<OperationCanceledException>(() => server.Feed.LoadDetailAsync("movie", 2, true)), next);
    }

    /// <summary>A press whose page is left may have reached the server: it says so, holds the button, and isn't sent again.</summary>
    [Fact]
    public async Task APressIsNotSentAgainAfterItsPage()
    {
        if (!OperatingSystem.IsLinux()) return;
        using var server = new HangingServer();
        await server.Feed.RefreshCapabilityAsync();
        using var title = await server.Feed.LoadDetailAsync("movie", 2);
        using var rows = await server.Feed.LoadAsync();
        var press = title.NewRequest()!;
        // Answered with 401, which would renew the login and send it again.
        await LeaveAsync(server, 1, async token => Assert.Equal(new(false, RequestPresentation.UnconfirmedSubmit, true), await server.Feed.CreateAsync(press, token)));
        Assert.Null(title.NewRequest());
        await LeaveAsync(server, 1, async token => Assert.Equal(new(false, RequestPresentation.UnconfirmedCancel, true), await server.Feed.CancelAsync("r1", token)));
        Assert.Null(rows.Card(0, 0)!.Offer);
        Assert.Equal(["/api/v2/requests", "/api/v2/requests/r1/cancel"], server.Requests.Where(request => request.Method != "GET").Select(request => request.Path));
    }
}
