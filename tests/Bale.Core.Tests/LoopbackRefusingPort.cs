using System.Net;
using System.Net.Sockets;

namespace Bale.Core.Tests;

/// <summary>
/// An address on this machine that refuses connections. It holds its port for as long as it is open: one that was only
/// closed again can become the server of another test.
/// </summary>
internal sealed class LoopbackRefusingPort : IDisposable
{
    private readonly Socket _port = new(AddressFamily.InterNetwork, SocketType.Stream, ProtocolType.Tcp);

    public LoopbackRefusingPort()
    {
        // It never listens.
        _port.Bind(new IPEndPoint(IPAddress.Loopback, 0));
        Uri = new Uri($"http://127.0.0.1:{((IPEndPoint)_port.LocalEndPoint!).Port}/");
    }

    public Uri Uri { get; }

    public void Dispose() => _port.Dispose();
}
