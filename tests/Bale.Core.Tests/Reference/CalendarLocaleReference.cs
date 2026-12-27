using System.Globalization;
using System.Text.RegularExpressions;
using Bale.Core.Browse;
using Bale.Core.Detail;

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
    private static string Season(long number, CultureInfo culture) => CalendarLocaleRows.Season(culture)
        .Replace("{season}", number.ToString(CultureInfo.InvariantCulture), StringComparison.Ordinal);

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

    [GeneratedRegex(@"\{([A-Za-z]+)\}", RegexOptions.CultureInvariant)]
    private static partial Regex Field();
}
