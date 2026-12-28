using System.Net;
using System.Net.Http.Headers;
using Bale.Core.Connection;
using Microsoft.Kiota.Http.HttpClientLibrary.Extensions;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// Stamps the Silo client headers and, when signed in, the bearer token and acting profile onto every request
/// (<see cref="SiloRequestHeaders"/>).
/// </summary>
internal sealed class SiloRequestHandler : DelegatingHandler
{
    private readonly ClientIdentity _identity;
    private readonly Func<CancellationToken, Task<RequestCredentials?>>? _credentials;
    private readonly Func<string, CancellationToken, Task<RequestCredentials?>>? _refreshRejected;

    public SiloRequestHandler(ClientIdentity identity, Func<CancellationToken, Task<RequestCredentials?>>? credentials, HttpMessageHandler innerHandler,
        Func<string, CancellationToken, Task<RequestCredentials?>>? refreshRejected = null)
        : base(innerHandler)
    {
        _identity = identity;
        _credentials = credentials;
        _refreshRejected = refreshRejected;
    }

    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        var headers = request.Headers;
        var profile = request.GetRequestOption<ActingProfileOption>()?.Profile;
        profile?.CheckCurrent();
        // Bale's name in place of Kiota's own.
        if (headers.Remove("User-Agent")) headers.TryAddWithoutValidation("User-Agent", UserAgent(_identity));
        foreach (var (name, value) in SiloRequestHeaders.All(_identity).Skip(1)) headers.TryAddWithoutValidation(name, value);

        // Kiota asks only for application/problem+json on calls that answer 204 with no body (watchlist,
        // favorites, watched). Silo refuses that with 406, so also accept application/json.
        if (headers.Accept.Count == 1 && headers.Accept.First().MediaType == "application/problem+json")
        {
            headers.Accept.ParseAdd("application/json");
        }

        // Refresh must not wait on itself, and re-pairing must still work after a refresh 401.
        RequestCredentials? sent = null;
        if (headers.Authorization is null && _credentials is not null && !RequestLogin.IsAnonymousAuth(request.RequestUri)
            && await _credentials(cancellationToken).ConfigureAwait(false) is { AccessToken.Length: > 0 } credentials)
        {
            profile?.CheckCurrent();
            sent = credentials;
            SetCredentials(headers, credentials, profile);
        }

        // AuthInterceptorImpl.kt SiloAuthPlugin: any authenticated endpoint may discover a revoked
        // bearer. Refresh once and retry once; only a rejected refresh invalidates the session.
        // Buffer before sending so even a JSON POST's consumed stream can be retried faithfully.
        var body = sent is not null && _refreshRejected is not null && request.Content is not null
            ? await request.Content.ReadAsByteArrayAsync(cancellationToken).ConfigureAwait(false) : null;
        // A followed redirect changes the request in place.
        var (method, uri, content) = (request.Method, request.RequestUri!, request.Content);
        var response = await base.SendAsync(request, cancellationToken).ConfigureAwait(false);
        if (response.StatusCode != HttpStatusCode.Unauthorized || sent is null || _refreshRejected is null
            || request.GetRequestOption<SingleAttemptRequestOption>() is not null
            // Another host's 401, after a redirect that left the server, says nothing about this login.
            || !SameServerRedirectHandler.IsSameServer(uri, request.RequestUri!))
        {
            return response;
        }

        RequestCredentials? refreshed;
        try
        {
            refreshed = await _refreshRejected(sent.AccessToken, cancellationToken).ConfigureAwait(false);
        }
        catch
        {
            response.Dispose();
            throw;
        }
        if (refreshed is null) return response;
        response.Dispose();

        using var retry = new HttpRequestMessage(method, uri)
        {
            Version = request.Version,
            VersionPolicy = request.VersionPolicy,
        };
        foreach (var header in headers) retry.Headers.TryAddWithoutValidation(header.Key, header.Value);
        foreach (var option in request.Options) retry.Options.Set(new HttpRequestOptionsKey<object?>(option.Key), option.Value);
        profile?.CheckCurrent();
        SetCredentials(retry.Headers, refreshed, profile);
        if (body is not null)
        {
            retry.Content = new ByteArrayContent(body);
            foreach (var header in content!.Headers) retry.Content.Headers.TryAddWithoutValidation(header.Key, header.Value);
        }

        // Call the transport directly, not this handler again: a second 401 remains an API error,
        // never a refresh loop or a page's guess that otherwise valid credentials must be deleted.
        return await base.SendAsync(retry, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>Bale's own, the first of its headers.</summary>
    internal static string UserAgent(ClientIdentity identity) => SiloRequestHeaders.All(identity)[0].Value;

    private static void SetCredentials(HttpRequestHeaders headers, RequestCredentials credentials, ActingProfile? profile)
    {
        headers.Remove("Authorization");
        headers.Remove("X-Profile-Id");
        headers.Remove("X-Profile-Token");
        foreach (var (name, value) in RequestLogin.Headers(credentials, profile)) headers.TryAddWithoutValidation(name, value);
    }
}
