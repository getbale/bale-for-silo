#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>What `navlog` tells, which Rust keeps (native/bale-app/src/debug_server/history.rs). Callers supply identities, never screen text or raw requests.</summary>
internal static unsafe class DebugNavigationHistory
{
    private const string Library = "bale_native";
    internal const int Capacity = 200;

    // A final allowlist protects against URLs/tokens arriving in route parameters or control names.
    internal static string Identity(string? value) => DebugNavigationRequest.IsId(value) ? value! : "redacted";

    internal static void Add(string kind, string detail)
    {
        byte[] kindText = Encoding.UTF8.GetBytes(kind), detailText = Encoding.UTF8.GetBytes(detail);
        fixed (byte* first = kindText, second = detailText)
            bale_debug_server_note(first, (nuint)kindText.Length, second, (nuint)detailText.Length);
    }

    internal static string Last(int count) => Read((byte** text, nuint* length) => bale_debug_server_notes((nuint)count, text, length));

    /// <summary>The number to ask from next, then the log's lines after <paramref name="since"/>.</summary>
    internal static string Log(long since) => Read((byte** text, nuint* length) => bale_debug_server_log(since, text, length));

    private delegate int Reader(byte** text, nuint* length);

    private static string Read(Reader read)
    {
        byte* text = null;
        nuint length = 0;
        Marshal.ThrowExceptionForHR(read(&text, &length));
        try { return Encoding.UTF8.GetString(text, checked((int)length)); }
        finally { bale_ui_free(text, length); }
    }

    [DllImport(Library, ExactSpelling = true)] private static extern void bale_debug_server_note(byte* kind, nuint kindLength, byte* detail, nuint detailLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_debug_server_notes(nuint count, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_debug_server_log(long since, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
}
#endif
