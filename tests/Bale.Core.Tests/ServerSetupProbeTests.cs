using System.Net;
using Bale.Core.Connection;

namespace Bale.Core.Tests;

public class ServerSetupProbeTests
{
    private const string Info = """{"api_major":2,"server_version":"2","contract_digest":"test","links":{"openapi":"/openapi","capabilities":"/capabilities"}}""";

    [Theory]
    [InlineData("404 page not found", ServerContractOutcome.UpdateRequired)]
    [InlineData("404 page not found\n", ServerContractOutcome.UpdateRequired)]
    [InlineData("404 page not found\n\n", ServerContractOutcome.UnexpectedStatus)]
    [InlineData(" 404 page not found", ServerContractOutcome.UnexpectedStatus)]
    [InlineData("<html>404</html>", ServerContractOutcome.UnexpectedStatus)]
    public void OnlyExactLegacy404IsAnUpdateVerdict(string body, ServerContractOutcome expected) =>
        Assert.Equal(expected, ServerSetupProbe.ClassifyContract(404, body));

    [Fact]
    public void ContractMustBeValidV2InfoNotProxyHtmlOrPartialJson()
    {
        Assert.Equal(ServerContractOutcome.V2, ServerSetupProbe.ClassifyContract(200, Info));
        Assert.Equal(ServerContractOutcome.MalformedResponse, ServerSetupProbe.ClassifyContract(200, "<html>"));
        Assert.Equal(ServerContractOutcome.MalformedResponse, ServerSetupProbe.ClassifyContract(200, """{"api_major":2}"""));
        Assert.Equal(ServerContractOutcome.Authentication, ServerSetupProbe.ClassifyContract(403, ""));
        Assert.Equal(ServerContractOutcome.RateLimited, ServerSetupProbe.ClassifyContract(429, ""));
        Assert.Equal(ServerContractOutcome.ServerError, ServerSetupProbe.ClassifyContract(503, ""));
    }

    [Fact]
    public async Task ProbeFallsBackInOrderWithoutAuthOrDeviceHeadersThenReturnsV2SetupAndIdentity()
    {
        var handler = new StubHandler().Enqueue(HttpStatusCode.BadGateway, "{}").Enqueue(HttpStatusCode.BadGateway, "{}")
            .Enqueue(Info).Enqueue("""{"needs_setup":false,"wizard_completed":true}""")
            .Enqueue("""{"enabled":true}""").Enqueue("""{"server_id":"deployment"}""");
        var logs = new List<string>();
        using var probe = new ServerSetupProbe(handler, logs.Add);
        var result = await probe.ProbeAsync(ServerSetupAddress.Candidates("example.com/prefix"));
        Assert.Equal("http://example.com/prefix", ServerAddress.ToBaseUrl(result.Server!));
        Assert.True(result.SignupEnabled);
        Assert.Equal("deployment", result.VerifiedServerId);
        Assert.Null(result.Error);
        Assert.All(handler.Requests, request =>
        {
            Assert.Null(request.Headers.Authorization);
            Assert.False(request.Headers.Contains("X-Profile-Id"));
            Assert.False(request.Headers.Contains("X-Silo-Device-Id"));
            Assert.True(request.Headers.CacheControl!.NoCache);
            Assert.True(request.Headers.CacheControl.NoStore);
        });
        Assert.Equal("https", handler.Requests[0].RequestUri!.Scheme);
        Assert.Equal("http", handler.Requests[2].RequestUri!.Scheme);
        Assert.All(logs, log => Assert.DoesNotContain("example.com", log));
    }

    [Fact]
    public async Task SuccessfulV2SetupSupersedesTransientContractFailureAndFreshSetupDoesNotFetchSignup()
    {
        var handler = new StubHandler().Enqueue(HttpStatusCode.ServiceUnavailable, "{}")
            .Enqueue("""{"needs_setup":true,"wizard_completed":false}""");
        using var probe = new ServerSetupProbe(handler);
        var result = await probe.ProbeAsync([new Uri("https://example.com")]);
        Assert.True(result.NeedsSetup);
        Assert.NotNull(result.Server);
        Assert.Equal(2, handler.Requests.Count);
    }

