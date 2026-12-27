using Bale.Core.Connection;

namespace Bale.Core.Tests;

public class ServerSetupProbeTests
{
    private const string Info = """{"api_major":2,"server_version":"2","contract_digest":"test","links":{"openapi":"/openapi","capabilities":"/capabilities"}}""";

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
        Assert.DoesNotContain(request.Headers.Keys, name => name.StartsWith("X-", StringComparison.OrdinalIgnoreCase));
        Assert.Equal("no-store, no-cache", request.Headers["Cache-Control"]);
    }

    [Fact]
    public async Task VersionIsUnknownWhenTheServerFails()
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer(503, Info));
        using var probe = new ServerSetupProbe();
        Assert.Null(await probe.VersionAsync(server.Uri));
    }

    [Fact]
    public async Task CallerCancellationIsNotAnOfflineResult()
    {
        using var server = LoopbackApiServer.InOrder(Info);
        using var cancellation = new CancellationTokenSource();
        cancellation.Cancel();
        using var probe = new ServerSetupProbe();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => probe.VersionAsync(server.Uri, cancellation.Token));
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task LeavingOrDisposingEndsAReadUnderWay()
    {
        using var silent = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(null));
        using var cancellation = new CancellationTokenSource();
        var probe = new ServerSetupProbe();
        var left = probe.NameAsync(silent.Uri, cancellation.Token);
        var disposed = probe.IdentityAsync(silent.Uri);
        while (silent.Requests.Length < 2) await Task.Delay(5);
        cancellation.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => left.WaitAsync(TimeSpan.FromSeconds(3)));
        probe.Dispose();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => disposed.WaitAsync(TimeSpan.FromSeconds(3)));
    }
}
