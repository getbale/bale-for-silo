using System.Net.Http;
using System.Net.Sockets;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;
using TokenPair = Bale.Core.Auth.TokenPair;

namespace Bale.Core.Tests;

/// <summary>The Silo API calls that run in Rust, seen from C#: the login they carry, its renewal and their failures.</summary>
public class BaleCoreApiTests
{
    private const string Refresh = "/api/v2/auth/refresh";
    private const string Contract = """{"api_version":1,"manifest_revision":17,"supports_batched_effective":true}""";
    private const string Values = """{"items":[{"key":"ui.title_art","value":false},{"key":"catalog.hide_unwatched_episode_images","value":true}]}""";

    private static readonly ClientIdentity Identity = new("device", "Test Xbox", "xbox", "Bale");

    private static SiloClient SignedIn(LoopbackApiServer server) => SignedIn(server.Uri);

    private static SiloClient SignedIn(Uri server)
    {
        var client = new SiloClient(server, Identity);
        client.SignIn(new TokenPair { AccessToken = "old", RefreshToken = "refresh", ExpiresIn = 3600 }, "profile", "proof");
        return client;
    }

    private static Task<ArtworkSettings> ArtworkAsync(SiloClient client, CancellationToken cancellationToken = default, ProfileRequestOption? profile = null) =>
        ArtworkAsync(client.Settings.Native!, cancellationToken, profile);

    private static Task<ArtworkSettings> ArtworkAsync(BaleCoreApi api, CancellationToken cancellationToken = default, ProfileRequestOption? profile = null) =>
        api.CallAsync("settings.artwork", BaleCoreApiJson.Default.ArtworkSettings, cancellationToken, profile: profile);

    private static (int, string) Answer(LoopbackApiRequest request) =>
        (200, request.Path.EndsWith("/capabilities", StringComparison.Ordinal) ? Contract : Values);

    [Fact]
    public async Task ACallCarriesTheHeadersOfEveryOtherRequest()
    {
        using var server = new LoopbackApiServer(request => Answer(request));
        using var client = SignedIn(server);
        Assert.Equal(new ArtworkSettings(false, "hide_unwatched"), await ArtworkAsync(client));
        var expected = await client.CaptureRequestHeadersAsync(server.Uri, default);
        Assert.Contains(expected, header => header.Key == "X-Profile-Token");
        Assert.All(server.Requests, request =>
        {
            Assert.All(expected, header => Assert.Equal(header.Value, request.Headers.GetValueOrDefault(header.Key)));
            Assert.Equal("application/json", request.Headers["Accept"]);
        });
        var called = server.Requests.Length;
        using var today = new SiloConnection(server.Uri, Identity, _ => Task.FromResult<RequestCredentials?>(new("old", "profile", "proof")));
        await today.Api.Api.V2.Home.Sections.GetAsync();
        var generated = Assert.Single(server.Requests.Skip(called)).Headers;
        Assert.Equal(expected.Select(header => header.Key.ToLowerInvariant()).Order(),
            generated.Keys.Select(name => name.ToLowerInvariant()).Except(new[] { "accept", "accept-encoding", "host" }).Order());
        Assert.All(expected, header => Assert.Equal(header.Value, generated[header.Key]));
    }

    [Fact]
    public async Task ACallCanBeFromItsViewerOrFromTheHousehold()
    {
        using var server = new LoopbackApiServer(request => Answer(request));
        using var client = SignedIn(server);
        foreach (var (option, id, proof) in new (ProfileRequestOption Option, string? Id, string? Proof)[]
        {
            (client.CaptureProfileScope("profile")!, "profile", "proof"),
            (ProfileRequestOption.AccountKeepingProof(), null, "proof"),
        })
        {
            var before = server.Requests.Length;
            await ArtworkAsync(client, profile: option);
            // Only the first call asks for the settings' contract too.
            var asked = server.Requests[before..];
            Assert.Equal(before == 0 ? 2 : 1, asked.Length);
            Assert.All(asked, request => Assert.Equal(("old", id, proof),
                (request.Bearer, request.Headers.GetValueOrDefault("X-Profile-Id"), request.Headers.GetValueOrDefault("X-Profile-Token"))));
        }
        Assert.Equal(("profile", "proof"), (client.ProfileId, client.ProfileToken));
    }

