using System.Net.Http;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Connection;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions;
using TokenPair = Bale.Core.Auth.TokenPair;

namespace Bale.Core.Tests;

/// <summary>The Silo API calls that run in Rust, seen from C#: the login they carry, its renewal and their failures.</summary>
public class BaleCoreApiTests
{
    private const string Refresh = "/api/v2/auth/refresh";
    private const string Contract = """{"api_version":1,"manifest_revision":17,"supports_batched_effective":true}""";
    private const string Values = """{"items":[{"key":"ui.title_art","value":false},{"key":"catalog.hide_unwatched_episode_images","value":true}]}""";

    private static SiloClient SignedIn(LoopbackApiServer server)
    {
        var client = new SiloClient(server.Uri, new ClientIdentity("device", "Test Xbox", "xbox", "Bale"));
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
        await client.Api.Api.V2.Home.Sections.GetAsync();
        var generated = Assert.Single(server.Requests.Skip(called)).Headers;
        Assert.Equal(expected.Select(header => header.Key.ToLowerInvariant()).Order(),
            generated.Keys.Select(name => name.ToLowerInvariant()).Except(new[] { "accept", "accept-encoding", "host" }).Order());
        Assert.All(expected, header => Assert.Equal(header.Value, generated[header.Key]));
    }

    [Fact]
    public async Task ACallCanBeFromAnotherProfileOrFromNone()
    {
        using var server = new LoopbackApiServer(request => Answer(request));
        using var client = SignedIn(server);
        foreach (var (option, id, proof) in new (ProfileRequestOption Option, string? Id, string? Proof)[]
        {
            (new("primary", "primary-proof"), "primary", "primary-proof"),
            (new("primary"), "primary", null),
            (new(isCurrent: () => true), null, null),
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
        await Assert.ThrowsAsync<OperationCanceledException>(() => ArtworkAsync(client, profile: new(isCurrent: () => false)));
        Assert.Empty(server.Requests);

        // A login that is about to expire is renewed first: the account may go meanwhile.
        var current = true;
        using var renewing = new LoopbackApiServer(_ =>
        {
            current = false;
            return (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""");
        });
        using var expiring = SignedIn(renewing);
        expiring.RestoreSession("refresh", "old", DateTimeOffset.UtcNow);
        await Assert.ThrowsAsync<OperationCanceledException>(() => ArtworkAsync(expiring, profile: new(isCurrent: () => current)));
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
        var current = true;
        using var server = new LoopbackApiServer(request =>
        {
            if (request.Path != Refresh) return (401, "{}");
            current = false;
            return (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}""");
        });
        using var client = SignedIn(server);
        await Assert.ThrowsAsync<OperationCanceledException>(() => ArtworkAsync(client, profile: new("primary", isCurrent: () => current)));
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
            var option = asAccount ? new ProfileRequestOption(isCurrent: () => client.IsSignedIn) : null;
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
