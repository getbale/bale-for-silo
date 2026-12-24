using Bale.Core.Api;
using Bale.Core.Connection;
using Microsoft.Kiota.Abstractions;
using Microsoft.Kiota.Abstractions.Authentication;
using Microsoft.Kiota.Http.HttpClientLibrary;
using Microsoft.Kiota.Http.HttpClientLibrary.Middleware.Options;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// The generated client bound to one server and one client identity, as the app had it: with the login, its renewal, and the
/// rules for redirects.
/// </summary>
internal sealed class SiloConnection : IDisposable
{
    private readonly HttpClient _http;

    /// <param name="server">Base address from <see cref="ServerAddress.TryParse"/>.</param>
    /// <param name="identity">This install's identity headers.</param>
    /// <param name="credentials">Returns the current session credentials, or null when signed out.</param>
    /// <param name="transport">Instead of the network, such as a stub.</param>
    /// <param name="refreshRejected">AuthInterceptorImpl.kt: recover a rejected bearer centrally, for every API caller.</param>
    public SiloConnection(Uri server, ClientIdentity identity, Func<CancellationToken, Task<RequestCredentials?>>? credentials = null,
        HttpMessageHandler? transport = null, Func<string, CancellationToken, Task<RequestCredentials?>>? refreshRejected = null)
    {
        Server = server;
        var siloHandler = new SiloRequestHandler(identity, credentials,
            transport ?? new SameServerRedirectHandler(new DotNetTransport()), refreshRejected);
        // Redirects belong to the transport alone. Kiota's handler would repeat a redirected request, body included
        // (a sign-in's password), at any host, and the Silo handler would add the login to it again.
        _http = KiotaClientFactory.Create(siloHandler, [new RedirectHandlerOption { MaxRedirect = 0 }]);
        RequestAdapter = new ServerErrorAdapter(new HttpClientRequestAdapter(new AnonymousAuthenticationProvider(), httpClient: _http)
        {
            BaseUrl = ServerAddress.ToBaseUrl(server),
        });
        Api = new SiloApiClient(RequestAdapter);
    }

    public Uri Server { get; }

    public SiloApiClient Api { get; }

    public IRequestAdapter RequestAdapter { get; }

    public HttpClient Http => _http;

    public void Dispose() => _http.Dispose();
}
