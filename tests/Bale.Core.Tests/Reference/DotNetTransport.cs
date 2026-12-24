using System.Net.Sockets;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// .NET's own network code, which the C# classes ran on before native/bale-core/src/http_request.rs. It follows no redirects
/// (<see cref="SameServerRedirectHandler"/> on top does), and the tests' servers never compress an answer.
/// The comparisons count the requests and look at every header, so where the two have different habits this one has Rust's:
/// in the headers a request gets by itself, in what is sent again after a lost connection, and with a header nobody can send.
/// </summary>
internal sealed class DotNetTransport() : DelegatingHandler(new SocketsHttpHandler
{
    AllowAutoRedirect = false, UseProxy = false, ConnectCallback = ConnectAsync,
})
{
    /// <summary>Set on a request, a redirect is its answer: nobody learns where it goes.</summary>
    public static readonly HttpRequestOptionsKey<bool> KeepsRedirects = new("Bale.KeepsRedirects");

    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        if (!request.Headers.Contains("User-Agent")) request.Headers.Add("User-Agent", "Bale");
        if (!request.Headers.Contains("Accept-Encoding")) request.Headers.Add("Accept-Encoding", "br, gzip");
        // .NET would send a line break in a login as it is.
        if (request.Headers.NonValidated.Any(header => header.Value.ToString().Any(letter => letter is not ('\t' or >= ' ' and <= '~'))))
            throw new HttpRequestException("A header holds what no request can carry.");
        if (request.Content is { } content) await content.LoadIntoBufferAsync(cancellationToken);
        HttpResponseMessage response;
        try
        {
            response = await base.SendAsync(request, cancellationToken);
        }
        catch (HttpRequestException lost) when (lost.HttpRequestError == HttpRequestError.ResponseEnded
            && request.Method.Method is "GET" or "HEAD" or "PUT" or "DELETE")
        {
            response = await base.SendAsync(request, cancellationToken);
        }
        if (request.Options.TryGetValue(KeepsRedirects, out var keeps) && keeps) response.Headers.Location = null;
        return response;
    }

    private static async ValueTask<Stream> ConnectAsync(SocketsHttpConnectionContext context, CancellationToken cancellationToken)
    {
        var socket = new Socket(SocketType.Stream, ProtocolType.Tcp) { NoDelay = true };
        try
        {
            await socket.ConnectAsync(context.DnsEndPoint, cancellationToken);
            return new Connection(socket);
        }
        catch
        {
            socket.Dispose();
            throw;
        }
    }

    /// <summary>
    /// Fails when the server ends the connection instead of answering. At a plain end .NET would send whatever has no body up
    /// to three times more.
    /// </summary>
    private sealed class Connection(Socket socket) : NetworkStream(socket, ownsSocket: true)
    {
        private volatile bool _answered;

        public override ValueTask WriteAsync(ReadOnlyMemory<byte> buffer, CancellationToken cancellationToken = default)
        {
            _answered = false;
            return base.WriteAsync(buffer, cancellationToken);
        }

        public override async ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken cancellationToken = default)
        {
            var count = await base.ReadAsync(buffer, cancellationToken);
            if (count > 0) _answered = true;
            else if (!_answered && buffer.Length > 0) throw new HttpIOException(HttpRequestError.ResponseEnded);
            return count;
        }
    }
}
