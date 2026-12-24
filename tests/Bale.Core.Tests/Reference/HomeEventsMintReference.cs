// The C# original, before the Rust port (docs/rust-port.md, "Page data"), for differential tests only: the ticket mint of
// SiloHomeEventsTransport.
using System.Globalization;
using Bale.Core.Browse;
using Microsoft.Kiota.Http.HttpClientLibrary.Middleware.Options;

namespace Bale.Core.Tests.Reference;

internal static class HomeEventsMintReference
{
    public static async Task<HomeEventsMint> MintAsync(SiloClient client, string profileId, CancellationToken cancellationToken)
    {
        // The ticket binds the profile and its PIN proof; a profile switch meanwhile fails the request instead of minting
        // for the old one (the same fence as playback's requests).
        if (client.CaptureProfileScope(profileId) is not { } scope) return new(null);
        var seen = new HeadersInspectionHandlerOption { InspectResponseHeaders = true };
        try
        {
            var ticket = await GeneratedClient.Of(client).Api.V2.Events.WsTicket.PostAsync(config =>
            {
                config.Options.Add(new ActingProfileOption(scope));
                config.Options.Add(seen);
                // The subscription backs off by itself, Retry-After included (home_events.rs). Kiota's own retries would
                // repeat a 503 the server sends when it cannot check the credential before Bale ever saw it.
                config.Options.Add(new RetryHandlerOption { MaxRetry = 0 });
            }, cancellationToken).ConfigureAwait(false);
            return ticket is null ? new(null, 200)
                : new(new EventsTicket(ticket.Ticket, ticket.ExpiresIn, ticket.MaxConnectionSeconds, ticket.Protocol), 200);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            throw;
        }
        catch (ApiException error) when (error.ResponseStatusCode > 0)
        {
            return new(null, error.ResponseStatusCode, RetryAfterMs(seen.ResponseHeaders, DateTimeOffset.UtcNow));
        }
        catch (Exception)
        {
            // No answer: the network, a timeout, a profile switched meanwhile, or a body that could not be read.
            return new(null);
        }
    }

    /// <summary>"Retry-After" in seconds or as an HTTP date, in milliseconds; null when absent or unreadable.</summary>
    private static long? RetryAfterMs(IDictionary<string, IEnumerable<string>>? headers, DateTimeOffset now)
    {
        var value = headers?.FirstOrDefault(header => header.Key.Equals("Retry-After", StringComparison.OrdinalIgnoreCase))
            .Value?.FirstOrDefault()?.Trim();
        if (string.IsNullOrEmpty(value)) return null;
        if (long.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out var seconds))
            return Math.Min(seconds, long.MaxValue / 1000) * 1000;
        if (DateTimeOffset.TryParse(value, CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out var at))
            return Math.Max(0, (long)(at - now).TotalMilliseconds);
        return null;
    }
}
