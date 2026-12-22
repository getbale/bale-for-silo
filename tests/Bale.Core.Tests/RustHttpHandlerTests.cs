using System.IO.Compression;
using System.Net;
using System.Net.Sockets;
using System.Text;
using Bale.Core.Connection;
using Xunit;

namespace Bale.Core.Tests;

public sealed class RustHttpHandlerTests
{
    [Theory]
    [InlineData("GET", false)]
    [InlineData("GET", true)]
    [InlineData("HEAD", false)]
    [InlineData("HEAD", true)]
    [InlineData("POST", false)]
    [InlineData("POST", true)]
    [InlineData("PUT", false)]
    [InlineData("PUT", true)]
    [InlineData("PATCH", false)]
    [InlineData("PATCH", true)]
    [InlineData("DELETE", false)]
    [InlineData("DELETE", true)]
    [InlineData("OPTIONS", false)]
    [InlineData("OPTIONS", true)]
    public async Task MethodAndBodyMatch(string method, bool sendBody)
    {
        var managed = await SendAsync(false, method, sendBody);
        var native = await SendAsync(true, method, sendBody);
        Assert.Equal(managed, native);

        static async Task<(string Line, string Body, string Length)> SendAsync(bool rust, string method, bool sendBody)
        {
            await using var server = new Recorder("HTTP/1.1 204 No Content\r\n\r\n", [], 1);
            using var client = new HttpClient(Handler(rust));
            using var request = new HttpRequestMessage(new HttpMethod(method), server.Uri);
            if (sendBody) request.Content = new ByteArrayContent("request"u8.ToArray());
            using var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead);
            Assert.Equal(HttpStatusCode.NoContent, response.StatusCode);
            Assert.Equal(HttpVersion.Version11, response.Version);
            Assert.Same(request, response.RequestMessage);
            var recorded = Assert.Single(await server.Requests);
            // ureq supplies Bale when the caller did not set User-Agent.
            Assert.Equal(rust ? "Bale" : "", recorded.Header("User-Agent"));
            Assert.Equal(new[] { "br", "gzip" }, recorded.Header("Accept-Encoding").Split(',', StringSplitOptions.TrimEntries).Order());
            return (recorded.Line, recorded.Body, recorded.Header("Content-Length"));
        }
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public async Task ConsecutiveResponsesReuseConnectionAndSendCookies(bool rust, bool gzip)
    {
        var wire = "answer"u8.ToArray();
        if (gzip)
        {
            using var encoded = new MemoryStream();
            using (var stream = new GZipStream(encoded, CompressionMode.Compress, leaveOpen: true))
                await stream.WriteAsync(wire);
            wire = encoded.ToArray();
        }
        var encoding = gzip ? "Content-Encoding: gzip\r\n" : "";
        await using var server = new Recorder($"HTTP/1.1 200 OK\r\nContent-Length: {wire.Length}\r\n{encoding}"
            + "Content-Type: text/plain\r\nSet-Cookie: session=1; Path=/\r\nX-Label: café\r\nX-Label: autre\r\n\r\n", wire, 2);
        using var client = new HttpClient(Handler(rust));
        for (var i = 0; i < 2; i++)
        {
            using var response = await client.GetAsync(server.Uri, HttpCompletionOption.ResponseHeadersRead);
            Assert.Equal("answer", await response.Content.ReadAsStringAsync());
            Assert.Equal("text/plain", response.Content.Headers.ContentType?.MediaType);
            Assert.Equal(new[] { "café", "autre" }, response.Headers.GetValues("X-Label"));
            Assert.Empty(response.Content.Headers.ContentEncoding);
        }
        var records = await server.Requests;
        Assert.Equal(records[0].Connection, records[1].Connection);
        Assert.Equal("", records[0].Header("Cookie"));
        Assert.Equal("session=1", records[1].Header("Cookie"));
    }

