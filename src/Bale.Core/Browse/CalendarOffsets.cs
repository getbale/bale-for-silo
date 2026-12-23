namespace Bale.Core.Browse;

/// <summary>The viewer's time zone as the call calendar.month takes it: Rust has no time zone data (calendar_calls/air_time.rs).</summary>
internal static class CalendarOffsets
{
    private const long Hour = 3600, Day = 24 * Hour;

    /// <summary>
    /// The offsets from UTC in minutes, each with the Unix second it starts at, for these days and two on either side: a
    /// release belongs to a day of the viewer's, but its instant is in UTC.
    /// </summary>
    internal static List<(long From, int Minutes)> Of(TimeZoneInfo zone, DateOnly start, DateOnly end)
    {
        long first = Midnight(start) - 2 * Day, last = Midnight(end) + 3 * Day;
        var offsets = new List<(long From, int Minutes)> { (first, Minutes(first)) };
        for (var hour = first; hour < last; hour += Hour)
        {
            while (Minutes(hour + Hour) != offsets[^1].Minutes)
            {
                long before = Math.Max(hour, offsets[^1].From), after = hour + Hour;
                while (after - before > 1)
                {
                    var middle = (before + after) / 2;
                    if (Minutes(middle) == offsets[^1].Minutes) before = middle;
                    else after = middle;
                }
                offsets.Add((after, Minutes(after)));
            }
        }
        return offsets;

        int Minutes(long seconds) => (int)zone.GetUtcOffset(DateTimeOffset.FromUnixTimeSeconds(seconds)).TotalMinutes;
    }

    private static long Midnight(DateOnly date) => new DateTimeOffset(date, TimeOnly.MinValue, TimeSpan.Zero).ToUnixTimeSeconds();
}
