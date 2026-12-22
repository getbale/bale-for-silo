using System.Net;
using System.Net.Sockets;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Connection;

/// <summary>
/// Sends requests through the native library (http_request.rs) in place of .NET's own network code. It never follows
/// redirects; <see cref="SameServerRedirectHandler"/> on top does. An answer is complete when it arrives and stays in
/// native memory, read through a stream: large managed arrays make the menus stutter.
/// </summary>
public sealed class RustHttpHandler : HttpMessageHandler
{
    private const string Library = "bale_core";
    /// <summary>
    /// Set on a request, this measures the download instead of keeping it (speed_test.rs): a 2xx answer's body is a
    /// <see cref="RustSpeedReport"/>.
    /// </summary>
    internal static readonly HttpRequestOptionsKey<RustSpeedTest> SpeedTest = new("Bale.SpeedTest");
    private readonly CookieContainer _cookies = new();

    /// <summary>Keeps cookies between this handler's requests, as .NET's handlers do.</summary>
    public bool UseCookies { get; init; } = true;

    /// <summary>The largest decoded answer. A larger one fails, or is cut with <see cref="TruncateBody"/>.</summary>
    public int MaxBodyBytes { get; init; } = 64 * 1024 * 1024;

    public bool TruncateBody { get; init; }

    /// <summary>
    /// When the native part gives up. Longer than HttpClient's own limit (100 s), so that one ends a slow request first
    /// and callers get its usual exception.
    /// </summary>
    public TimeSpan Timeout { get; init; } = TimeSpan.FromSeconds(110);

    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();
        var uri = request.RequestUri ?? throw new InvalidOperationException("The request needs an address.");
        var headers = HeaderPairs(request);
        if (UseCookies)
        {
            var cookies = _cookies.GetCookieHeader(uri);
            if (cookies.Length != 0)
            {
                if (request.Headers.TryGetValues("Cookie", out var supplied))
                {
                    headers.RemoveAll(pair => pair[0].Equals("Cookie", StringComparison.OrdinalIgnoreCase));
                    cookies = string.Join("; ", supplied.Append(cookies));
                }
                headers.Add(new[] { "Cookie", cookies });
            }
        }

        if (request.Content is { } unknown && unknown.Headers.ContentLength is null
            && !request.Headers.Contains("Transfer-Encoding"))
            headers.Add(new[] { "Transfer-Encoding", "chunked" });

        var body = request.Content is { } content
            ? await content.ReadAsByteArrayAsync(cancellationToken).ConfigureAwait(false)
            : Array.Empty<byte>();
        cancellationToken.ThrowIfCancellationRequested();
        request.Options.TryGetValue(SpeedTest, out var speedTest);
        var json = JsonSerializer.SerializeToUtf8Bytes(
            new RustHttpRequest(request.Method.Method, NativeAddress.Of(uri), headers,
                checked((ulong)Math.Ceiling(Timeout.TotalMilliseconds)), MaxBodyBytes, TruncateBody, speedTest),
            RustHttpJson.Default.RustHttpRequest);

