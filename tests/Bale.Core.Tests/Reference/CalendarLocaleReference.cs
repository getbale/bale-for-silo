using System.Globalization;
using System.Text.RegularExpressions;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Tests.Reference;

/// <summary>C# original of slice 23 (docs/rust-port.md, Browse/CalendarLocale.cs) kept for differential testing.</summary>
internal static partial class ReferenceCalendarLocale
{
    internal sealed record Copy(string? Following, string? Trending, string? All, string? Today, string? Movie,
        string? Retry, string? SignedOut,
        string Digital, string Physical, string Empty, string MonthYear, string FullMonthYear, string Day, string EmptyDate, string Clock,
        string[] ShortMonths, string[] FullMonths, string[] StandaloneShortMonths, string[] StandaloneFullMonths,
        string[] ShortWeekdays, string[] FullWeekdays);

    private static Copy Get(CultureInfo culture)
    {
        for (var locale = culture; locale.Name.Length > 0; locale = locale.Parent)
        {
            if (Locales.TryGetValue(locale.Name, out var copy)) return copy;
        }
        return Locales["en"];
    }

    public static string Filter(CalendarFilter filter, CultureInfo culture)
    {
        string? Label(Copy copy) => filter switch
        {
            CalendarFilter.Following => copy.Following,
            CalendarFilter.Trending => copy.Trending,
            _ => copy.All,
        };
        return Label(Get(culture)) ?? Label(Locales["en"])!;
    }

    public static string Today(CultureInfo culture) => Get(culture).Today ?? Locales["en"].Today!;

    public static string Retry(CultureInfo culture) => Get(culture).Retry ?? Locales["en"].Retry!;
    public static string SignedOut(CultureInfo culture) => Get(culture).SignedOut ?? Locales["en"].SignedOut!;

    public static string Movie(CalendarItem item, CultureInfo culture)
    {
        var copy = Get(culture);
        if (item.Badges.Contains("DIGITAL")) return copy.Digital;
        if (item.Badges.Contains("PHYSICAL")) return copy.Physical;
        return copy.Movie ?? Locales["en"].Movie!;
    }

    /// <summary>The line under a release's title: an episode's code or a premiering season, with the time it airs; a movie's release kind.</summary>
    public static string Caption(CalendarItem item, CultureInfo culture)
    {
        if (item.Type == "movie") return Movie(item, culture);
        var release = item switch
        {
            { IsEpisode: true, EpisodeNumber: { } episode } => EpisodeCode.Format(item.SeasonNumber, episode),
            { IsSeasonPremiere: true, SeasonNumber: { } season } => Season(season, culture),
            _ => null,
        };
        return string.Join(" · ", new[] { release, item.AirTime }.Where(text => !string.IsNullOrEmpty(text)));
    }

    /// <summary>This label is younger than the table here.</summary>
    private static string Season(long number, CultureInfo culture) => BaleCoreCalendarLocale.Label(CalendarLabel.Season, culture)
        .Replace("{season}", number.ToString(CultureInfo.InvariantCulture), StringComparison.Ordinal);

    public static string Empty(CultureInfo culture) => Get(culture).Empty;
    public static string Day(DateOnly date, CultureInfo culture) => Format(date, Get(culture).Day, culture);
    public static string FullDate(DateOnly date, CultureInfo culture) => Format(date, Get(culture).EmptyDate, culture);
    public static string MonthYear(DateOnly date, CultureInfo culture, bool full = false) =>
        Format(date, full ? Get(culture).FullMonthYear : Get(culture).MonthYear, culture);
    public static string FullMonth(DateOnly date, CultureInfo culture) => Get(culture).StandaloneFullMonths[date.Month - 1];
    /// <summary>The language writes the year before the month.</summary>
    public static bool YearFirst(CultureInfo culture) => Get(culture).FullMonthYear.StartsWith("{y", StringComparison.Ordinal);
    public static string Month(DateOnly date, CultureInfo culture) => Get(culture).StandaloneShortMonths[date.Month - 1];
    public static string Weekday(DateOnly date, CultureInfo culture) =>
        Get(culture).ShortWeekdays[((int)date.DayOfWeek + 6) % 7];

    internal static string Time(TimeOnly time, CultureInfo culture)
    {
        var clock = Get(culture).Clock;
        bool regionalTwelveHour = culture.DateTimeFormat.ShortTimePattern.Contains('h');
        if (regionalTwelveHour != (clock.Contains("{h", StringComparison.Ordinal) || clock.Contains("{K", StringComparison.Ordinal)))
            return time.ToString("t", culture);

        return Field().Replace(clock, match => match.Groups[1].Value switch
        {
            "h" or "hh" => Number((time.Hour + 11) % 12 + 1, match),
            "H" or "HH" => Number(time.Hour, match),
            "K" or "KK" => Number(time.Hour % 12, match),
            "k" or "kk" => Number((time.Hour + 23) % 24 + 1, match),
            "m" or "mm" => Number(time.Minute, match),
            "a" or "b" or "B" => time.Hour < 12 ? culture.DateTimeFormat.AMDesignator : culture.DateTimeFormat.PMDesignator,
            _ => match.Value,
        });
    }

    private static string Number(int value, Match field) =>
        value.ToString(field.Groups[1].Length == 2 ? "00" : "0", CultureInfo.InvariantCulture);

    private static string Format(DateOnly date, string pattern, CultureInfo culture)
    {
        var copy = Get(culture);
        int month = date.Month - 1;
        return Field().Replace(pattern, match => match.Groups[1].Value switch
        {
            "y" => date.Year.ToString(culture),
            "d" => date.Day.ToString(culture),
            "dd" => date.Day.ToString("00", culture),
            "M" or "L" => date.Month.ToString(culture),
            "MM" or "LL" => date.Month.ToString("00", culture),
            "MMM" => copy.ShortMonths[month],
            "MMMM" => copy.FullMonths[month],
            "LLL" => copy.StandaloneShortMonths[month],
            "LLLL" => copy.StandaloneFullMonths[month],
            "ccc" => copy.ShortWeekdays[((int)date.DayOfWeek + 6) % 7],
            "EEEE" => copy.FullWeekdays[((int)date.DayOfWeek + 6) % 7],
            _ => match.Value,
        });
    }

    [GeneratedRegex(@"\{([A-Za-z]+)\}", RegexOptions.CultureInvariant)]
    private static partial Regex Field();
}
