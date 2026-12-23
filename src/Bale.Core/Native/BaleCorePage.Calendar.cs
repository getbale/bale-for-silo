using System.Globalization;
using System.Text.Json;
using Bale.Core.Detail;

namespace Bale.Core.Native;

/// <summary>What a month of the Calendar answers (native/bale-core/src/calendar_calls/month.rs). Its first day is day 0.</summary>
internal sealed unsafe partial class BaleCorePage
{
    /// <summary>The <c>cards</c> of what bale_ui_calendar_set_day reads, in Rust's own buffer: dispose it after use.</summary>
    public BaleCoreBuffer CalendarDay(int day, CalendarClock clock) =>
        Ask("day", JsonSerializer.SerializeToUtf8Bytes(new CalendarDayQuestion(day, clock), BaleCoreJson.Default.CalendarDayQuestion));

    /// <summary>What opening the card at <paramref name="index"/> and its menu need; null where there is none.</summary>
    public CalendarRelease? CalendarRelease(int day, int index, CalendarClock clock) => Ask("release",
        JsonSerializer.SerializeToUtf8Bytes(new CalendarReleaseQuestion(day, index, clock), BaleCoreJson.Default.CalendarReleaseQuestion),
        BaleCoreJson.Default.CalendarRelease);

    /// <summary>The place of the card with this id, else the one now at <paramref name="index"/> or the last; null on an empty day.</summary>
    public int? CalendarCard(int day, string id, int index) => Ask("find",
        JsonSerializer.SerializeToUtf8Bytes(new CalendarFindQuestion(day, id, index), BaleCoreJson.Default.CalendarFindQuestion),
        BaleCoreJson.Default.NullableInt32);
}

/// <summary>How the viewer's language and region write a time (calendar_calls/clock.rs).</summary>
/// <param name="Locale">The language's place in the Calendar's table.</param>
/// <param name="Pattern">The region's short time pattern; it counts where the region uses the other clock (12 or 24 hours).</param>
public sealed record CalendarClock(int Locale, string Pattern, string Separator, string Am, string Pm)
{
    public static CalendarClock Of(CultureInfo culture)
    {
        var format = culture.DateTimeFormat;
        return new(BaleCoreCalendarLocale.Index(culture), format.ShortTimePattern, format.TimeSeparator, format.AMDesignator, format.PMDesignator);
    }
}

internal sealed record CalendarDayQuestion(int Day, CalendarClock Clock);

internal sealed record CalendarReleaseQuestion(int Day, int Index, CalendarClock Clock);

internal sealed record CalendarFindQuestion(int Day, string Id, int Index);

/// <param name="Type">Trimmed, in lower case.</param>
/// <param name="Series">The season page an episode opens on; null for whatever opens its own page.</param>
public sealed record CalendarRelease(string ContentId, string Type, string Title, string Caption, bool Played, SeriesDetailEntry? Series);
