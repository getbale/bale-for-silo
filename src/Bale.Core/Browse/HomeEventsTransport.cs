using Bale.Core.Native;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Browse;

/// <summary>
/// What a ticket mint answered (the call <c>events.ticket</c>, events_ticket.rs): the ticket, or the HTTP status (null: no
/// answer) and its Retry-After.
/// </summary>
internal sealed record HomeEventsMint(EventsTicket? Ticket, int? Status = null, long? RetryAfterMs = null);

/// <summary>The fields of the server's <c>EventsSocketTicket</c>. A credential: its text doesn't show them.</summary>
internal sealed record EventsTicket(string? Ticket, long? ExpiresIn, long? MaxConnectionSeconds, string? Protocol)
{
    public override string ToString() => nameof(EventsTicket);
}

/// <summary>One open events socket.</summary>
internal interface IHomeEventsConnection : IDisposable
{
    /// <summary>The protocol the server picked.</summary>
    string? SubProtocol { get; }

    /// <summary>The close code once <see cref="ReceiveAsync"/> has returned null; null when no close frame came.</summary>
    int? CloseCode { get; }

    /// <summary>The next text frame, or null once the socket has ended. Throws only when cancelled.</summary>
    Task<string?> ReceiveAsync(CancellationToken cancellationToken);

    Task SendAsync(string text, CancellationToken cancellationToken);

    /// <summary>Best effort: a going-away close frame, then the socket is released.</summary>
    Task CloseAsync();
}

/// <summary>How Home's subscription reaches the server: the ticket mint and the socket.</summary>
internal interface IHomeEventsTransport
{
    Task<HomeEventsMint> MintAsync(CancellationToken cancellationToken);

    /// <summary>Opens the socket at <paramref name="path"/> below the server's base URL; a refusal throws <see cref="HomeEventsConnectException"/>.</summary>
    Task<IHomeEventsConnection> ConnectAsync(string path, IReadOnlyList<string> protocols, CancellationToken cancellationToken);
}

/// <summary>The upgrade did not open a socket: refused with HTTP <see cref="Status"/>, or failed with no answer (null).</summary>
internal sealed class HomeEventsConnectException(int? status, Exception inner) : Exception("The events socket did not open.", inner)
{
    public int? Status { get; } = status;
}

/// <summary>
/// The real transport: Rust asks for the ticket (bearer refresh and the profile's identity and PIN proof, as every API
/// call) and opens the WebSocket, whose only credential is the ticket in <c>Sec-WebSocket-Protocol</c>
/// (docs/realtime-api.md, "Session-bound socket handshake").
/// </summary>
internal sealed class SiloHomeEventsTransport(SiloClient client, string profileId) : IHomeEventsTransport
{
    public async Task<HomeEventsMint> MintAsync(CancellationToken cancellationToken)
    {
        // The ticket binds the profile and its PIN proof; a profile switch meanwhile fails the request instead of minting
        // for the old one (the same fence as playback's requests).
        if (client.CaptureProfileScope(profileId) is not { } scope) return new(null);
        try
        {
            return await client.CallAsAsync(scope, "events.ticket", BaleCoreApiJson.Default.HomeEventsMint, cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            throw;
        }
        catch (ApiException error) when (error.ResponseStatusCode > 0)
        {
            // The server refuses the renewed login too.
            return new(null, error.ResponseStatusCode);
        }
        catch (Exception)
        {
            // No answer: the network, a timeout, a profile switched meanwhile, or a body that could not be read.
            return new(null);
        }
    }

    public Task<IHomeEventsConnection> ConnectAsync(string path, IReadOnlyList<string> protocols, CancellationToken cancellationToken) =>
        RustHomeEventsConnection.ConnectAsync(Endpoint(client.Server, path), protocols, cancellationToken);

    /// <summary>
    /// <paramref name="path"/> (with its query) below the server's base URL, as every API request is
    /// (<see cref="ServerAddress.ToBaseUrl"/>), on <c>ws</c>/<c>wss</c> for <c>http</c>/<c>https</c>. Never user info: the
    /// ticket is the socket's only credential (HomeWatchStateRealtime.swift refuses a URL with one).
    /// </summary>
    internal static Uri Endpoint(Uri server, string path)
    {
        var query = path.IndexOf('?');
        var builder = new UriBuilder(server)
        {
            Scheme = server.Scheme == Uri.UriSchemeHttps ? "wss" : "ws",
            UserName = string.Empty,
            Password = string.Empty,
            Fragment = string.Empty,
        };
        builder.Path = builder.Path.TrimEnd('/') + "/" + (query < 0 ? path : path[..query]);
        builder.Query = query < 0 ? string.Empty : path[(query + 1)..];
        return builder.Uri;
    }
}
