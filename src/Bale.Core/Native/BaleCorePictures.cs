using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Core.Native;

/// <summary>
/// The pictures' downloads and their folder on disk (native/bale-core/src/pictures.rs): one download per picture however
/// many ask for it, at most 16 per server, dropped connections retried, oldest files deleted above 512 MB. What asks for
/// one is Rust's; the app only says where the folder is.
/// </summary>
public static class BaleCorePictures
{
    /// <summary>Once per process, before anything else. False when the folder can't be used.</summary>
    public static unsafe bool Open(string folder)
    {
        BaleCoreNative.EnsureLoaded();
        var bytes = Encoding.UTF8.GetBytes(folder);
        fixed (byte* pointer = bytes) return bale_core_pictures_open(pointer, (nuint)bytes.Length) == 0;
    }

    /// <summary>Deletes the oldest files when the folder has grown too large, on a thread of its own.</summary>
    public static void Trim() => bale_core_pictures_trim();

#if DEBUG_SERVER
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

    [DllImport(Library, ExactSpelling = true)]
    private static unsafe extern int bale_core_pictures_stats(byte* output, nuint capacity);

    [DllImport(Library, ExactSpelling = true)]
    private static extern void bale_core_pictures_clear();
#endif

    private const string Library = "bale_native";

    [DllImport(Library, ExactSpelling = true)]
    private static unsafe extern int bale_core_pictures_open(byte* folder, nuint length);

    [DllImport(Library, ExactSpelling = true)]
    private static extern void bale_core_pictures_trim();
}
