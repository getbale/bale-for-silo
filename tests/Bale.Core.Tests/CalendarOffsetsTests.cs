using Bale.Core.Browse;

namespace Bale.Core.Tests;

/// <summary>The time zone that bale-cli's Calendar and the tests give Rust.</summary>
public class CalendarOffsetsTests
{
    /// <summary>The offsets are looked for a week at a time. Hour by hour finds the same changes.</summary>
    [Fact]
    public void AWeekAtATimeMissesNoChangeOfAnyZone()
    {
        const long Hour = 3600;
        // Every zone in full takes minutes; the years with the oddest changes, and those people look at.
        (DateOnly From, DateOnly To)[] spans = [(new(1938, 1, 1), new(1948, 12, 31)), (new(2005, 1, 1), new(2028, 12, 31))];
        Parallel.ForEach(TimeZoneInfo.GetSystemTimeZones(), zone =>
        {
            foreach (var (from, to) in spans)
            {
                var offsets = CalendarOffsets.Of(zone, from, to);
                Assert.Equal(offsets.Select(offset => offset.From).Order(), offsets.Select(offset => offset.From));
                var place = 0;
                for (var second = offsets[0].From; second < new DateTimeOffset(to, TimeOnly.MaxValue, TimeSpan.Zero).ToUnixTimeSeconds(); second += Hour)
                {
                    while (place + 1 < offsets.Count && offsets[place + 1].From <= second) place++;
                    var expected = (int)zone.GetUtcOffset(DateTimeOffset.FromUnixTimeSeconds(second)).TotalMinutes;
                    if (offsets[place].Minutes != expected) Assert.Fail($"{zone.Id} at {second}: {offsets[place].Minutes}, not {expected}");
                }
            }
        });
    }
}
