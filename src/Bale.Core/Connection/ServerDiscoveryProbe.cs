using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>ApiV2Probe.kt / probeFresh: public, uncached discovery, not an authenticated API or health request.</summary>
internal sealed class ServerDiscoveryProbe(Uri server) : IDisposable
{
    private readonly BaleCoreApi _server = new(ServerAddress.ToBaseUrl(server), SiloRequestHeaders.Uncached);

    /// <summary>Whether the server is there. A 200 from a proxy, or a different contract, must not dismiss the offline pill.</summary>
    public Task<bool> ProbeAsync(CancellationToken cancellationToken) =>
        _server.CallAsync("server.info", BaleCoreApiJson.Default.Boolean, cancellationToken);

    public void Dispose() => _server.Dispose();
}