        var completed = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        ExchangeHandle? exchange = Start(json, body, completed);
        try
        {
            try
            {
                await completed.Task.WaitAsync(cancellationToken).ConfigureAwait(false);
                cancellationToken.ThrowIfCancellationRequested();
            }
            catch (OperationCanceledException)
            {
                bale_core_http_cancel(exchange);
                throw new OperationCanceledException(cancellationToken);
            }

            var result = ReadResponse(exchange, request, uri);
            if (result.Content is StreamContent) exchange = null;
            return result;
        }
        finally
        {
            exchange?.Dispose();
        }
    }

    private static List<string[]> HeaderPairs(HttpRequestMessage request)
    {
        var pairs = new List<string[]>();
        // ToString joins several values as .NET sends them: with a space in User-Agent, with a comma elsewhere.
        foreach (var header in request.Headers.NonValidated)
            pairs.Add(new[] { header.Key, header.Value.ToString() });
        if (request.Content is { } content)
        {
            foreach (var header in content.Headers.NonValidated)
                pairs.Add(new[] { header.Key, header.Value.ToString() });
            if (!content.Headers.Contains("Content-Length") && content.Headers.ContentLength is { } length)
                pairs.Add(new[] { "Content-Length", length.ToString(System.Globalization.CultureInfo.InvariantCulture) });
        }
        return pairs;
    }

    private unsafe HttpResponseMessage ReadResponse(ExchangeHandle exchange, HttpRequestMessage request, Uri uri)
    {
        if (bale_core_http_response(exchange, out var view) != 0)
            throw new HttpRequestException("The native HTTP exchange did not provide a response.");
        if (view.Status == 0) throw Failure(view.Failure);
        var headers = JsonSerializer.Deserialize(new ReadOnlySpan<byte>(view.Headers, checked((int)view.HeadersLength)),
            RustHttpJson.Default.StringArrayArray) ?? Array.Empty<string[]>();

        var response = new HttpResponseMessage((HttpStatusCode)view.Status)
        {
            RequestMessage = request,
            Version = view.Version == 10 ? HttpVersion.Version10 : HttpVersion.Version11,
            Content = view.BodyLength == 0
                ? new ByteArrayContent(Array.Empty<byte>())
                : new StreamContent(new ResponseStream(exchange, (nint)view.Body, checked((long)view.BodyLength))),
        };
        try
        {
            foreach (var pair in headers)
            {
                if (!response.Headers.TryAddWithoutValidation(pair[0], pair[1]))
                    response.Content.Headers.TryAddWithoutValidation(pair[0], pair[1]);
                if (UseCookies && pair[0].Equals("Set-Cookie", StringComparison.OrdinalIgnoreCase))
                {
                    try { _cookies.SetCookies(uri, pair[1]); }
                    catch (CookieException) { /* A malformed cookie does not invalidate the response. */ }
                }
            }
            return response;
        }
        catch
        {
            response.Dispose();
            throw;
        }
    }

    /// <summary>The exception for http_request.rs's <c>Failure</c>.</summary>
    internal static HttpRequestException Failure(uint failure)
    {
        var socket = failure switch
        {
            2 => SocketError.TimedOut,
            4 => SocketError.HostNotFound,
            5 => SocketError.ConnectionRefused,
            6 => SocketError.NetworkUnreachable,
            _ => (SocketError?)null,
        };
        var error = failure switch
        {
            2 or 5 or 6 => HttpRequestError.ConnectionError,
            4 => HttpRequestError.NameResolutionError,
            7 => HttpRequestError.SecureConnectionError,
            8 => HttpRequestError.ResponseEnded,
            9 => HttpRequestError.ConfigurationLimitExceeded,
            _ => HttpRequestError.Unknown,
        };
        return new HttpRequestException(error, "The HTTP exchange failed.",
            socket is { } code ? new SocketException((int)code) : failure == 3 ? new TimeoutException() : null);
    }

    private static unsafe ExchangeHandle Start(byte[] json, byte[] body, TaskCompletionSource completion)
    {
        BaleCoreNative.EnsureLoaded();
        var callback = GCHandle.Alloc(completion);
        var started = false;
        try
        {
            fixed (byte* requestData = json, bodyData = body)
            {
                if (bale_core_http_start(requestData, (nuint)json.Length, bodyData, (nuint)body.Length,
                    &Complete, GCHandle.ToIntPtr(callback), out var exchange) != 0)
                    throw new HttpRequestException("The native HTTP exchange could not start.");
                started = true;
                return new ExchangeHandle(exchange);
            }
        }
        finally
        {
            if (!started) callback.Free();
        }
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static void Complete(nint context)
    {
        var callback = GCHandle.FromIntPtr(context);
        var completion = (TaskCompletionSource)callback.Target!;
        callback.Free();
        completion.TrySetResult();
    }

    private sealed class ExchangeHandle : SafeHandle
    {
        public ExchangeHandle(nint value) : base(0, ownsHandle: true) => SetHandle(value);

        public override bool IsInvalid => handle == 0;
        protected override bool ReleaseHandle()
        {
            bale_core_http_free(handle);
            return true;
        }
    }

    private sealed class ResponseBuffer : SafeBuffer
    {
        private readonly ExchangeHandle _exchange;

        public ResponseBuffer(ExchangeHandle exchange, nint address, long length) : base(ownsHandle: true)
        {
            _exchange = exchange;
            SetHandle(address);
            Initialize((ulong)length);
        }

        protected override bool ReleaseHandle()
        {
            _exchange.Dispose();
            return true;
        }
    }

    private sealed class ResponseStream : UnmanagedMemoryStream
    {
        private readonly ResponseBuffer _buffer;

        public ResponseStream(ExchangeHandle exchange, nint address, long length)
        {
            _buffer = new ResponseBuffer(exchange, address, length);
            Initialize(_buffer, 0, length, FileAccess.Read);
        }

        protected override void Dispose(bool disposing)
        {
            base.Dispose(disposing);
            if (disposing) _buffer.Dispose();
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private unsafe struct ResponseView
    {
        public ushort Status;
        public ushort Version;
        public uint Failure;
        public uint Truncated;
        public byte* Headers;
        public nuint HeadersLength;
        public byte* Body;
        public nuint BodyLength;
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_http_start(byte* json, nuint jsonLength, byte* body, nuint bodyLength,
        delegate* unmanaged[Cdecl]<nint, void> completion, nint context, out nint exchange);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_http_cancel(ExchangeHandle exchange);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern int bale_core_http_response(ExchangeHandle exchange, out ResponseView view);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_http_free(nint exchange);
}

internal sealed record RustHttpRequest(string Method, string Url, List<string[]> Headers,
    ulong TimeoutMs, int MaxBody, bool Truncate, RustSpeedTest? SpeedTest);

/// <summary>A test whose first byte takes longer than <paramref name="FirstByteMs"/> fails.</summary>
internal sealed record RustSpeedTest(bool Quick, int? TargetKbps, int FirstByteMs);

/// <summary>Without <paramref name="Result"/> the test measured nothing.</summary>
internal sealed record RustSpeedReport(ConnectionSpeedResult? Result, long[] WindowKbps);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(RustHttpRequest))]
[JsonSerializable(typeof(RustSpeedReport))]
[JsonSerializable(typeof(string[][]))]
internal sealed partial class RustHttpJson : JsonSerializerContext;
