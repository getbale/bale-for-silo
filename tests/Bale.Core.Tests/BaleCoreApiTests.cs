using System.Net.Http;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Connection;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions;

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

    private static Task<ArtworkSettings> ArtworkAsync(SiloClient client, CancellationToken cancellationToken = default) =>
        client.Settings.Native!.CallAsync("settings.artwork", BaleCoreApiJson.Default.ArtworkSettings, cancellationToken);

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
