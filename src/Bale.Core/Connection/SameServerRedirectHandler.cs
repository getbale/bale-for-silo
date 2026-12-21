using System.Net;

namespace Bale.Core.Connection;

/// <summary>
/// Follows redirects for the Silo connection. .NET drops only Authorization on the way, so the profile token and
/// the device details reached whatever host a redirect named. Here a redirect on the same server keeps every
/// header, and one that leaves it (a Silo media node with its token in the URL, or a login page in front of the
/// server) keeps only headers that say nothing about the user. The Rust transport does the same (http.rs).
/// </summary>
internal sealed class SameServerRedirectHandler : DelegatingHandler
{
    private const int MaxRedirects = 10;
    /// <summary>An allow list, so a private header added later stays private.</summary>
    private static readonly HashSet<string> PublicHeaders = new(StringComparer.OrdinalIgnoreCase)
    {
        "Accept", "Accept-Encoding", "Accept-Language", "Cache-Control", "If-Range", "Pragma", "Range", "User-Agent",
    };

    public SameServerRedirectHandler(SocketsHttpHandler transport) : base(transport) => transport.AllowAutoRedirect = false;

    /// <summary>The same scheme, host and port, or the default-port https of a default-port http address.</summary>
    internal static bool IsSameServer(Uri from, Uri to) =>
        from.Host.Equals(to.Host, StringComparison.OrdinalIgnoreCase)
        && (from.Scheme == to.Scheme && from.Port == to.Port
            || from.Scheme == Uri.UriSchemeHttp && to.Scheme == Uri.UriSchemeHttps && from.IsDefaultPort && to.IsDefaultPort);

    /// <summary>Like .NET's own redirects, this changes the request's address (and a POST that becomes a GET) in place.</summary>
    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        for (var redirects = 0; ; redirects++)
        {
            var response = await base.SendAsync(request, cancellationToken).ConfigureAwait(false);
            if (Target(request, response) is not { } target) return response;
            var status = response.StatusCode;
            response.Dispose();
            // Messages stay free of addresses: a redirect's target can carry a token.
            if (redirects == MaxRedirects) throw new HttpRequestException("The server redirected too many times.");
            if (request.RequestUri!.Scheme == Uri.UriSchemeHttps && target.Scheme != Uri.UriSchemeHttps)
                throw new HttpRequestException("The server redirected to an unencrypted address.");

            if (status == HttpStatusCode.SeeOther && request.Method != HttpMethod.Head
                || status is HttpStatusCode.Moved or HttpStatusCode.Found && request.Method == HttpMethod.Post)
            {
                request.Method = HttpMethod.Get;
                request.Content = null;
            }
            if (!IsSameServer(request.RequestUri, target))
            {
                // A body can hold a password or a refresh token.
                if (request.Content is not null) throw new HttpRequestException("The server redirected a request's data to another server.");
                foreach (var name in request.Headers.Select(header => header.Key).Where(name => !PublicHeaders.Contains(name)).ToArray())
                    request.Headers.Remove(name);
            }
            request.RequestUri = target;
        }
    }

    private static Uri? Target(HttpRequestMessage request, HttpResponseMessage response)
    {
        if (response.StatusCode is not (HttpStatusCode.Moved or HttpStatusCode.Found or HttpStatusCode.SeeOther
                or HttpStatusCode.TemporaryRedirect or HttpStatusCode.PermanentRedirect)
            || response.Headers.Location is not { } location) return null;
        var target = location.IsAbsoluteUri ? location : new Uri(request.RequestUri!, location);
        return target.Scheme == Uri.UriSchemeHttp || target.Scheme == Uri.UriSchemeHttps ? target : null;
    }
}
