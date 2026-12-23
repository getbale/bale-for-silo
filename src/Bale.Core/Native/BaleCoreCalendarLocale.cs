using System.Collections.Concurrent;
using System.Globalization;
using System.Runtime.InteropServices;

namespace Bale.Core.Native;

/// <summary>The fixed Calendar labels, numbered as <c>Label</c> in calendar_locale.rs.</summary>
internal enum CalendarLabel { Following, Trending, All, Today, Movie, Digital, Physical, Retry, SignedOut, Empty, Season }

/// <summary>The Calendar texts made from a date, numbered as <c>DateText</c> in calendar_locale.rs.</summary>
internal enum CalendarDateText { Day, FullDate, MonthYear, FullMonthYear, ShortMonth, FullMonth, Weekday }

/// <summary>
/// The Calendar's labels, dates and times (native/bale-core/src/calendar_locale.rs, abi_calendar_locale.rs). The strip,
/// the picker and every release read these, so each text is one call without JSON, and a culture's place in the
/// locale table is looked up once.
/// </summary>
internal static unsafe class BaleCoreCalendarLocale
{
    private const string Library = "bale_core";
    private const int RegionalClock = -2;
    /// <summary>Longer than any label or date; a longer text (a region's own AM/PM names) takes a second call.</summary>
    private const int BufferLength = 128;

    private static readonly ConcurrentDictionary<string, int> Indexes = new(StringComparer.Ordinal);

    private delegate int TextCall(char* output, nuint capacity);

    public static string Label(CalendarLabel label, CultureInfo culture)
    {
        int index = Index(culture);
        return Text((output, capacity) => bale_core_calendar_locale_label(index, (int)label, output, capacity))!;
    }

    public static string Date(CalendarDateText text, DateOnly date, CultureInfo culture)
    {
        int index = Index(culture);
        return Text((output, capacity) => bale_core_calendar_locale_date(index, (int)text, date.DayNumber, output, capacity))!;
    }

    public static bool YearFirst(CultureInfo culture) => bale_core_calendar_locale_year_first(Index(culture)) != 0;

    /// <summary>The time in the language's clock format; null when the region uses the other clock (12 or 24 hours).</summary>
    public static string? Time(TimeOnly time, CultureInfo culture)
    {
        int index = Index(culture);
        var format = culture.DateTimeFormat;
        byte twelveHour = Convert.ToByte(format.ShortTimePattern.Contains('h'));
        return Text((output, capacity) =>
        {
            fixed (char* am = format.AMDesignator)
            fixed (char* pm = format.PMDesignator)
            {
                return bale_core_calendar_locale_time(index, (uint)time.Hour, (uint)time.Minute, twelveHour,
                    am, (nuint)format.AMDesignator.Length, pm, (nuint)format.PMDesignator.Length, output, capacity);
            }
        });
    }

    /// <summary>The culture's place in the locale table, found by its name and then each parent's.</summary>
    internal static int Index(CultureInfo culture)
    {
        if (Indexes.TryGetValue(culture.Name, out int known)) return known;
        BaleCoreNative.EnsureLoaded();
        var names = new List<string>();
        for (var locale = culture; locale.Name.Length > 0; locale = locale.Parent) names.Add(locale.Name);
        var chain = string.Join('\0', names);
        fixed (char* pointer = chain)
        {
            int index = bale_core_calendar_locale_find(pointer, (nuint)chain.Length);
            return Indexes[culture.Name] = index >= 0 ? index : throw Failed();
        }
    }

    private static string? Text(TextCall call)
    {
        var buffer = stackalloc char[BufferLength];
        int length = call(buffer, BufferLength);
        if (length == RegionalClock) return null;
        if (length < 0) throw Failed();
        if (length <= BufferLength) return new string(buffer, 0, length);
        var longer = new char[length];
        fixed (char* pointer = longer)
            return call(pointer, (nuint)length) == length ? new string(longer) : throw Failed();
    }

    private static InvalidOperationException Failed() => new("bale_core rejected a Calendar text call.");

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_locale_find(char* names, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern byte bale_core_calendar_locale_year_first(int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_locale_label(int index, int label, char* output, nuint capacity);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_locale_date(int index, int text, int day, char* output, nuint capacity);
    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_calendar_locale_time(int index, uint hour, uint minute, byte regionalTwelveHour,
        char* am, nuint amLength, char* pm, nuint pmLength, char* output, nuint capacity);
}
