#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>What `navlog` tells, which Rust keeps (native/bale-app/src/debug_server/history.rs). Callers supply identities, never screen text or raw requests.</summary>
internal static unsafe class DebugNavigationHistory
{
    private const string Library = "bale_native";

    // A final allowlist protects against URLs/tokens arriving in route parameters or control names.
    internal static string Identity(string? value) => DebugNavigationRequest.IsId(value) ? value! : "redacted";

    internal static void Add(string kind, string detail)
    {
        byte[] kindText = Encoding.UTF8.GetBytes(kind), detailText = Encoding.UTF8.GetBytes(detail);
        fixed (byte* first = kindText, second = detailText)
            bale_debug_server_note(first, (nuint)kindText.Length, second, (nuint)detailText.Length);
    }

    [DllImport(Library, ExactSpelling = true)] private static extern void bale_debug_server_note(byte* kind, nuint kindLength, byte* detail, nuint detailLength);
}
#endif
