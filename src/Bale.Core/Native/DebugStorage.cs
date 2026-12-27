#if DEBUG_SERVER
namespace Bale.Core.Native;

/// <summary>
/// Debug only (<c>bale-debug.sh storage</c>): what is stored on this device, by name or name pattern, with types and lengths
/// and never a value (native/bale-core/src/app_storage/listing.rs).
/// </summary>
public static class DebugStorage
{
    public const string Usage = "usage: GET /storage\n";

    public static string List() =>
        BaleCoreNative.Call("storage.list", (string?)null, BaleCoreJson.Default.String, BaleCoreJson.Default.String);
}
#endif
