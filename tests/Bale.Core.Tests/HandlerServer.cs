using System.Text;
using System.Text.Json;

namespace Bale.Core.Tests;

/// <summary>A server on this machine whose answers a test's own handler gives.</summary>
internal sealed class HandlerServer : IDisposable
{
    private readonly CancellationTokenSource _ended = new();
    private readonly LoopbackApiServer _server;

    public HandlerServer(HttpMessageHandler handler) => _server = Answering(() => handler, _ended.Token);

    public Uri Uri => _server.Uri;

    /// <summary>A server for several clients, one after the other: <paramref name="handler"/> says who answers now.</summary>
    public static LoopbackApiServer Answering(Func<HttpMessageHandler> handler, CancellationToken ended = default) =>
        LoopbackApiServer.Of(asked => AnswerAsync(handler(), asked, ended));

    private static async Task<LoopbackApiAnswer?> AnswerAsync(HttpMessageHandler handler, LoopbackApiRequest asked, CancellationToken ended)
    {
        var request = new HttpRequestMessage(new HttpMethod(asked.Method), $"http://{asked.Headers["Host"]}{asked.Target}");
        if (asked.Body.Length > 0) request.Content = new ByteArrayContent(Encoding.UTF8.GetBytes(asked.Body));
        foreach (var (name, value) in asked.Headers)
        {
            if (!request.Headers.TryAddWithoutValidation(name, value)) request.Content?.Headers.TryAddWithoutValidation(name, value);
        }
        try
        {
            using var invoker = new HttpMessageInvoker(handler, disposeHandler: false);
            using var response = await invoker.SendAsync(request, ended);
            return new((int)response.StatusCode, await response.Content.ReadAsStringAsync(ended), response.Content.Headers.ContentType?.ToString())
            {
                Headers = [.. response.Headers.Select(header => (header.Key, string.Join(", ", header.Value)))],
            };
        }
        catch (Exception error) when (error is HttpRequestException or OperationCanceledException)
        {
            return LoopbackApiAnswer.Lost;
        }
        catch (Exception error)
        {
            // The handler didn't expect this request: say so where the test sees it.
            return new(500, JsonSerializer.Serialize(new { title = $"{error.GetType().Name}: {error.Message}" }));
        }
    }

    public void Dispose()
    {
        _ended.Cancel();
        _server.Dispose();
    }
}
