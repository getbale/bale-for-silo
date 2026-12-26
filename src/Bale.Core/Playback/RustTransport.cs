using System.Runtime.InteropServices;
using Bale.Core.Connection;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>The Rust media transport's shared HTTP agent (native/bale-core/src/http.rs).</summary>
public static class RustTransport
{
    /// <summary>
    /// Opens a spare pooled Rust connection to <paramref name="server"/>'s host in the background, via the
    /// public health route. The C# client's pool is kept warm by every API call; the Rust pool only by
    /// media, and a progressive remux's connection closes at each seek, so a playback start, a seek or a
    /// reconnect would otherwise pay TCP and TLS handshakes (~0.4 s at the console's 150 ms RTT). Idle
    /// connections live 60 s, as the C# handler's do. Never throws.
    /// </summary>
    public static unsafe void WarmConnection(Uri server)
    {
        try
        {
            BaleCoreNative.EnsureLoaded();
            var url = WarmUrl(server);
            fixed (byte* pointer = url) bale_core_http_warm(pointer, (nuint)url.Length);
        }
        catch (Exception)
        {
            // Only a head start; the next request still connects on its own.
        }
    }

    /// <summary>
    /// How many <see cref="WarmConnection"/> calls for <paramref name="server"/> have not finished: until 0,
    /// a warmed connection may not be back in the pool yet (the server has answered, the client not yet read it).
    /// </summary>
    internal static unsafe int WarmsInFlight(Uri server)
    {
        BaleCoreNative.EnsureLoaded();
        var url = WarmUrl(server);
        fixed (byte* pointer = url) return bale_core_http_warming(pointer, (nuint)url.Length);
    }

    private static byte[] WarmUrl(Uri server) => System.Text.Encoding.UTF8.GetBytes(NativeAddress.Of(new Uri(server, "/api/v1/health")));

    [DllImport("bale_native", ExactSpelling = true)] private static extern unsafe int bale_core_http_warming(byte* url, nuint length);
    [DllImport("bale_native", ExactSpelling = true)] private static extern unsafe int bale_core_http_warm(byte* url, nuint length);
}
