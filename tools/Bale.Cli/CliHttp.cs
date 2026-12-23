/// <summary>What bale-cli asks the server without the app's own calls.</summary>
internal static class CliHttp
{
    // No redirects: the headers are the viewer's credentials.
    private static readonly HttpClient Http = new(new HttpClientHandler { AllowAutoRedirect = false, UseCookies = false });

    /// <summary>The answer, whatever its status. The caller disposes it.</summary>
    internal static async Task<HttpResponseMessage> SendAsync(HttpMethod method, Uri uri, IEnumerable<KeyValuePair<string, string>> headers,
        HttpContent? body, CancellationToken ct)
    {
        using var request = new HttpRequestMessage(method, uri) { Content = body };
        foreach (var (name, value) in headers) request.Headers.TryAddWithoutValidation(name, value);
        return await Http.SendAsync(request, ct);
    }
}
