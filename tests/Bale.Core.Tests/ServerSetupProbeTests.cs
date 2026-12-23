using Bale.Core.Connection;

namespace Bale.Core.Tests;

public class ServerSetupProbeTests
{
    private const string Info = """{"api_major":2,"server_version":"2","contract_digest":"test","links":{"openapi":"/openapi","capabilities":"/capabilities"}}""";

    private static async Task<ServerContractOutcome> ContractAsync(params LoopbackApiAnswer[] answers)
    {
        using var server = LoopbackApiServer.InOrder(answers);
        using var probe = new ServerSetupProbe();
        return await probe.ContractAsync(server.Uri);
    }

    [Theory]
    [InlineData("404 page not found", ServerContractOutcome.UpdateRequired)]
    [InlineData("404 page not found\n", ServerContractOutcome.UpdateRequired)]
    [InlineData("404 page not found\n\n", ServerContractOutcome.UnexpectedStatus)]
    [InlineData(" 404 page not found", ServerContractOutcome.UnexpectedStatus)]
    [InlineData("<html>404</html>", ServerContractOutcome.UnexpectedStatus)]
    public async Task OnlyExactLegacy404IsAnUpdateVerdict(string body, ServerContractOutcome expected) =>
        Assert.Equal(expected, await ContractAsync(new(404, body, "text/plain"), new(404, "{}")));

    [Fact]
    public async Task ContractMustBeValidV2InfoNotProxyHtmlOrPartialJson()
    {
        Assert.Equal(ServerContractOutcome.V2, await ContractAsync(Info));
        Assert.Equal(ServerContractOutcome.MalformedResponse, await ContractAsync("<html>"));
        Assert.Equal(ServerContractOutcome.MalformedResponse, await ContractAsync("""{"api_major":2}"""));
        Assert.Equal(ServerContractOutcome.Authentication, await ContractAsync(new LoopbackApiAnswer(403)));
        Assert.Equal(ServerContractOutcome.RateLimited, await ContractAsync(new LoopbackApiAnswer(429)));
        Assert.Equal(ServerContractOutcome.ServerError, await ContractAsync(new LoopbackApiAnswer(503)));
    }

    [Fact]
    public async Task ProbeFallsBackInOrderWithoutAuthOrDeviceHeadersThenReturnsV2SetupAndIdentity()
    {
        using var broken = LoopbackApiServer.InOrder(new(502, "{}"), new(502, "{}"));
        using var server = LoopbackApiServer.InOrder(Info, """{"needs_setup":false,"wizard_completed":true}""", """{"enabled":true}""", """{"server_id":"deployment"}""");
        var logs = new List<string>();
        using var probe = new ServerSetupProbe(logs.Add);
        // Without a scheme: TLS, which this server doesn't speak, and then without.
        IReadOnlyList<Uri> candidates = [new Uri(broken.Uri, "prefix"), .. ServerSetupAddress.Candidates(server.Uri.Authority + "/prefix")];
        var result = await probe.ProbeAsync(candidates);
        Assert.Equal($"http://{server.Uri.Authority}/prefix", ServerAddress.ToBaseUrl(result.Server!));
        Assert.True(result.SignupEnabled);
        Assert.Equal("deployment", result.VerifiedServerId);
        Assert.Null(result.Error);
        Assert.Equal(["/prefix/api/v2/system/info", "/prefix/api/v2/system/setup"], broken.Requests.Select(request => request.Target));
        Assert.Equal(["/prefix/api/v2/system/info", "/prefix/api/v2/system/setup", "/prefix/api/v2/auth/signup", "/prefix/api/v2/system/identity"],
            server.Requests.Select(request => request.Target));
        Assert.All(broken.Requests.Concat(server.Requests), request =>
        {
            Assert.Null(request.Bearer);
            Assert.False(request.Headers.ContainsKey("Authorization"));
            Assert.DoesNotContain(request.Headers.Keys, name => name.StartsWith("X-", StringComparison.OrdinalIgnoreCase));
            Assert.Equal("no-store, no-cache", request.Headers["Cache-Control"]);
        });
        Assert.Equal("https", candidates[1].Scheme);
        Assert.Equal(["Server probe candidate=1/3 tls=False contract=ServerError", "Server probe candidate=2/3 tls=True contract=Connection",
            "Server probe candidate=3/3 tls=False contract=V2", "Server probe setup=ready needsSetup=False"], logs);
    }

