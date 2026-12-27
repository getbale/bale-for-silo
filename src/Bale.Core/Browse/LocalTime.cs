using System.Globalization;

namespace Bale.Core.Browse;

/// <summary>How the time is told where the viewer is, for a page that shows times (host.rs's <c>LocalTime</c>).</summary>
/// <param name="Zone">The time zone's IANA name.</param>
/// <param name="Offsets">Its offsets from UTC in minutes, each with the Unix second it starts at.</param>
/// <param name="Pattern">The region's short time pattern.</param>
public sealed record LocalTime(string Zone, IReadOnlyList<(long From, int Minutes)> Offsets, string Pattern, string Separator, string Am, string Pm)
{
    // calendar_view.rs's FIRST and LAST.
    private static readonly DateOnly FirstDay = new(1900, 1, 1), LastDay = new(2100, 12, 31);

    /// <summary>The last zone asked for: its two hundred years take a while on a console.</summary>
    private static (TimeZoneInfo Zone, IReadOnlyList<(long From, int Minutes)> Offsets)? _known;

    /// <summary>For every day the Calendar has.</summary>
    public static LocalTime Of(TimeZoneInfo zone, DateTimeFormatInfo clock)
    {
        // Settings can change the time zone: the same object is the same rules.
        if (_known is not { } known || !ReferenceEquals(known.Zone, zone))
            _known = known = (zone, CalendarOffsets.Of(zone, FirstDay, LastDay));
        return new(CalendarFeed.TimezoneId(zone), known.Offsets, clock.ShortTimePattern, clock.TimeSeparator, clock.AMDesignator, clock.PMDesignator);
    }
}
