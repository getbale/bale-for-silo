using System.Net;
using Bale.Core.Api;
using Microsoft.Kiota.Abstractions;
using Microsoft.Kiota.Abstractions.Authentication;
using Microsoft.Kiota.Http.HttpClientLibrary;
using Microsoft.Kiota.Http.HttpClientLibrary.Middleware.Options;

namespace Bale.Core.Connection;

/// <summary>A typed Silo API client bound to one server and one client identity.</summary>
public sealed class SiloConnection : IDisposable
{
    private readonly HttpClient _http;

    /// <param name="server">Base address from <see cref="ServerAddress.TryParse"/>.</param>
    /// <param name="identity">This install's identity headers.</param>
    /// <param name="credentials">Returns the current session credentials, or null when signed out.</param>
    /// <param name="transport">Override the network handler; tests pass a stub here.</param>
    /// <param name="refreshRejected">AuthInterceptorImpl.kt: recover a rejected bearer centrally, for every API caller.</param>
    public SiloConnection(Uri server, ClientIdentity identity, Func<CancellationToken, Task<RequestCredentials?>>? credentials = null,
        HttpMessageHandler? transport = null, Func<string, CancellationToken, Task<RequestCredentials?>>? refreshRejected = null)
    {
        Server = server;
        // The server compresses API responses (zstd, br, gzip); a bare handler sends no Accept-Encoding
        // and gets plain JSON. .NET can't decode zstd, so offer the rest.
        var siloHandler = new SiloRequestHandler(identity, credentials, transport ?? new SameServerRedirectHandler(
            NetworkTuning.CreateHandler(DecompressionMethods.Brotli | DecompressionMethods.GZip | DecompressionMethods.Deflate)),
            refreshRejected);
        // Redirects belong to the transport alone. Kiota's handler would repeat a redirected request, body included
        // (a sign-in's password), at any host, and the Silo handler would add the login to it again.
        _http = KiotaClientFactory.Create(siloHandler, [new RedirectHandlerOption { MaxRedirect = 0 }]);
        RequestAdapter = new HttpClientRequestAdapter(new AnonymousAuthenticationProvider(), httpClient: _http)
        {
            BaseUrl = ServerAddress.ToBaseUrl(server),
        };
        Api = new SiloApiClient(RequestAdapter);
    }

    public Uri Server { get; }

    public SiloApiClient Api { get; }

    internal IRequestAdapter RequestAdapter { get; }

    internal HttpClient Http => _http;

    public void Dispose() => _http.Dispose();
}