    [Fact]
    public async Task ACallWhoseAccountIsGoneIsNotSent()
    {
        using var server = new LoopbackApiServer(request => Answer(request));
        using var client = SignedIn(server);
        var gone = client.CaptureProfileScope("profile");
        client.UseProfile("other");
        await Assert.ThrowsAsync<OperationCanceledException>(() => ArtworkAsync(client, profile: gone));
        Assert.Empty(server.Requests);

        // A login that is about to expire is renewed first: the account may go meanwhile.
        SiloClient? expiring = null;
        using var renewing = new LoopbackApiServer(_ =>
        {
            expiring!.UseProfile("other");
            return (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""");
        });
        using var _ = expiring = SignedIn(renewing);
        expiring.RestoreSession("refresh", "old", DateTimeOffset.UtcNow, "profile");
        await Assert.ThrowsAsync<OperationCanceledException>(() => ArtworkAsync(expiring, profile: expiring.CaptureProfileScope("profile")));
        Assert.Equal(Refresh, Assert.Single(renewing.Requests).Path);
        Assert.Equal("new", expiring.AccessToken);
    }

    [Fact]
    public async Task ARejectedLoginIsRenewedOnceAndTheCallStartedAgain()
    {
        using var server = new LoopbackApiServer(request => request.Path == Refresh
            ? (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""")
            : request.Bearer == "new" ? Answer(request) : (401, "{}"));
        using var client = SignedIn(server);
        Assert.Equal(new ArtworkSettings(false, "hide_unwatched"), await ArtworkAsync(client));
        Assert.Equal(("new", "next"), (client.AccessToken, client.RefreshToken));
        Assert.Equal(new[] { "old", null, "new", "new" }, server.Requests.Select(request => request.Bearer));
    }

    [Fact]
    public async Task ACallWhoseAccountGoesWhileItsLoginIsRenewedIsNotSentAgain()
    {
        SiloClient? client = null;
        using var server = new LoopbackApiServer(request =>
        {
            if (request.Path != Refresh) return (401, "{}");
            client!.UseProfile("other");
            return (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""");
        });
        using var _ = client = SignedIn(server);
        await Assert.ThrowsAsync<OperationCanceledException>(() => ArtworkAsync(client, profile: client.CaptureProfileScope("profile")));
        // The renewed login stays: it is not this call's alone.
        Assert.Equal("new", client.AccessToken);
        Assert.DoesNotContain(server.Requests, request => request.Bearer == "new");
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task WhoSignsOutWhileTheLoginIsRenewedGetsThe401(bool asAccount)
    {
        SiloClient? client = null;
        using var server = new LoopbackApiServer(request =>
        {
            if (request.Path != Refresh) return (401, """{"title":"Unauthorized"}""");
            client!.ForgetSession();
            return (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""");
        });
        using (client = SignedIn(server))
        {
            client.SessionExpired += (_, _) => Assert.Fail("Signing out is no expiry.");
            var option = asAccount ? client.CaptureProfileScope("profile") : null;
            var problem = await Assert.ThrowsAsync<Problem>(() => ArtworkAsync(client, profile: option));
            Assert.Equal((401, "Unauthorized"), (problem.ResponseStatusCode, problem.Title));
            Assert.False(client.IsSignedIn);
            Assert.Equal(Refresh, server.Requests[^1].Path);
        }
    }

    [Fact]
    public async Task WithoutALoginA401IsAnAnswer()
    {
        using var server = new LoopbackApiServer(_ => (401, """{"title":"Unauthorized"}"""));
        var headers = SiloRequestHeaders.All(new ClientIdentity("device", "Test Xbox", "xbox", "Bale"));
        using var device = new BaleCoreApi(ServerAddress.ToBaseUrl(server.Uri), headers);
        Assert.Equal("Unauthorized", (await Assert.ThrowsAsync<Problem>(() => ArtworkAsync(device))).Title);
        Assert.All(server.Requests, request =>
        {
            Assert.Equal("device", request.Headers["X-Silo-Device-Id"]);
            Assert.False(request.Headers.ContainsKey("Authorization"));
        });
        var asked = server.Requests.Length;
        using var nobody = new BaleCoreApi(ServerAddress.ToBaseUrl(server.Uri), Array.Empty<KeyValuePair<string, string>>());
        await Assert.ThrowsAsync<Problem>(() => ArtworkAsync(nobody));
        Assert.All(server.Requests.Skip(asked), request =>
            Assert.Equal(new[] { "accept", "accept-encoding", "host", "user-agent" }, request.Headers.Keys.Select(name => name.ToLowerInvariant()).Order()));
    }

    [Fact]
    public async Task ASecond401IsAnErrorAndNotALoop()
    {
        using var server = new LoopbackApiServer(request => request.Path == Refresh
            ? (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""")
            : (401, """{"title":"Unauthorized","detail":"Not you"}"""));
        using var client = SignedIn(server);
        var problem = await Assert.ThrowsAsync<Problem>(() => ArtworkAsync(client));
        Assert.Equal((401, "Unauthorized", "Not you"), (problem.ResponseStatusCode, problem.Title, problem.Detail));
        Assert.Equal(3, server.Requests.Length);
        Assert.True(client.IsSignedIn);
    }

    [Fact]
    public async Task ARejectedRenewalEndsTheSession()
    {
        using var server = new LoopbackApiServer(_ => (401, "{}"));
        using var client = SignedIn(server);
        var error = await Assert.ThrowsAnyAsync<ApiException>(() => ArtworkAsync(client));
        Assert.Equal(401, error.ResponseStatusCode);
        Assert.False(client.IsSignedIn);
        Assert.Equal(2, server.Requests.Length);
    }

    /// <summary>The server sends the call on, and where it ends up the login is rejected.</summary>
    [Fact]
    public async Task ARejectionAfterARedirectStartsTheCallAgainWithTheRenewedLogin()
    {
        using var server = LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(
            request.Path == Refresh ? """{"access_token":"new","refresh_token":"next","expires_in":3600}"""
                : request.Path != "/moved" ? new LoopbackApiAnswer(303) { Headers = [("Location", "/moved")] }
                : request.Bearer == "new" ? """{"id":"u1"}""" : new LoopbackApiAnswer(401, "{}")));
        using var client = SignedIn(server);
        Assert.Equal("u1", (await client.GetAccountAsync())!.Id);
        Assert.Equal(["/api/v2/account/me old", "/moved old", Refresh + " ", "/api/v2/account/me new", "/moved new"],
            server.Requests.Select(request => $"{request.Path} {request.Bearer}"));
    }

    [Fact]
    public async Task AnotherServersRejectionNeitherRenewsTheLoginNorLearnsIt()
    {
        using var other = new LoopbackApiServer(_ => (401, """{"title":"Elsewhere"}"""));
        using var server = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(
            new(307) { Headers = [("Location", other.Uri + "login?token=t")] }));
        using var client = SignedIn(server);
        var problem = await Assert.ThrowsAsync<Problem>(() => client.GetAccountAsync());
        Assert.Equal((401, "Elsewhere"), (problem.ResponseStatusCode, problem.Title));
        Assert.Equal(("old", "refresh"), (client.AccessToken, client.RefreshToken));
        Assert.Single(server.Requests);
        var away = Assert.Single(other.Requests);
        Assert.Equal("/login?token=t", away.Target);
        Assert.Equal(new[] { "accept", "accept-encoding", "host", "user-agent" }, away.Headers.Keys.Select(name => name.ToLowerInvariant()).Order());
    }

    [Fact]
    public async Task ACallThatIsCancelledAlreadyAsksNothing()
    {
        using var server = new LoopbackApiServer(request => Answer(request));
        using var client = SignedIn(server);
        using var cancel = new CancellationTokenSource();
        cancel.Cancel();
        var error = await Assert.ThrowsAnyAsync<OperationCanceledException>(() => ArtworkAsync(client, cancel.Token));
        Assert.Equal(cancel.Token, error.CancellationToken);
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task ACancelledCallReturnsAtOnce()
    {
        using var server = new LoopbackApiServer(_ => null);
        using var client = SignedIn(server);
        using var cancel = new CancellationTokenSource(TimeSpan.FromMilliseconds(200));
        var error = await Assert.ThrowsAnyAsync<OperationCanceledException>(() => ArtworkAsync(client, cancel.Token));
        Assert.Equal(cancel.Token, error.CancellationToken);
    }

    [Fact]
    public async Task DisposingTheClientEndsItsCalls()
    {
        var asked = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = new LoopbackApiServer(_ =>
        {
            asked.TrySetResult();
            return null;
        });
        var client = SignedIn(server);
        var call = ArtworkAsync(client);
        await asked.Task.WaitAsync(TimeSpan.FromSeconds(10));
        client.Dispose();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => call.WaitAsync(TimeSpan.FromSeconds(10)));
        await Assert.ThrowsAsync<ObjectDisposedException>(() => ArtworkAsync(client));
    }

    [Fact]
    public async Task AnUnknownCallIsBalesOwnMistake()
    {
        using var server = new LoopbackApiServer(request => Answer(request));
        using var client = SignedIn(server);
        var error = await Assert.ThrowsAsync<BaleCoreException>(() =>
            client.Settings.Native!.CallAsync("nope", BaleCoreApiJson.Default.ArtworkSettings));
        Assert.Equal("unknown call nope", error.Message);
        Assert.Empty(server.Requests);
    }

    /// <summary>A server that gives no answer, or half of one, against what .NET's own network code says about it.</summary>
    [Theory]
    [InlineData("nobody listens", HttpRequestError.ConnectionError, SocketError.ConnectionRefused)]
    [InlineData("no such host", HttpRequestError.NameResolutionError, SocketError.HostNotFound)]
    [InlineData("no answer", HttpRequestError.ResponseEnded, null)]
    [InlineData("half an answer", HttpRequestError.ResponseEnded, null)]
    public async Task AMissingAnswerIsTheFailureThatDotNetHasForIt(string what, HttpRequestError expected, SocketError? socket)
    {
        using var nobody = new LoopbackRefusingPort();
        using var server = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(
            what == "no answer" ? LoopbackApiAnswer.Lost : new(200, """{"id":"u1"}""") { CutAt = 4 }));
        var address = what switch
        {
            "nobody listens" => nobody.Uri,
            "no such host" => new Uri("http://bale-test.invalid/"),
            _ => server.Uri,
        };
        using var http = new HttpClient(new SocketsHttpHandler { UseProxy = false });
        using var client = SignedIn(address);
        foreach (var ask in new Func<Task>[] { () => http.GetAsync(address), () => client.GetAccountAsync() })
        {
            var error = await Assert.ThrowsAsync<HttpRequestException>(ask);
            // .NET finds out about half an answer while it reads it.
            Assert.Equal(expected, error.InnerException is HttpIOException body ? body.HttpRequestError : error.HttpRequestError);
            Assert.Equal(socket, (error.InnerException as SocketException)?.SocketErrorCode);
        }
    }

    /// <summary>Every value of http_request.rs's <c>Failure</c>, and one it doesn't have.</summary>
    [Theory]
    [InlineData(0, HttpRequestError.Unknown, null)]
    [InlineData(2, HttpRequestError.ConnectionError, SocketError.TimedOut)]
    [InlineData(3, HttpRequestError.Unknown, null)]
    [InlineData(4, HttpRequestError.NameResolutionError, SocketError.HostNotFound)]
    [InlineData(5, HttpRequestError.ConnectionError, SocketError.ConnectionRefused)]
    [InlineData(6, HttpRequestError.ConnectionError, SocketError.NetworkUnreachable)]
    [InlineData(7, HttpRequestError.SecureConnectionError, null)]
    [InlineData(8, HttpRequestError.ResponseEnded, null)]
    [InlineData(9, HttpRequestError.ConfigurationLimitExceeded, null)]
    [InlineData(10, HttpRequestError.Unknown, null)]
    public void ANetworksFailureKeepsItsMeaning(int failure, HttpRequestError expected, SocketError? socket)
    {
        var error = Assert.IsType<HttpRequestException>(BaleCoreApi.Exception(new("no_answer", Failure: (uint)failure), default));
        Assert.Equal((expected, "The HTTP exchange failed."), (error.HttpRequestError, error.Message));
        Assert.Equal(socket, (error.InnerException as SocketException)?.SocketErrorCode);
        Assert.Equal(failure == 3, error.InnerException is TimeoutException);
        Assert.Null(error.StatusCode);
    }

    [Fact]
    public void FailuresAreTheGeneratedClientsExceptions()
    {
        static Exception Of(BaleCoreApiFailure failure) => BaleCoreApi.Exception(failure, default);

        var problem = Assert.IsType<Problem>(Of(new("refused", Status: 404, LoginRejected: false, Type: "x/not_found", Title: "Not found")));
        Assert.Equal((404, 404L, "x/not_found", "Not found", null),
            (problem.ResponseStatusCode, problem.Status, problem.Type, problem.Title, problem.Detail));
        // A proxy's own page says nothing Bale could show.
        var bare = Assert.IsType<ApiException>(Of(new("refused", Status: 502, LoginRejected: false)));
        Assert.Equal(502, bare.ResponseStatusCode);
        Assert.Equal(HttpRequestError.NameResolutionError,
            Assert.IsType<HttpRequestException>(Of(new("no_answer", Failure: 4))).HttpRequestError);
        Assert.IsType<TimeoutException>(Assert.IsType<HttpRequestException>(Of(new("no_answer", Failure: 3))).InnerException);
        Assert.IsType<JsonException>(Of(new("unreadable")));
        Assert.IsType<OperationCanceledException>(Of(new("stopped")));
    }
}
