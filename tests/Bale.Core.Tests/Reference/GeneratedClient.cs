using System.Runtime.CompilerServices;
using Bale.Core.Api;
using Bale.Core.Connection;
using Bale.Core.Playback;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// The generated client with the login of one of the app's, as every <see cref="SiloClient"/> had one: for the old side of a
/// comparison whose new side is that client.
/// </summary>
internal static class GeneratedClient
{
    private static readonly ClientIdentity Identity = new("device", "Test Xbox", "xbox", "Bale");
    private static readonly ConditionalWeakTable<SiloClient, SiloConnection> Connections = [];

    public static SiloApiClient Of(SiloClient client) => Connections.GetValue(client, Connect).Api;

    private static SiloConnection Connect(SiloClient client)
    {
        return new(client.Server, Identity, cancellationToken => LoginAsync(null, cancellationToken), refreshRejected: LoginAsync);

        // The client renews its login, whichever of the two finds out that it must.
        async Task<RequestCredentials?> LoginAsync(string? rejectedAccessToken, CancellationToken cancellationToken) =>
            NativeHeaderRefresh.BearerToken(await client.CaptureHeadersAsync(client.Server, null, rejectedAccessToken, cancellationToken)) is { } token
                ? new(token, client.ProfileId, client.ProfileToken) : null;
    }
}
