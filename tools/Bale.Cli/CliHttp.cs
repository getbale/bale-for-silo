using System.Net.Http.Headers;
using System.Text;
using System.Text.Json;
using Bale.Core;
using Bale.Core.Connection;

/// <summary>What bale-cli asks the server without the app's own calls.</summary>
internal static class CliHttp
{
    // No redirects: the headers are the viewer's credentials.
    private static readonly HttpClient Http = new(new HttpClientHandler { AllowAutoRedirect = false, UseCookies = false });
    private static readonly JsonSerializerOptions Api = new() { PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower };

    /// <summary>The answer, whatever its status. The caller disposes it.</summary>
    internal static async Task<HttpResponseMessage> SendAsync(HttpMethod method, Uri uri, IEnumerable<KeyValuePair<string, string>> headers,
        HttpContent? body, CancellationToken ct)
    {
        using var request = new HttpRequestMessage(method, uri) { Content = body };
        foreach (var (name, value) in headers) request.Headers.TryAddWithoutValidation(name, value);
        return await Http.SendAsync(request, ct);
    }

    /// <summary>Asks the API as the client's profile, once.</summary>
    /// <param name="path">From the slash after the server's address, escaped.</param>
    /// <param name="json">The body; null sends none.</param>
    /// <returns>Null for an empty answer.</returns>
    /// <exception cref="HttpRequestException">With a status: the server refused, and the message is what it said.</exception>
    internal static async Task<T?> ApiAsync<T>(SiloClient client, HttpMethod method, string path, string? json, CancellationToken ct)
    {
        var uri = new Uri(ServerAddress.ToBaseUrl(client.Server) + path);
        var headers = await client.CaptureRequestHeadersAsync(uri, ct);
        using var body = json is null ? null : new StringContent(json, Encoding.UTF8, new MediaTypeHeaderValue("application/json"));
        using var response = await SendAsync(method, uri, headers.Append(new("Accept", "application/json")), body, ct);
        var answer = await response.Content.ReadAsByteArrayAsync(ct);
        if (!response.IsSuccessStatusCode) throw new HttpRequestException(Refusal((int)response.StatusCode, answer), null, response.StatusCode);
        return answer.Length == 0 ? default : JsonSerializer.Deserialize<T>(answer, Api);
    }

    private static string Refusal(int status, byte[] answer)
    {
        try
        {
            using var problem = JsonDocument.Parse(answer);
            string? Text(string name) => problem.RootElement.TryGetProperty(name, out var value) ? value.ToString() : null;
            if (problem.RootElement.ValueKind == JsonValueKind.Object) return $"Server said {status}: {Text("title")}. {Text("detail")}";
        }
        catch (JsonException) { }
        return $"Server said {status}.";
    }
}

/// <summary>What library-containers counts of a page of GET /api/v2/catalog.</summary>
internal sealed record CatalogTitles(IReadOnlyList<CatalogTitles.Title>? Items, long? Total, CatalogTitles.Position? Page)
{
    internal sealed record Title(Overlay? OverlaySummary);
    internal sealed record Overlay(string? Container, string? VideoCodec = null, string? Audio = null);
    internal sealed record Position(bool? HasMore, string? NextCursor);
}
