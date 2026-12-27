using System.Net;
using System.Net.Http.Headers;
using System.Text.Json;
using Bale.Core.Connection;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// <see cref="ServerSetupProbe"/> as it was in C#, without its check of an address that was typed: what that came to is
/// recorded in native/bale-app/tests/data/server-answers.json.
/// </summary>
internal sealed class ServerSetupProbeReference : IDisposable
{
    private const int MaxBodyBytes = 64 * 1024;
    private readonly HttpClient _http;

    public ServerSetupProbeReference()
    {
        // LanServerProbe: unsolicited addresses get no credentials/device headers, redirects, or unbounded bodies.
        _http = new HttpClient(new DotNetTransport())
        {
            Timeout = TimeSpan.FromSeconds(6),
        };
        _http.DefaultRequestHeaders.CacheControl = new CacheControlHeaderValue { NoCache = true, NoStore = true };
        _http.DefaultRequestHeaders.Accept.ParseAdd("application/json");
    }

    private static JsonElement? ReadObject(string? body)
    {
        if (body is null) return null;
        try
        {
            using var document = JsonDocument.Parse(body);
            return document.RootElement.ValueKind == JsonValueKind.Object ? document.RootElement.Clone() : null;
        }
        catch (JsonException) { return null; }
    }

    /// <summary>
    /// The server's build identity from the public contract probe (`server_version`: short revision, "+dirty", or
    /// "unavailable"). The server documents it as diagnostic only, so Bale logs and reports it but never branches on it.
    /// </summary>
    public async Task<string?> VersionAsync(Uri server, CancellationToken cancellationToken = default) =>
        ServerVersion(await ReadAsync(server, "/api/v2/system/info", cancellationToken).ConfigureAwait(false));

    internal static string? ServerVersion(JsonElement? info) => String(info, "server_version") is { Length: > 0 and <= 64 } version
        && version.All(c => char.IsAsciiLetterOrDigit(c) || c is '.' or '-' or '+' or '_') ? version : null;

    public async Task<string?> IdentityAsync(Uri server, CancellationToken cancellationToken = default) =>
        String(await ReadAsync(server, "/api/v2/system/identity", cancellationToken).ConfigureAwait(false), "server_id");

    public async Task<string?> NameAsync(Uri server, CancellationToken cancellationToken = default) =>
        String(await ReadAsync(server, "/api/v2/theme/branding", cancellationToken).ConfigureAwait(false), "server_name");

    private async Task<JsonElement?> ReadAsync(Uri server, string path, CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();
        try
        {
            using var response = await _http.GetAsync(ServerAddress.ToBaseUrl(server) + path, HttpCompletionOption.ResponseHeadersRead, cancellationToken).ConfigureAwait(false);
            using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
            timeout.CancelAfter(TimeSpan.FromSeconds(6));
            using var stream = await response.Content.ReadAsStreamAsync(timeout.Token).ConfigureAwait(false);
            using var bytes = new MemoryStream();
            var buffer = new byte[4096];
            while (bytes.Length <= MaxBodyBytes)
            {
                var read = await stream.ReadAsync(buffer.AsMemory(0, (int)Math.Min(buffer.Length, MaxBodyBytes + 1 - bytes.Length)), timeout.Token).ConfigureAwait(false);
                if (read == 0) break;
                bytes.Write(buffer, 0, read);
            }
            if (bytes.Length > MaxBodyBytes) return null;
            var body = System.Text.Encoding.UTF8.GetString(bytes.ToArray());
            return response.IsSuccessStatusCode ? ReadObject(body) : null;
        }
        catch (OperationCanceledException) when (!cancellationToken.IsCancellationRequested) { return null; }
        catch (Exception ex) when (ex is HttpRequestException or IOException) { return null; }
    }

    private static string? String(JsonElement? value, string key) => value is { ValueKind: JsonValueKind.Object } obj
        && obj.TryGetProperty(key, out var field) && field.ValueKind == JsonValueKind.String ? field.GetString() : null;
    public void Dispose() => _http.Dispose();
}