    [Fact]
    public async Task HeadersWithSeveralValuesMatch()
    {
        var managed = await SendAsync(false);
        var native = await SendAsync(true);
        Assert.Equal(managed, native);
        Assert.Equal("Bale/1.0 (Test)", native.UserAgent);

        static async Task<(string UserAgent, string Accept, string Type, string Custom)> SendAsync(bool rust)
        {
            await using var server = new Recorder("HTTP/1.1 204 No Content\r\n\r\n", [], 1);
            using var client = new HttpClient(Handler(rust));
            using var request = new HttpRequestMessage(HttpMethod.Post, server.Uri) { Content = new StringContent("{}", Encoding.UTF8, "application/json") };
            request.Headers.UserAgent.ParseAdd("Bale/1.0 (Test)");
            request.Headers.Accept.ParseAdd("application/json;q=0.9, text/plain");
            request.Headers.TryAddWithoutValidation("X-Custom", "one");
            request.Headers.TryAddWithoutValidation("X-Custom", "two");
            using var response = await client.SendAsync(request);
            var recorded = Assert.Single(await server.Requests);
            return (recorded.Header("User-Agent"), recorded.Header("Accept"), recorded.Header("Content-Type"), recorded.Header("X-Custom"));
        }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task RefusedPortMatches(bool rust)
    {
        using var socket = new Socket(AddressFamily.InterNetwork, SocketType.Stream, ProtocolType.Tcp);
        socket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
        using var client = new HttpClient(Handler(rust));
        var error = await Assert.ThrowsAsync<HttpRequestException>(() =>
            client.GetAsync($"http://127.0.0.1:{((IPEndPoint)socket.LocalEndPoint!).Port}/"));
        Assert.Equal(HttpRequestError.ConnectionError, error.HttpRequestError);
        Assert.Equal(SocketError.ConnectionRefused, Assert.IsType<SocketException>(error.InnerException).SocketErrorCode);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task UnknownLengthRequestAndChunkedResponse(bool rust)
    {
        await using var server = new Recorder("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n",
            "6\r\nanswer\r\n0\r\n\r\n"u8.ToArray(), 1);
        using var client = new HttpClient(Handler(rust));
        using var request = new HttpRequestMessage(HttpMethod.Post, server.Uri) { Content = new UnknownLengthContent() };
        using var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead);
        Assert.Equal("answer", await response.Content.ReadAsStringAsync());
        var recorded = Assert.Single(await server.Requests);
        Assert.Equal("chunked", recorded.Header("Transfer-Encoding"));
        Assert.Equal("request", recorded.Body);
    }

    [Theory]
    [InlineData(false, "HEAD", "200 OK")]
    [InlineData(true, "HEAD", "200 OK")]
    [InlineData(false, "GET", "304 Not Modified")]
    [InlineData(true, "GET", "304 Not Modified")]
    public async Task HeadAndNotModifiedPreserveAdvertisedLength(bool rust, string method, string status)
    {
        await using var server = new Recorder($"HTTP/1.1 {status}\r\nContent-Length: 123\r\n\r\n", [], 1);
        using var client = new HttpClient(Handler(rust));
        using var request = new HttpRequestMessage(new HttpMethod(method), server.Uri);
        using var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead);
        Assert.Equal(123, response.Content.Headers.ContentLength);
        Assert.Empty(await response.Content.ReadAsByteArrayAsync());
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task CutBodyReportsResponseEnded(bool rust)
    {
        await using var server = new Recorder("HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\n", "cut"u8.ToArray(), 1);
        using var client = new HttpClient(Handler(rust));
        var error = await Assert.ThrowsAsync<HttpRequestException>(() => client.GetAsync(server.Uri));
        // SocketsHttpHandler detects the cut as HttpClient buffers the content. Rust detects it
        // before publishing a response, including for callers that ask for headers first.
        var reported = error.InnerException is HttpIOException bodyError ? bodyError.HttpRequestError : error.HttpRequestError;
        Assert.Equal(HttpRequestError.ResponseEnded, reported);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task CancellationBeforeDuringAndAfterExchange(bool rust)
    {
        var seen = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var release = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        await using var server = new Recorder("HTTP/1.1 204 No Content\r\n\r\n", [], 1, async ct =>
        {
            seen.TrySetResult();
            await release.Task.WaitAsync(ct);
        });
        using var client = new HttpMessageInvoker(Handler(rust));
        using var cancelled = new CancellationTokenSource();
        cancelled.Cancel();
        using (var request = new HttpRequestMessage(HttpMethod.Get, server.Uri))
            await Assert.ThrowsAnyAsync<OperationCanceledException>(() => client.SendAsync(request, cancelled.Token));

        using var ongoing = new CancellationTokenSource();
        using var active = new HttpRequestMessage(HttpMethod.Get, server.Uri);
        var pending = client.SendAsync(active, ongoing.Token);
        await seen.Task.WaitAsync(TimeSpan.FromSeconds(5));
        ongoing.Cancel();
        var error = await Assert.ThrowsAnyAsync<OperationCanceledException>(() => pending.WaitAsync(TimeSpan.FromSeconds(5)));
        Assert.Equal(ongoing.Token, error.CancellationToken);
        release.TrySetResult();
        Assert.Single(await server.Requests);

        await using var completed = new Recorder("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n", "ok"u8.ToArray(), 1);
        using var after = new CancellationTokenSource();
        using var final = new HttpRequestMessage(HttpMethod.Get, completed.Uri);
        using var response = await client.SendAsync(final, after.Token);
        // Read before cancelling: the sockets response may still need the network even after
        // SendAsync returned. The completed send itself stays successful with both handlers.
        Assert.Equal("ok", await response.Content.ReadAsStringAsync());
        after.Cancel();
        Assert.Equal(HttpStatusCode.OK, response.StatusCode);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task UnknownHostMatches(bool rust)
    {
        using var client = new HttpClient(Handler(rust));
        var error = await Assert.ThrowsAsync<HttpRequestException>(() => client.GetAsync("http://bale-test.invalid/"));
        Assert.Equal(HttpRequestError.NameResolutionError, error.HttpRequestError);
        Assert.Equal(SocketError.HostNotFound, Assert.IsType<SocketException>(error.InnerException).SocketErrorCode);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task DroppedConnectionReportsResponseEnded(bool rust)
    {
        // SocketsHttpHandler may retry one more time than Rust. Let each client finish
        // its own retry sequence while the recorder keeps accepting connections.
        await using var server = new Recorder("", [], 10);
        using var client = new HttpClient(Handler(rust));
        var error = await Assert.ThrowsAsync<HttpRequestException>(() => client.GetAsync(server.Uri));
        Assert.Equal(HttpRequestError.ResponseEnded, error.HttpRequestError);
    }

    private sealed class UnknownLengthContent : HttpContent
    {
        protected override bool TryComputeLength(out long length)
        {
            length = 0;
            return false;
        }

        protected override Task SerializeToStreamAsync(Stream stream, TransportContext? context) =>
            stream.WriteAsync("request"u8.ToArray()).AsTask();
    }

    private static HttpMessageHandler Handler(bool rust) => rust ? new RustHttpHandler() : new SocketsHttpHandler
    {
        AutomaticDecompression = DecompressionMethods.Brotli | DecompressionMethods.GZip,
        ResponseHeaderEncodingSelector = (_, _) => Encoding.Latin1,
        AllowAutoRedirect = false,
        UseProxy = false,
    };

    private sealed record Recorded(int Connection, string Line, Dictionary<string, string> Headers, string Body)
    {
        public string Header(string name) => Headers.GetValueOrDefault(name, "");
    }

    private sealed class Recorder : IAsyncDisposable
    {
        private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
        private readonly CancellationTokenSource _stop = new(TimeSpan.FromSeconds(10));

        public Recorder(string head, byte[] body, int count, Func<CancellationToken, Task>? beforeAnswer = null)
        {
            _listener.Start();
            Uri = new Uri($"http://127.0.0.1:{((IPEndPoint)_listener.LocalEndpoint).Port}/test?q=1");
            Requests = RunAsync(Encoding.Latin1.GetBytes(head), body, count, beforeAnswer);
        }

        public Uri Uri { get; }
        public Task<List<Recorded>> Requests { get; }

        private async Task<List<Recorded>> RunAsync(byte[] head, byte[] body, int count, Func<CancellationToken, Task>? beforeAnswer)
        {
            var results = new List<Recorded>();
            for (var connection = 1; results.Count < count; connection++)
            {
                using var socket = await _listener.AcceptTcpClientAsync(_stop.Token);
                using var stream = socket.GetStream();
                using var input = new StreamReader(stream, Encoding.Latin1, leaveOpen: true);
                while (results.Count < count && await input.ReadLineAsync(_stop.Token) is { Length: > 0 } line)
                {
                    var headers = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                    while (await input.ReadLineAsync(_stop.Token) is { Length: > 0 } header)
                    {
                        var colon = header.IndexOf(':');
                        var key = header[..colon];
                        var value = header[(colon + 1)..].Trim();
                        headers[key] = headers.TryGetValue(key, out var previous) ? previous + ", " + value : value;
                    }

                    var payload = new StringBuilder();
                    if (headers.GetValueOrDefault("Transfer-Encoding") == "chunked")
                    {
                        while (await input.ReadLineAsync(_stop.Token) is { } sizeLine)
                        {
                            var size = Convert.ToInt32(sizeLine, 16);
                            var chunk = new char[size];
                            await input.ReadBlockAsync(chunk, _stop.Token);
                            await input.ReadLineAsync(_stop.Token);
                            if (size == 0) break;
                            payload.Append(chunk);
                        }
                    }
                    // StreamReader waits for more input even when asked for nothing.
                    else if (int.TryParse(headers.GetValueOrDefault("Content-Length"), out var length) && length > 0)
                    {
                        var data = new char[length];
                        await input.ReadBlockAsync(data, _stop.Token);
                        payload.Append(data);
                    }
                    results.Add(new Recorded(connection, line, headers, payload.ToString()));
                    if (beforeAnswer is not null) await beforeAnswer(_stop.Token);
                    if (head.Length == 0) break;
                    try
                    {
                        await stream.WriteAsync(head, _stop.Token);
                        await stream.WriteAsync(body, _stop.Token);
                    }
                    catch (IOException) when (beforeAnswer is not null)
                    {
                        // The cancellation test releases the server after cancelling the client.
                        break;
                    }
                }
            }
            return results;
        }

        public async ValueTask DisposeAsync()
        {
            await _stop.CancelAsync();
            _listener.Stop();
            try { await Requests; }
            catch (OperationCanceledException) { }
            catch (SocketException) when (_stop.IsCancellationRequested) { }
            _stop.Dispose();
        }
    }
}