    [Fact]
    public async Task SuccessfulV2SetupSupersedesTransientContractFailureAndFreshSetupDoesNotFetchSignup()
    {
        using var server = LoopbackApiServer.InOrder(new(503, "{}"), """{"needs_setup":true,"wizard_completed":false}""");
        using var probe = new ServerSetupProbe();
        var result = await probe.ProbeAsync([server.Uri]);
        Assert.True(result.NeedsSetup);
        Assert.NotNull(result.Server);
        Assert.Equal(2, server.Requests.Length);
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
        using var server = LoopbackApiServer.InOrder(body);
        using var probe = new ServerSetupProbe();
        Assert.Equal(expected, await probe.VersionAsync(server.Uri));
        var request = Assert.Single(server.Requests);
        Assert.Equal("/api/v2/system/info", request.Target);
        Assert.False(request.Headers.ContainsKey("Authorization"));
    }

    [Fact]
    public async Task VersionIsUnknownWhenTheServerFails()
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer(503, Info));
        using var probe = new ServerSetupProbe();
        Assert.Null(await probe.VersionAsync(server.Uri));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task CompatibilityProblemStopsAtInfoOrSetup(bool atSetup)
    {
        var problem = new LoopbackApiAnswer(404, """{"type":"https://siloserver.org/docs/api/v2/problems/jellyfin_compat_endpoint"}""");
        using var server = LoopbackApiServer.InOrder(atSetup ? [Info, problem] : [problem]);
        using var probe = new ServerSetupProbe();
        var result = await probe.ProbeAsync([server.Uri]);
        Assert.Equal("This address is for Jellyfin-compatible apps. Use your main Silo server address instead.", result.Error);
        Assert.Equal(atSetup ? 2 : 1, server.Requests.Length);
    }

    [Theory]
    [InlineData("404 page not found")]
    [InlineData("<html>404</html>")]
    public async Task SiloBrandingAfterInfo404StopsWithoutSetup(string info)
    {
        using var server = LoopbackApiServer.InOrder(new(404, info, "text/plain"),
            """{"LoginDisclaimer":"Silo provides Jellyfin-compatible app support for this server."}""", new(404, "{}"), new(404, "{}"));
        using var probe = new ServerSetupProbe();
        var result = await probe.ProbeAsync([new Uri(server.Uri, "prefix"), server.Uri]);
        Assert.Equal("This address is for Jellyfin-compatible apps. Use your main Silo server address instead.", result.Error);
        Assert.Null(result.Server);
        Assert.Equal(2, server.Requests.Length);
        var branding = server.Requests[1];
        Assert.Equal("/prefix/Branding/Configuration", branding.Target);
        Assert.False(branding.Headers.ContainsKey("Authorization"));
        Assert.False(branding.Headers.ContainsKey("X-Silo-Device-Id"));
    }

    [Theory]
    [InlineData(403, ServerContractOutcome.Authentication)]
    [InlineData(408, ServerContractOutcome.Timeout)]
    [InlineData(429, ServerContractOutcome.RateLimited)]
    [InlineData(503, ServerContractOutcome.ServerError)]
    public async Task InconclusiveBrandingSuppliesItsOwnFailure(int status, ServerContractOutcome outcome) =>
        Assert.Equal(outcome, await ContractAsync(new(404, "404 page not found", "text/plain"), new(status, "{}")));

    [Fact]
    public async Task UpdateVerdictStopsBeforeSetupAndDoesNotTryAnotherScheme()
    {
        using var server = LoopbackApiServer.InOrder(new(404, "404 page not found\n", "text/plain"), new(404, "{}"));
        using var probe = new ServerSetupProbe();
        var result = await probe.ProbeAsync([server.Uri, new Uri(server.Uri, "other")]);
        Assert.Equal(ServerSetupProbe.UpdateRequired, result.Error);
        Assert.Null(result.Server);
        Assert.Equal(2, server.Requests.Length);
    }

    [Fact]
    public async Task CallerCancellationIsNotAnOfflineResult()
    {
        using var server = LoopbackApiServer.InOrder(Info);
        using var cancellation = new CancellationTokenSource();
        cancellation.Cancel();
        using var probe = new ServerSetupProbe();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => probe.ProbeAsync([server.Uri], cancellation.Token));
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task LeavingOrDisposingEndsAReadUnderWay()
    {
        using var silent = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(null));
        using var cancellation = new CancellationTokenSource();
        var probe = new ServerSetupProbe();
        var left = probe.ProbeAsync([silent.Uri], cancellation.Token);
        var disposed = probe.IdentityAsync(silent.Uri);
        while (silent.Requests.Length < 2) await Task.Delay(5);
        cancellation.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => left.WaitAsync(TimeSpan.FromSeconds(3)));
        probe.Dispose();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => disposed.WaitAsync(TimeSpan.FromSeconds(3)));
    }
}
