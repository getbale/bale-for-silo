using System.Globalization;
using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// Calendar labels and date skeletons shared with the upstream clients and approved mock. The strings and their
/// formatting are in native/bale-core/src/calendar_locale.rs; the region's own clock stays with CultureInfo here.
/// </summary>
public static class CalendarLocale
{
    public static string Filter(CalendarFilter filter, CultureInfo culture) => BaleCoreCalendarLocale.Label(filter switch
    {
        CalendarFilter.Following => CalendarLabel.Following,
        CalendarFilter.Trending => CalendarLabel.Trending,
        _ => CalendarLabel.All,
    }, culture);

    public static string Today(CultureInfo culture) => BaleCoreCalendarLocale.Label(CalendarLabel.Today, culture);
    public static string Retry(CultureInfo culture) => BaleCoreCalendarLocale.Label(CalendarLabel.Retry, culture);
    public static string SignedOut(CultureInfo culture) => BaleCoreCalendarLocale.Label(CalendarLabel.SignedOut, culture);

    public static string Movie(CalendarItem item, CultureInfo culture) => BaleCoreCalendarLocale.Label(
        item.Badges.Contains("DIGITAL") ? CalendarLabel.Digital
        : item.Badges.Contains("PHYSICAL") ? CalendarLabel.Physical
        : CalendarLabel.Movie, culture);

    /// <summary>
    /// The line under a release's title: an episode's code or a premiering season, with the time it airs; a movie's
    /// release kind.
    /// </summary>
    public static string Caption(CalendarItem item, CultureInfo culture)
    {
        if (item.Type == "movie") return Movie(item, culture);
        var release = item switch
        {
            { IsEpisode: true, EpisodeNumber: { } episode } => Detail.EpisodeCode.Format(item.SeasonNumber, episode),
            { IsSeasonPremiere: true, SeasonNumber: { } season } => Season(season, culture),
            _ => null,
        };
        return string.Join(" · ", new[] { release, item.AirTime }.Where(text => !string.IsNullOrEmpty(text)));
    }

    private static string Season(long number, CultureInfo culture) => BaleCoreCalendarLocale.Label(CalendarLabel.Season, culture)
        .Replace("{season}", number.ToString(CultureInfo.InvariantCulture), StringComparison.Ordinal);

    public static string Empty(CultureInfo culture) => BaleCoreCalendarLocale.Label(CalendarLabel.Empty, culture);
    public static string Day(DateOnly date, CultureInfo culture) => BaleCoreCalendarLocale.Date(CalendarDateText.Day, date, culture);
    public static string FullDate(DateOnly date, CultureInfo culture) => BaleCoreCalendarLocale.Date(CalendarDateText.FullDate, date, culture);
    public static string MonthYear(DateOnly date, CultureInfo culture, bool full = false) =>
        BaleCoreCalendarLocale.Date(full ? CalendarDateText.FullMonthYear : CalendarDateText.MonthYear, date, culture);
    public static string FullMonth(DateOnly date, CultureInfo culture) => BaleCoreCalendarLocale.Date(CalendarDateText.FullMonth, date, culture);
    /// <summary>The language writes the year before the month.</summary>
    public static bool YearFirst(CultureInfo culture) => BaleCoreCalendarLocale.YearFirst(culture);
    public static string Month(DateOnly date, CultureInfo culture) => BaleCoreCalendarLocale.Date(CalendarDateText.ShortMonth, date, culture);
    public static string Weekday(DateOnly date, CultureInfo culture) => BaleCoreCalendarLocale.Date(CalendarDateText.Weekday, date, culture);

    internal static string Time(TimeOnly time, CultureInfo culture) =>
        BaleCoreCalendarLocale.Time(time, culture) ?? time.ToString("t", culture);
}
