#if DEBUG_SERVER
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;

namespace Bale.Xbox.Services;

/// <summary>
/// GET /suboverlay?events=N: the last N image subtitle events the overlay's bitmap sink received since the
/// last bind, oldest first, with totals (bale_gpu.dll's bale_sub_debug_bitmap_events, a ring of 500 that
/// only debug-probes DLLs record). Source times as pushed; no pixels.
/// </summary>
internal static unsafe class DebugSubtitleEvents
{
    internal const int DefaultCount = 50;
    internal const int MaxCount = 500;
    private const int ReportBytes = 128 * 1024;

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern uint bale_sub_debug_bitmap_events(uint count, byte* report, uint reportCapacity);

    /// <summary>An empty value takes the default; otherwise 1..<see cref="MaxCount"/>, digits only.</summary>
    internal static bool TryParseCount(string? value, out int count)
    {
        count = DefaultCount;
        if (string.IsNullOrEmpty(value)) return true;
        return value.Length <= 3 && int.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out count)
            && count is >= 1 and <= MaxCount;
    }

    internal static (string Status, string Body) Read(int count)
    {
        try
        {
            var buffer = new byte[ReportBytes];
            uint written;
            fixed (byte* report = buffer) written = bale_sub_debug_bitmap_events((uint)count, report, (uint)buffer.Length);
            return ("200 OK", Encoding.UTF8.GetString(buffer, 0, (int)Math.Min(written, (uint)buffer.Length)));
        }
        catch (EntryPointNotFoundException) { return ("501 Not Implemented", "bale_gpu.dll has no bitmap event log (needs a debug-probes build)\n"); }
        catch (Exception ex) { return ("500 Internal Server Error", $"bitmap events failed hr=0x{unchecked((uint)ex.HResult):X8}\n"); }
    }
}
#endif
