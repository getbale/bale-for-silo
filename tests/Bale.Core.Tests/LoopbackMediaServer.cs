using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using System.Text;

namespace Bale.Core.Tests;

internal enum MediaFault { Status500, Truncate, WrongRange }

/// <summary>How the server answers one media request; null leaves that header out.</summary>
/// <param name="Sent">Body bytes sent; fewer than <paramref name="ContentLength"/> cuts the body and closes the connection.</param>
internal sealed record MediaAnswer(string? Range, string Status, string? ContentRange, long? ContentLength, long Sent);

/// <summary>A minimal HTTP/1.1 server with byte ranges, keep-alive and injectable faults.</summary>
internal sealed class LoopbackMediaServer : IDisposable
{
    private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
    private readonly CancellationTokenSource _stop = new();
    private readonly byte[] _payload;

    public LoopbackMediaServer(byte[] payload)
    {
        _payload = payload;
        _listener.Start();
        Uri = new Uri($"http://127.0.0.1:{((IPEndPoint)_listener.LocalEndpoint).Port}");
        _ = AcceptAsync();
    }

    public Uri Uri { get; }
    public bool IgnoreRanges { get; init; }
    /// <summary>Block requests never get a response, except the first block's: a stream opens with it.</summary>
    public bool StallBlockRequests { get; init; }
    /// <summary>Faults for the next ranged request starting at an offset, in order.</summary>
    public ConcurrentQueue<(long Start, MediaFault Fault)> Faults { get; } = new();
    public ConcurrentQueue<KeyValuePair<string, string>> Headers { get; } = new();
    /// <summary>The only bearer media requests accept, once set; others get 401.</summary>
    public volatile string? AcceptedBearer;
    /// <summary>The access token <c>/api/v2/auth/refresh</c> returns.</summary>
    public volatile string RefreshedBearer = "refreshed-access";
    public long RefreshExpiresIn { get; init; } = 3600;
    /// <summary>Requests without a Range (the progressive open) get 409.</summary>
    public bool RefuseUnranged { get; init; }
    /// <summary>Unranged bodies stop halfway and the connection closes.</summary>
    public bool TruncateUnranged { get; init; }
    /// <summary>Status lines (with extra headers) for the next ranged block requests, in order.</summary>
    public ConcurrentQueue<string> ScriptedBlockReplies { get; } = new();
    /// <summary>Named files (playlists, segments) by path; the function runs per request, so a playlist can grow.</summary>
    public ConcurrentDictionary<string, Func<byte[]>> Files { get; } = new();
    /// <summary>Status lines served instead of a named file, per path, in order.</summary>
    public ConcurrentDictionary<string, ConcurrentQueue<string>> FileReplies { get; } = new();
    /// <summary>Request targets (path and query) of named files served, in order.</summary>
    public ConcurrentQueue<string> FileRequests { get; } = new();
    /// <summary>Paths that never get a response.</summary>
    public ConcurrentBag<string> StallFiles { get; } = new();
    /// <summary>Status lines for the next unranged media requests (progressive opens), in order.</summary>
    public ConcurrentQueue<string> ScriptedUnrangedReplies { get; } = new();
    /// <summary>Awaited before a media request (its Range) is answered, to hold it back.</summary>
    public Func<string?, Task>? BeforeAnswer { get; init; }
    /// <summary>Changes the answer to a media request, numbered from 1 in arrival order.</summary>
    public Func<int, MediaAnswer, MediaAnswer>? ChangeAnswer { get; init; }
    private int _answers;
    /// <summary>Every request's arrival time (ms since start), target (path and query), range and headers.</summary>
    public ConcurrentQueue<(long Ms, string Target, string? Range, KeyValuePair<string, string>[] Headers)> Requests { get; } = new();
    private readonly System.Diagnostics.Stopwatch _clock = System.Diagnostics.Stopwatch.StartNew();
    /// <summary>Unranged bodies send this many bytes, then nothing more.</summary>
    public int? StallUnrangedAfter { get; init; }
    private int _refreshes, _rejections;
    private int _healthChecks;
    public int HealthChecks => Volatile.Read(ref _healthChecks);
    public int Refreshes => Volatile.Read(ref _refreshes);
    /// <summary>Media requests answered 401.</summary>
    public int Rejections => Volatile.Read(ref _rejections);
    private int _connections;
    /// <summary>TCP connections accepted so far.</summary>
    public int Connections => Volatile.Read(ref _connections);

