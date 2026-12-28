#if DEBUG_SERVER
using System.Runtime.InteropServices;

namespace Bale.Core.Native;

/// <summary>
/// The pictures' downloads and their folder on disk (native/bale-core/src/pictures.rs), as the debug server measures them.
/// </summary>
public static class BaleCorePictures
{
    // The native snapshot is bounded to 500 entries. A larger buffer is only needed if that format changes.
    public static unsafe byte[]? Stats()
    {
        var bytes = new byte[64 * 1024];
        fixed (byte* output = bytes)
        {
            var length = bale_core_pictures_stats(output, (nuint)bytes.Length);
            return length > 0 && length <= bytes.Length ? bytes[..length] : null;
        }
    }

    public static void Clear() => bale_core_pictures_clear();

    private const string Library = "bale_native";

    [DllImport(Library, ExactSpelling = true)]
    private static unsafe extern int bale_core_pictures_stats(byte* output, nuint capacity);

    [DllImport(Library, ExactSpelling = true)]
    private static extern void bale_core_pictures_clear();
}
#endif
