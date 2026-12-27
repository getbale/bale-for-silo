using System.Collections.Concurrent;
using System.Globalization;
using System.Runtime.InteropServices;

namespace Bale.Core.Native;

/// <summary>Where a culture's language is in the Calendar's table of texts (native/bale-core/src/calendar_locale.rs), looked up once for each.</summary>
internal static unsafe class BaleCoreCalendarLocale
{
    private const string Library = "bale_native";

    private static readonly ConcurrentDictionary<string, int> Indexes = new(StringComparer.Ordinal);

    internal static int Index(CultureInfo culture)
    {
        if (Indexes.TryGetValue(culture.Name, out int known)) return known;
        BaleCoreNative.EnsureLoaded();
        var chain = string.Join('\0', Names(culture));
        fixed (char* pointer = chain)
        {
            int index = bale_core_calendar_locale_find(pointer, (nuint)chain.Length);
            return Indexes[culture.Name] = index >= 0 ? index : throw new InvalidOperationException("bale_core rejected a Calendar text call.");
        }
    }

    /// <summary>The culture's name, then each parent's.</summary>
    internal static IEnumerable<string> Names(CultureInfo culture)
    {
        for (var locale = culture; locale.Name.Length > 0; locale = locale.Parent) yield return locale.Name;
    }

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_locale_find(char* names, nuint length);
}
