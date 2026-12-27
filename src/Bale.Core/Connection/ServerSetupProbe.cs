using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>
/// ApiV2Probe.kt: what a server tells everyone, read without a login. What its answers mean, and whether an address that was
/// typed is a server at all, is native/bale-core/src/server_probe.rs's part.
/// </summary>
public sealed class ServerSetupProbe : IDisposable
{
    private readonly CancellationTokenSource _lifetime = new();

    /// <summary>
    /// The server's build identity from the public contract probe (`server_version`: short revision, "+dirty", or
    /// "unavailable"). The server documents it as diagnostic only, so Bale logs and reports it but never branches on it.
    /// </summary>
    public Task<string?> VersionAsync(Uri server, CancellationToken cancellationToken = default) =>
        AskAsync(server, "server.version", cancellationToken);

    public Task<string?> IdentityAsync(Uri server, CancellationToken cancellationToken = default) =>
        AskAsync(server, "server.identity", cancellationToken);

    public Task<string?> NameAsync(Uri server, CancellationToken cancellationToken = default) =>
        AskAsync(server, "server.name", cancellationToken);

    private async Task<string?> AskAsync(Uri server, string call, CancellationToken cancellationToken)
    {
        // LanServerProbe: unsolicited addresses get no credentials/device headers.
        using var api = new BaleCoreApi(ServerAddress.ToBaseUrl(server), SiloRequestHeaders.Uncached);
        using var disposed = _lifetime.Token.Register(api.Dispose);
        return await api.CallAsync(call, BaleCoreApiJson.Default.String, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>Also ends the reads under way.</summary>
    public void Dispose() => _lifetime.Cancel();
}
