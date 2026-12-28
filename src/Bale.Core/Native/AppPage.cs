using System.Buffers;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>
/// A page whose logic is Rust (native/bale-app; native/bale-native/src/app_abi), by its number: what the host tells it and takes
/// from it. Which pages there are is Rust's to know; what is said to one that is gone goes nowhere. For the UI thread. Only on
/// Windows, like the pages.
/// </summary>
public sealed class AppPage(ulong id)
{
    private const string Library = "bale_native";

    public ulong Id => id;

    /// <summary>
    /// Tells the page what happened (host.rs's <c>Told</c>). It ignores what comes while it is not on screen, and logs what it
    /// doesn't know.
    /// </summary>
    /// <param name="write">Writes the event's members.</param>
    public unsafe void Tell(string what, Action<Utf8JsonWriter>? write = null)
    {
        var told = Told(what, write);
        fixed (byte* json = told) _ = bale_app_tell(Id, json, (nuint)told.Length);
    }

    internal static byte[] Told(string what, Action<Utf8JsonWriter>? write = null) => Json(json =>
    {
        json.WriteString("event", what);
        write?.Invoke(json);
    });

    private static byte[] Json(Action<Utf8JsonWriter> write)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            write(json);
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_app_tell(ulong page, byte* json, nuint length);
}
