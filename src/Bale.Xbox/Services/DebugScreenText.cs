#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>Bounded, single-line debug output; kept free of UWP so Linux tests exercise the caps.</summary>
internal static class DebugScreenText
{
    internal static string Compact(string text, int maxLength = 160)
    {
        var line = string.Join(" ", text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));
        return line.Length <= maxLength ? line : line[..(maxLength - 3)] + "...";
    }
}
#endif