    [Theory]
    [InlineData("""{"server_version":"1f11c118"}""", "1f11c118")]
    [InlineData("""{"server_version":"1f11c118+dirty"}""", "1f11c118+dirty")]
    [InlineData("""{"server_version":"unavailable"}""", "unavailable")]
    [InlineData("""{"server_version":""}""", null)]
    [InlineData("""{"server_version":"a b\n"}""", null)]
    [InlineData("""{"server_version":2}""", null)]
    [InlineData("<html>", null)]
    public async Task VersionReadsOnlyAPlainBuildIdentityWithoutCredentials(string body, string? expected)
    {
        var handler = new StubHandler().Enqueue(body);
        using var probe = new ServerSetupProbe(handler);
        Assert.Equal(expected, await probe.VersionAsync(new Uri("https://example.com")));
        var request = Assert.Single(handler.Requests);
        Assert.Equal("/api/v2/system/info", request.RequestUri!.AbsolutePath);
        Assert.Null(request.Headers.Authorization);
    }

    [Fact]
    public async Task VersionIsUnknownWhenTheServerFails()
    {
        using var probe = new ServerSetupProbe(new StubHandler().Enqueue(HttpStatusCode.ServiceUnavailable, Info));
        Assert.Null(await probe.VersionAsync(new Uri("https://example.com")));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task CompatibilityProblemStopsAtInfoOrSetup(bool atSetup)
    {
        const string problem = """{"type":"https://siloserver.org/docs/api/v2/problems/jellyfin_compat_endpoint"}""";
        var handler = new StubHandler();
        if (atSetup) handler.Enqueue(Info);
        handler.Enqueue(HttpStatusCode.NotFound, problem);
        using var probe = new ServerSetupProbe(handler);
        var result = await probe.ProbeAsync([new Uri("https://example.com")]);
        Assert.Equal("This address is for Jellyfin-compatible apps. Use your main Silo server address instead.", result.Error);
        Assert.Equal(atSetup ? 2 : 1, handler.Requests.Count);
    }

    [Theory]
    [InlineData("404 page not found")]
    [InlineData("<html>404</html>")]
    public async Task SiloBrandingAfterInfo404StopsWithoutSetup(string info)
    {
        var handler = new StubHandler().Enqueue(HttpStatusCode.NotFound, info)
            .Enqueue("""{"LoginDisclaimer":"Silo provides Jellyfin-compatible app support for this server."}""")
            .Enqueue(HttpStatusCode.NotFound, "{}")
            .Enqueue(HttpStatusCode.NotFound, "{}");
        using var probe = new ServerSetupProbe(handler);
        var result = await probe.ProbeAsync(ServerSetupAddress.Candidates("example.com/prefix"));
        Assert.Equal("This address is for Jellyfin-compatible apps. Use your main Silo server address instead.", result.Error);
        Assert.Null(result.Server);
        Assert.Equal(2, handler.Requests.Count);
        var branding = handler.Requests[1];
        Assert.Equal("/prefix/Branding/Configuration", branding.RequestUri!.AbsolutePath);
        Assert.Null(branding.Headers.Authorization);
        Assert.False(branding.Headers.Contains("X-Silo-Device-Id"));
    }

    [Theory]
    [InlineData(HttpStatusCode.Forbidden, ServerContractOutcome.Authentication)]
    [InlineData(HttpStatusCode.RequestTimeout, ServerContractOutcome.Timeout)]
    [InlineData(HttpStatusCode.TooManyRequests, ServerContractOutcome.RateLimited)]
    [InlineData(HttpStatusCode.ServiceUnavailable, ServerContractOutcome.ServerError)]
    public async Task InconclusiveBrandingSuppliesItsOwnFailure(HttpStatusCode status, ServerContractOutcome outcome)
    {
        using var probe = new ServerSetupProbe(new StubHandler().Enqueue(HttpStatusCode.NotFound, "404 page not found")
            .Enqueue(status, "{}"));
        Assert.Equal(outcome, await probe.ContractAsync(new Uri("https://example.com")));
    }

    [Fact]
    public async Task UpdateVerdictStopsBeforeSetupAndDoesNotTryAnotherScheme()
    {
        var handler = new StubHandler().Enqueue(HttpStatusCode.NotFound, "404 page not found\n")
            .Enqueue(HttpStatusCode.NotFound, "{}");
        using var probe = new ServerSetupProbe(handler);
        var result = await probe.ProbeAsync(ServerSetupAddress.Candidates("example.com"));
        Assert.Equal(ServerSetupProbe.UpdateRequired, result.Error);
        Assert.Null(result.Server);
        Assert.Equal(2, handler.Requests.Count);
    }

    [Fact]
    public async Task CallerCancellationIsNotAnOfflineResult()
    {
        using var cancellation = new CancellationTokenSource();
        cancellation.Cancel();
        using var probe = new ServerSetupProbe(new StubHandler());
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => probe.ProbeAsync([new Uri("https://example.com")], cancellation.Token));
    }
}
