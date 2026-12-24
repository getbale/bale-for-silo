using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using System.Text;

namespace Bale.Core.Tests;

internal sealed record LoopbackApiRequest(string Method, string Target, IReadOnlyDictionary<string, string> Headers, string Body)
{
    /// <summary>The target without its query.</summary>
    public string Path => Target.Split('?')[0];

    /// <summary>The query's parameters as "name=value", unescaped, in their order.</summary>
    public IEnumerable<string> Parameters => Target.Split('?').Skip(1).SelectMany(query => query.Split('&')).Select(Uri.UnescapeDataString);

    public Dictionary<string, string> Query => Parameters.Select(parameter => parameter.Split('=', 2)).ToDictionary(pair => pair[0], pair => pair[1]);

    public string? Bearer => Headers.GetValueOrDefault("Authorization") is { } value && value.StartsWith("Bearer ", StringComparison.Ordinal)
        ? value[7..] : null;
}

/// <param name="ContentType">Null sends none.</param>
internal sealed record LoopbackApiAnswer(int Status, string Body, string? ContentType)
{
    public LoopbackApiAnswer(int status, string json = "") : this(status, json, status >= 400 ? "application/problem+json" : "application/json") { }

    /// <summary>The server takes the request and closes the connection.</summary>
    public static LoopbackApiAnswer Lost { get; } = new(0);

    /// <summary>More headers, such as where a redirect goes.</summary>
    public (string Name, string Value)[] Headers { get; init; } = [];

    /// <summary>The connection ends after so many bytes of the body; null: it is whole.</summary>
    public int? CutAt { get; init; }

    public static implicit operator LoopbackApiAnswer(string json) => new(200, json);
}

/// <summary>
/// A Silo server on this machine for the calls that run in Rust, which a <see cref="StubHandler"/> can't answer. Rust asks
/// for several things at once, so the answer is chosen by request, not by order; null never answers.
/// </summary>
internal sealed class LoopbackApiServer : IDisposable
{
    private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
    private readonly CancellationTokenSource _stop = new();
    private readonly Func<LoopbackApiRequest, Task<LoopbackApiAnswer?>> _answer;
    private readonly ConcurrentQueue<LoopbackApiRequest> _requests = new();

    public LoopbackApiServer(Func<LoopbackApiRequest, (int Status, string Json)?> answer)
        : this(request => Task.FromResult(answer(request) is { } given ? new LoopbackApiAnswer(given.Status, given.Json) : null)) { }

    /// <summary>For answers that take their time or are more than a status and JSON.</summary>
    public static LoopbackApiServer Of(Func<LoopbackApiRequest, Task<LoopbackApiAnswer?>> answer) => new(answer);

    /// <summary>Gives the answers one after the other; a request after the last is refused with 418.</summary>
    public static LoopbackApiServer InOrder(params LoopbackApiAnswer[] answers)
    {
        var next = -1;
        return Of(_ => Task.FromResult<LoopbackApiAnswer?>(
            Interlocked.Increment(ref next) is var index && index < answers.Length ? answers[index] : new(418)));
    }

    private LoopbackApiServer(Func<LoopbackApiRequest, Task<LoopbackApiAnswer?>> answer)
    {
        _answer = answer;
        _listener.Start();
        Uri = new Uri($"http://127.0.0.1:{((IPEndPoint)_listener.LocalEndpoint).Port}/");
        _ = AcceptAsync();
    }

    public Uri Uri { get; }

    /// <summary>The header lines an answer has besides its own.</summary>
    public Func<LoopbackApiRequest, string[]>? Headers { get; init; }

    /// <summary>The content type of an answer that isn't the JSON of a Silo server; null: it is.</summary>
    public Func<LoopbackApiRequest, string?>? Type { get; init; }

    /// <summary>Whether the connection ends after a request instead of answering it.</summary>
    public Func<LoopbackApiRequest, bool>? Drops { get; init; }

    /// <summary>What the answer to a request waits for.</summary>
    public Func<LoopbackApiRequest, Task>? Wait { get; init; }

    /// <summary>Every request so far, in the order they arrived.</summary>
    public LoopbackApiRequest[] Requests => _requests.ToArray();

    private async Task AcceptAsync()
    {
        try
        {
            while (true) _ = ServeAsync(await _listener.AcceptTcpClientAsync(_stop.Token));
        }
        catch (Exception) when (_stop.IsCancellationRequested) { }
    }

    private async Task ServeAsync(TcpClient client)
    {
        using (client)
        {
            // Headers and body are two writes: without this the second waits 40 ms for the first one's acknowledgement.
            client.NoDelay = true;
            var answering = false;
            try
            {
                // It speaks no TLS: a greeting for that ends the connection.
                var first = new byte[1];
                if (await client.Client.ReceiveAsync(first, SocketFlags.Peek, _stop.Token) > 0 && first[0] == 0x16) return;
                var stream = client.GetStream();
                using var reader = new StreamReader(stream, Encoding.Latin1, leaveOpen: true);
                while (await reader.ReadLineAsync(_stop.Token) is { Length: > 0 } line)
                {
                    answering = true;
                    var headers = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                    while (await reader.ReadLineAsync(_stop.Token) is { Length: > 0 } header)
                    {
                        var colon = header.IndexOf(':');
                        var (name, value) = (header[..colon], header[(colon + 1)..].Trim());
                        headers[name] = headers.TryGetValue(name, out var before) ? $"{before}, {value}" : value;
                    }
                    var body = new char[int.Parse(headers.GetValueOrDefault("Content-Length", "0"))];
                    if (body.Length > 0) await reader.ReadBlockAsync(body, _stop.Token);
                    var parts = line.Split(' ');
                    var request = new LoopbackApiRequest(parts[0], parts[1], headers, Encoding.UTF8.GetString(Encoding.Latin1.GetBytes(body)));
                    _requests.Enqueue(request);
                    if (Drops?.Invoke(request) == true) return;
                    if (Wait is { } wait) await wait(request).WaitAsync(_stop.Token);
                    if (await _answer(request) is not { } answer)
                    {
                        await Task.Delay(Timeout.Infinite, _stop.Token);
                        return;
                    }
                    if (answer == LoopbackApiAnswer.Lost) return;
                    // These have no body, as from any real server: .NET would read one as the beginning of the next answer.
                    var content = answer.Status is 204 or 304 ? [] : Encoding.UTF8.GetBytes(answer.Body);
                    var head = new StringBuilder($"HTTP/1.1 {answer.Status} Test\r\nContent-Length: {content.Length}\r\n");
                    if ((Type?.Invoke(request) ?? answer.ContentType) is { } type) head.Append($"Content-Type: {type}\r\n");
                    foreach (var (name, value) in answer.Headers) head.Append($"{name}: {value}\r\n");
                    foreach (var more in Headers?.Invoke(request) ?? []) head.Append($"{more}\r\n");
                    await stream.WriteAsync(Encoding.ASCII.GetBytes(head.Append("\r\n").ToString()), _stop.Token);
                    await stream.WriteAsync(content.AsMemory(0, answer.CutAt ?? content.Length), _stop.Token);
                    if (answer.CutAt is not null) return;
                    answering = false;
                }
            }
            catch (Exception) when (_stop.IsCancellationRequested) { }
            catch (IOException) { }
            // Nobody waits for more: a reset instead of a goodbye. After a goodbye one side keeps its port for a minute, and the
            // tests that compare every answer make more connections in a minute than there are ports.
            if (!answering) client.LingerState = new LingerOption(true, 0);
        }
    }

    public void Dispose()
    {
        _stop.Cancel();
        _listener.Stop();
    }
}
