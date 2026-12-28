#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;

namespace Bale.Xbox.Services;

internal sealed partial class DebugServer
{
    private const string Library = "bale_native";
    private const string PlainText = "text/plain; charset=utf-8";

    private static DebugServer? s_server;

    /// <summary>Rust listens from now on (native/bale-native/src/debug_server), and asks here for what it has no answer to. UI thread.</summary>
    private unsafe void Listen()
    {
        s_server = this;
        bale_debug_server_start(&OnAsk, &ReadCollections);
    }

    /// <summary>What Rust holds the film's late pictures against (native/bale-native/src/debug_server/host.rs).</summary>
    [StructLayout(LayoutKind.Sequential)]
    private struct Collections
    {
        public long PauseTicks;
        public int Gen0, Gen1, Gen2, Reserved;
    }

    /// <summary>From any thread, often: it reads four numbers.</summary>
    [UnmanagedCallersOnly]
    private static unsafe void ReadCollections(Collections* now) => *now = new()
    {
        PauseTicks = GC.GetTotalPauseDuration().Ticks,
        Gen0 = GC.CollectionCount(0), Gen1 = GC.CollectionCount(1), Gen2 = GC.CollectionCount(2),
    };

    [UnmanagedCallersOnly]
    private static unsafe void OnAsk(ulong number, byte* request, nuint length)
    {
        // Nothing may be thrown back into Rust, and every question gets an answer.
        try
        {
            var json = Encoding.UTF8.GetString(request, checked((int)length));
            var server = s_server!;
            _ = Task.Run(() => server.AnswerAsync(number, json));
        }
        catch (Exception ex) { Answer(number, "500 Internal Server Error", PlainText, Encoding.UTF8.GetBytes(Failed(ex))); }
    }

    private async Task AnswerAsync(ulong number, string json)
    {
        string status, type = PlainText;
        byte[] body;
        try
        {
            using var request = JsonDocument.Parse(json);
            var method = request.RootElement.GetProperty("method").GetString()!;
            var path = request.RootElement.GetProperty("path").GetString()!;
            var query = request.RootElement.GetProperty("query").EnumerateObject().ToDictionary(pair => pair.Name, pair => pair.Value.GetString()!);
            // The audio tap's WAV is the one answer that isn't text (DebugServer.AudioTap.cs).
            if (await TryAudioTapWavAsync(method, path, query) is { } wav) (status, type, body) = wav;
            else
            {
                (status, var text) = await RouteAsync(method, path, query, request.RootElement.GetProperty("raw").GetString()!);
                body = Encoding.UTF8.GetBytes(text);
            }
        }
        catch (Exception ex) { (status, body) = ("500 Internal Server Error", Encoding.UTF8.GetBytes(Failed(ex))); }
        Answer(number, status, type, body);
    }

    /// <summary>A code only: parsing can fail on a query containing a stream grant.</summary>
    private static string Failed(Exception ex) => $"debug command failed hr=0x{unchecked((uint)ex.HResult):X8}\n";

    private static unsafe void Answer(ulong number, string status, string type, ReadOnlySpan<byte> body)
    {
        byte[] statusText = Encoding.UTF8.GetBytes(status), typeText = Encoding.UTF8.GetBytes(type);
        fixed (byte* first = statusText, second = typeText, third = body)
            bale_debug_server_answer(number, first, (nuint)statusText.Length, second, (nuint)typeText.Length, third, (nuint)body.Length);
    }

    [DllImport(Library, ExactSpelling = true)] private static extern unsafe void bale_debug_server_start(delegate* unmanaged<ulong, byte*, nuint, void> host, delegate* unmanaged<Collections*, void> collections);
    [DllImport(Library, ExactSpelling = true)] private static extern unsafe void bale_debug_server_answer(ulong number, byte* status, nuint statusLength, byte* type, nuint typeLength, byte* body, nuint bodyLength);
}
#endif
