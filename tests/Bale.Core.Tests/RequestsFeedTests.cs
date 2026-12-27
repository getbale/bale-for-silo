using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Requests;

namespace Bale.Core.Tests;

/// <summary>Whether the viewer has requests, on a server under a path of its host. What the pages do is tested in Rust.</summary>
public class RequestsFeedTests
{
    private const string Status = "/silo/api/v2/requests/status";

    private const string Enabled = """{"requests_enabled":true,"allowed":true,"state":"available","follow_supported":true}""";

    /// <summary>A Silo server that has no requests until a test says what an address answers.</summary>
    private sealed class Server : IDisposable
    {
        private readonly LoopbackApiServer _loopback;
        private readonly Dictionary<string, Queue<(int, string)>> _answers = new();

        public Server(string status = Enabled)
        {
            Answers(Status, (200, status));
            _loopback = new(Answer);
            Client = new SiloClient(new Uri(_loopback.Uri, "silo/"), new ClientIdentity("device", "TV", "xbox", "Bale"));
            Client.SignIn(new TokenPair { AccessToken = "token", RefreshToken = "refresh", ExpiresIn = 3600 }, "me", "proof");
        }

        public SiloClient Client { get; }
        public RequestsFeed Feed => Client.Requests;

        /// <summary>What an address answers from now on, one after the other; the last one stays.</summary>
        public void Answers(string path, params (int Status, string Json)[] answers)
        {
            lock (_answers) _answers[path] = new(answers);
        }

        private (int, string)? Answer(LoopbackApiRequest request)
        {
            lock (_answers)
            {
                if (!_answers.TryGetValue(request.Path, out var answers)) return (500, """{"title":"Not expected"}""");
                return answers.Count > 1 ? answers.Dequeue() : answers.Peek();
            }
        }

        public void Dispose()
        {
            Client.Dispose();
            _loopback.Dispose();
        }
    }

    [Fact]
    public async Task StartsHiddenPreservesCapabilityOnFailureAndResetsPerProfile()
    {
        using var server = new Server();
        server.Answers(Status, (200, Enabled), (403, """{"detail":"No"}"""), (200, """{"requests_enabled":true,"state":"available"}"""));
        var feed = server.Feed;
        Assert.False(feed.Capability.Enabled);
        Assert.False(feed.Capability.Resolved);
        Assert.Null(feed.LastProbeError);
        Assert.Null(feed.LastProbeSummary);
        var capability = await feed.RefreshCapabilityAsync();
        Assert.True(capability.Enabled);
        Assert.Null(feed.LastProbeError);
        Assert.Equal("requests_enabled=true, allowed=true, state=available, follow_supported=true, remove_failed_supported=null", feed.LastProbeSummary);
        Assert.Equal(capability, await feed.RefreshCapabilityAsync());
        var error = Assert.IsType<Problem>(feed.LastProbeError);
        Assert.Equal(403, error.ResponseStatusCode);
        Assert.Equal("No", error.Detail);
        Assert.Null(feed.LastProbeSummary);
        feed.Reset();
        Assert.False(feed.Capability.Enabled);
        Assert.False(feed.Capability.FollowSupported);
        Assert.Null(feed.LastProbeError);
        Assert.Null(feed.LastProbeSummary);
        Assert.False((await feed.RefreshCapabilityAsync()).Enabled);
        Assert.True(feed.Capability.Resolved);
        Assert.Null(feed.LastProbeError);
        Assert.Equal("requests_enabled=true, allowed=null, state=available, follow_supported=null, remove_failed_supported=null", feed.LastProbeSummary);
    }

    [Fact]
    public async Task CapturesInitialProbeFailureAndClearsItAfterSuccess()
    {
        using var server = new Server();
        server.Answers(Status, (403, """{"detail":"No"}"""), (200, Enabled));
        var feed = server.Feed;
        Assert.Equal(new RequestsCapability(Resolved: true), await feed.RefreshCapabilityAsync());
        Assert.IsType<Problem>(feed.LastProbeError);
        Assert.Null(feed.LastProbeSummary);
        Assert.True((await feed.RefreshCapabilityAsync()).Enabled);
        Assert.Null(feed.LastProbeError);
        Assert.Equal("requests_enabled=true, allowed=true, state=available, follow_supported=true, remove_failed_supported=null", feed.LastProbeSummary);
    }
}
