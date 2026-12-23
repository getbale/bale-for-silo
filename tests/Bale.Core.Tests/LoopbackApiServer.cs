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

/// <summary>
/// A Silo server on this machine for the calls that run in Rust, which a <see cref="StubHandler"/> can't answer. Rust asks
/// for several things at once, so the answer is chosen by request, not by order; null never answers.
/// </summary>
internal sealed class LoopbackApiServer : IDisposable
{
    private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
    private readonly CancellationTokenSource _stop = new();
    private readonly Func<LoopbackApiRequest, (int Status, string Json)?> _answer;
    private readonly ConcurrentQueue<LoopbackApiRequest> _requests = new();

    public LoopbackApiServer(Func<LoopbackApiRequest, (int Status, string Json)?> answer)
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
            try
            {
                var stream = client.GetStream();
                using var reader = new StreamReader(stream, Encoding.Latin1, leaveOpen: true);
                while (await reader.ReadLineAsync(_stop.Token) is { Length: > 0 } line)
                {
                    var headers = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                    while (await reader.ReadLineAsync(_stop.Token) is { Length: > 0 } header)
                    {
                        var colon = header.IndexOf(':');
                        headers[header[..colon]] = header[(colon + 1)..].Trim();
                    }
                    var body = new char[int.Parse(headers.GetValueOrDefault("Content-Length", "0"))];
                    if (body.Length > 0) await reader.ReadBlockAsync(body, _stop.Token);
                    var parts = line.Split(' ');
                    var request = new LoopbackApiRequest(parts[0], parts[1], headers, Encoding.UTF8.GetString(Encoding.Latin1.GetBytes(body)));
                    _requests.Enqueue(request);
                    if (Drops?.Invoke(request) == true) return;
                    if (Wait is { } wait) await wait(request).WaitAsync(_stop.Token);
                    if (_answer(request) is not { } answer)
                    {
                        await Task.Delay(Timeout.Infinite, _stop.Token);
                        return;
                    }
                    var json = Encoding.UTF8.GetBytes(answer.Json);
                    var type = Type?.Invoke(request) ?? (answer.Status >= 400 ? "application/problem+json" : "application/json");
                    string[] head = [$"HTTP/1.1 {answer.Status} Test", $"Content-Type: {type}", $"Content-Length: {json.Length}",
                        .. Headers?.Invoke(request) ?? []];
                    await stream.WriteAsync(Encoding.ASCII.GetBytes(string.Join("\r\n", head) + "\r\n\r\n"), _stop.Token);
                    await stream.WriteAsync(json, _stop.Token);
                }
            }
            catch (Exception) when (_stop.IsCancellationRequested) { }
            catch (IOException) { }
        }
    }

    public void Dispose()
    {
        _stop.Cancel();
        _listener.Stop();
    }
}