    private async Task AcceptAsync()
    {
        try
        {
            while (!_stop.IsCancellationRequested)
            {
                var socket = await _listener.AcceptTcpClientAsync(_stop.Token);
                Interlocked.Increment(ref _connections);
                _ = ServeAsync(socket);
            }
        }
        catch (Exception) { }
    }

    private async Task ServeAsync(TcpClient socket)
    {
        using (socket)
        {
            var stream = socket.GetStream();
            var reader = new StreamReader(stream, Encoding.ASCII, false, 1024, leaveOpen: true);
            try
            {
                while (!_stop.IsCancellationRequested)
                {
                    var line = await reader.ReadLineAsync(_stop.Token);
                    if (string.IsNullOrEmpty(line)) return;
                    string? range = null, authorization = null;
                    var contentLength = 0;
                    var requestHeaders = new List<KeyValuePair<string, string>>();
                    string? header;
                    while (!string.IsNullOrEmpty(header = await reader.ReadLineAsync(_stop.Token)))
                    {
                        var colon = header.IndexOf(':');
                        var name = header[..colon].Trim().ToLowerInvariant();
                        var value = header[(colon + 1)..].Trim();
                        Headers.Enqueue(new(name, value));
                        requestHeaders.Add(new(name, value));
                        if (name == "range") range = value;
                        if (name == "authorization") authorization = value;
                        if (name == "content-length") contentLength = int.Parse(value);
                    }
                    if (contentLength > 0) await reader.ReadBlockAsync(new char[contentLength], _stop.Token);
                    Requests.Enqueue((_clock.ElapsedMilliseconds, line.Split(' ')[1], range, requestHeaders.ToArray()));
                    if (range is null && ScriptedUnrangedReplies.TryDequeue(out var unranged))
                    {
                        await WriteAsync(stream, $"HTTP/1.1 {unranged}\r\nContent-Length: 0\r\n\r\n");
                        continue;
                    }
                    if (range is not null && range.Contains('-') && !range.EndsWith('-') && ScriptedBlockReplies.TryDequeue(out var scripted))
                    {
                        await WriteAsync(stream, $"HTTP/1.1 {scripted}\r\nContent-Length: 0\r\n\r\n");
                        continue;
                    }
                    if (line.Contains("/api/v2/auth/refresh", StringComparison.Ordinal))
                    {
                        Interlocked.Increment(ref _refreshes);
                        var json = $$$"""{"access_token":"{{{RefreshedBearer}}}","refresh_token":"rt-{{{Refreshes}}}","expires_in":{{{RefreshExpiresIn}}}}""";
                        await WriteAsync(stream, $"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {json.Length}\r\n\r\n{json}");
                        continue;
                    }
                    if (line.Contains("/api/v1/health", StringComparison.Ordinal))
                    {
                        Interlocked.Increment(ref _healthChecks);
                        await WriteAsync(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 15\r\n\r\n{\"status\":\"ok\"}");
                        continue;
                    }
                    if (AcceptedBearer is { } accepted && authorization != $"Bearer {accepted}")
                    {
                        Interlocked.Increment(ref _rejections);
                        await WriteAsync(stream, "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n");
                        continue;
                    }
                    var path = line.Split(' ')[1].Split('?')[0];
                    if (FileReplies.TryGetValue(path, out var replies) && replies.TryDequeue(out var reply))
                    {
                        await WriteAsync(stream, $"HTTP/1.1 {reply}\r\nContent-Length: 0\r\n\r\n");
                        continue;
                    }
                    if (Files.TryGetValue(path, out var file))
                    {
                        var body = file();
                        FileRequests.Enqueue(line.Split(' ')[1]);
                        await WriteAsync(stream, $"HTTP/1.1 200 OK\r\nContent-Length: {body.Length}\r\n\r\n");
                        await stream.WriteAsync(body, _stop.Token);
                        continue;
                    }
                    if (StallFiles.Contains(path))
                    {
                        await Task.Delay(Timeout.Infinite, _stop.Token);
                    }
                    if (!await RespondAsync(stream, range)) return;
                }
            }
            catch (Exception) { }
        }
    }

    /// <returns>False when the connection must close.</returns>
    private async Task<bool> RespondAsync(NetworkStream stream, string? range)
    {
        long total = _payload.Length, start = 0, end = total - 1;
        var ranged = !IgnoreRanges && range is not null && range.StartsWith("bytes=", StringComparison.Ordinal);
        if (ranged)
        {
            var parts = range![6..].Split('-');
            if (parts[0].Length == 0) start = Math.Max(0, total - long.Parse(parts[1])); // The last bytes.
            else
            {
                start = long.Parse(parts[0]);
                if (parts[1].Length > 0) end = Math.Min(long.Parse(parts[1]), total - 1);
            }
            if (start > 0 && StallBlockRequests)
            {
                await Task.Delay(Timeout.Infinite, _stop.Token);
            }
        }
        if (range is null && RefuseUnranged)
        {
            await WriteAsync(stream, "HTTP/1.1 409 Conflict\r\nContent-Length: 0\r\n\r\n");
            return true;
        }
        var number = Interlocked.Increment(ref _answers);
        if (BeforeAnswer is { } before) await before(range).WaitAsync(_stop.Token);
        MediaFault? fault = null;
        if (ranged && Faults.TryPeek(out var next) && next.Start == start && Faults.TryDequeue(out next)) fault = next.Fault;
        if (fault == MediaFault.Status500)
        {
            await WriteAsync(stream, "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n");
            return true;
        }
        var length = end - start + 1;
        var reportedStart = fault == MediaFault.WrongRange ? start + 1 : start;
        var answer = new MediaAnswer(range, ranged ? "206 Partial Content" : "200 OK",
            ranged ? $"bytes {reportedStart}-{end}/{total}" : null, length, fault == MediaFault.Truncate ? length / 2 : length);
        if (ChangeAnswer is { } change) answer = change(number, answer);
        var head = new StringBuilder($"HTTP/1.1 {answer.Status}\r\n");
        if (answer.ContentRange is { } contentRange) head.Append($"Content-Range: {contentRange}\r\n");
        if (answer.ContentLength is { } contentLength) head.Append($"Content-Length: {contentLength}\r\n");
        head.Append("Content-Type: video/mp4\r\n\r\n");
        await WriteAsync(stream, head.ToString());
        if (!ranged && StallUnrangedAfter is { } stall)
        {
            await stream.WriteAsync(_payload.AsMemory(0, stall), _stop.Token);
            await Task.Delay(Timeout.Infinite, _stop.Token);
        }
        if (!ranged && TruncateUnranged)
        {
            await stream.WriteAsync(_payload.AsMemory(0, (int)(length / 2)), _stop.Token);
            return false;
        }
        await stream.WriteAsync(_payload.AsMemory((int)start, (int)answer.Sent), _stop.Token);
        // A body cut short, or one without a length, ends with its connection.
        return answer.Sent == answer.ContentLength;
    }

    private Task WriteAsync(NetworkStream stream, string text) => stream.WriteAsync(Encoding.ASCII.GetBytes(text), _stop.Token).AsTask();

    public void Dispose()
    {
        _stop.Cancel();
        _listener.Stop();
    }
}
