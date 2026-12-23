using Bale.Core.Connection;
using Bale.Core.Native;

namespace Bale.Core.Auth;

/// <summary>ServerBranding.kt: optional public branding, with same-origin assets resolved under the server path.</summary>
public sealed record ServerBranding(string? ServerName = null, Uri? MarkUrl = null, string? AccentColor = null)
{
    public static Uri? ResolveAsset(Uri server, string? value) =>
        value is null ? null : Address(BaleCoreConnection.ServerAsset(NativeAddress.OfServer(ServerAddress.ToBaseUrl(server)), value));

    /// <summary>
    /// ServerBranding.kt / BrandingApi.kt: public branding needs no bearer, including after expiry.
    /// Its six-second timeout and optional result must never gate entering the sign-in screen.
    /// </summary>
    public static async Task<ServerBranding?> FetchAsync(Uri server, CancellationToken cancellationToken = default)
    {
        using var api = new BaleCoreApi(ServerAddress.ToBaseUrl(server), Array.Empty<KeyValuePair<string, string>>());
        ServerBrandingAnswer? answer = await api.CallAsync("server.branding", BaleCoreApiJson.Default.ServerBrandingAnswer, cancellationToken).ConfigureAwait(false);
        return answer is null ? null : new ServerBranding(answer.ServerName, Address(answer.MarkUrl), answer.AccentColor);
    }

    private static Uri? Address(string? asset) => Uri.TryCreate(asset, UriKind.Absolute, out var address) ? address : null;
}

/// <summary>The call <c>server.branding</c> (native/bale-core/src/server_probe.rs).</summary>
internal sealed record ServerBrandingAnswer(string? ServerName, string? MarkUrl, string? AccentColor);
