using System.Globalization;
using System.Text.Json.Nodes;
using Bale.Core.Browse;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;
using static Bale.Core.Tests.RustPortCalendarMonthDifferentialTests;

namespace Bale.Core.Tests;

/// <summary>
/// The times of the Calendar's releases as Rust writes them (native/bale-core/src/calendar_calls/air_time.rs, clock.rs)
/// against .NET's: every region's clock, every language and every time zone.
/// </summary>
public class RustPortCalendarTimeDifferentialTests
{
    /// <summary>The captions of a day by the releases' ids.</summary>
    private static Dictionary<string, string> Captions(BaleCorePage page, int day, CalendarClock clock) =>
        Cards(page, day, clock).ToDictionary(card => (string)card!["id"]!, card => (string)card!["caption"]!);

    [Fact]
    public async Task EveryRegionWritesEveryMinuteOfADayAsNetDoes()
    {
        var minutes = Enumerable.Range(0, 1440).Select(minute => new TimeOnly(minute / 60, minute % 60)).ToArray();
        using var server = new LoopbackApiServer(_ => (200, Airings("air_at", minutes.Select(time => $"2026-10-01T{time:HH:mm}:00Z"))));
        using var page = await ReadAsync(server, October, TimeZoneInfo.Utc);
        var regions = CultureInfo.GetCultures(CultureTypes.AllCultures).DistinctBy(culture => CalendarClock.Of(culture) with { Locale = 0 }).ToArray();
        Assert.InRange(regions.Length, 30, 1000);
        foreach (var region in regions)
        {
            // A language with the other clock, so that the region's own pattern counts.
            var clock = CalendarClock.Of(region);
            var language = Culture(clock.Pattern.Contains('h') ? "de" : "en");
            var captions = Captions(page, 0, clock with { Locale = CalendarClock.Of(language).Locale });
            Assert.True(minutes.Select(time => time.ToString("t", region)).SequenceEqual(minutes.Select((_, index) => captions[$"{index}"])),
                $"{region.Name} {clock.Pattern}");
        }
    }

    /// <summary>A movie's release kind, a season, an episode and times, as each language writes them.</summary>
    [Fact]
    public async Task EveryCultureWritesTheSameCaptions()
    {
        string[] releases =
        [
            .. new[] { "[]", "[\"digital\"]", "[\"physical\"]", "[\"physical\",\"digital\"]", "[\"DIGITAL\"]", "[\"finale\"]" }
                .Select((badges, index) => $"{{\"content_id\":\"m{index}\",\"type\":\"movie\",\"title\":\"\",\"badges\":{badges}}}"),
            """{"content_id":"s","type":"season_premiere","season_number":12,"air_time":"09:05"}""",
            """{"content_id":"e","type":"episode","season_number":3,"episode_number":45,"air_time":"13:30"}""",
            .. new[] { "0:00", "0:05", "11:59", "12:00", "20:00", "23:59" }
                .Select(time => $"{{\"content_id\":\"{time}\",\"type\":\"special\",\"air_time\":\"{time}\"}}"),
        ];
        using var server = new LoopbackApiServer(_ => (200, CalendarAnswers.Answer([CalendarAnswers.Bucket(October, releases)])));
        using var page = await ReadAsync(server, October, TimeZoneInfo.Utc);
        using var client = CalendarTestSupport.Client(server);
        var old = new CalendarFeedReference(GeneratedClient.Of(client), client.Browse);
        foreach (var culture in RustPortCalendarLocaleDifferentialTests.Cultures)
        {
            var expected = (await old.LoadMonthAsync(October, CalendarFilter.All, TimeZoneInfo.Utc, culture)).Days[0].Items;
            Assert.Equal(releases.Length, expected.Count);
            Assert.True(expected.Select(release => $"{release.ContentId} {ReferenceCalendarLocale.Caption(release, culture)}")
                .SequenceEqual(Cards(page, 0, CalendarClock.Of(culture)).Select(card => $"{card!["id"]} {card["caption"]}")), culture.Name);
        }
    }

    /// <summary>A region can change its clock and its AM/PM names, to any text and length.</summary>
    [Fact]
    public async Task ARegionsOwnClockCountsInEveryLanguage()
    {
        TimeOnly[] times = [new(0, 0), new(11, 59), new(12, 0), new(23, 7)];
        using var server = new LoopbackApiServer(_ => (200, Airings("air_at", times.Select(time => $"2026-10-01T{time:HH:mm}:00Z"))));
        using var page = await ReadAsync(server, October, TimeZoneInfo.Utc);
        foreach (var locale in ReferenceCalendarLocale.Locales.Keys)
            foreach (var pattern in new[] { "h:mm tt", "HH:mm", "H 'h' mm" })
                foreach (var designator in new[] { "", "a", "ΜΜ😀", "{h}", new('x', 127), new('é', 500) })
                {
                    var culture = new CultureInfo(locale);
                    culture.DateTimeFormat.ShortTimePattern = pattern;
                    culture.DateTimeFormat.AMDesignator = designator;
                    culture.DateTimeFormat.PMDesignator = designator + "p";
                    var captions = Captions(page, 0, CalendarClock.Of(culture));
                    Assert.Equal(times.Select(time => ReferenceCalendarLocale.Time(time, culture)), times.Select((_, index) => captions[$"{index}"]));
                }
    }

    [Fact]
    public async Task EveryZoneShowsAnInstantAtTheSameTime()
    {
        var clock = CalendarClock.Of(Culture("en-GB"));
        // Many names stand for the same zone.
        var zones = new List<TimeZoneInfo>();
        foreach (var zone in TimeZoneInfo.GetSystemTimeZones())
            if (!zones.Exists(zone.HasSameRules)) zones.Add(zone);
        var asked = new HashSet<string>();
        var json = "";
        using var server = new LoopbackApiServer(_ => (200, json));
        using var api = SettingsTestSupport.Connect(server);
        foreach (var zone in zones)
        {
            for (var start = new DateOnly(2026, 1, 1); start.Year < 2028; start = start.AddMonths(1))
            {
                var end = start.AddMonths(1).AddDays(-1);
                var offsets = CalendarOffsets.Of(zone, start, end);
                long first = Unix(start.AddDays(-2)), last = Unix(end.AddDays(3)) - 1;
                var instants = offsets.SelectMany(offset => new[] { offset.From - 61, offset.From - 1, offset.From, offset.From + 1, offset.From + 3600 })
                    .Concat(Enumerable.Range(0, 50).Select(step => first + (last - first) * step / 49))
                    .Where(instant => instant >= first && instant <= last).ToArray();
                Assert.All(instants, instant => Assert.Equal(zone.GetUtcOffset(DateTimeOffset.FromUnixTimeSeconds(instant)).TotalMinutes,
                    offsets.Last(offset => offset.From <= instant).Minutes));
                // Rust sees only the offsets, and many zones share them; one that doesn't change is the same in every month.
                if (!asked.Add(offsets.Count == 1 ? $"{offsets[0].Minutes}" : string.Join(' ', offsets))) continue;
                json = Airings("air_at", instants.Select(instant =>
                    DateTimeOffset.FromUnixTimeSeconds(instant).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", CultureInfo.InvariantCulture)), start);
                using var page = await CalendarTestSupport.ReadAsync(api, start, zone: zone);
                var captions = Captions(page, 0, clock);
                Assert.Equal(instants.Select(instant => TimeZoneInfo.ConvertTime(DateTimeOffset.FromUnixTimeSeconds(instant), zone).ToString("HH:mm", CultureInfo.InvariantCulture)),
                    instants.Select((_, index) => captions[$"{index}"]));
            }
        }
        Assert.InRange(asked.Count, 100, 1000);

        static long Unix(DateOnly date) => new DateTimeOffset(date, TimeOnly.MinValue, TimeSpan.Zero).ToUnixTimeSeconds();
    }

    /// <summary>Only on the device's own zone, which is the one the page asks for, .NET leaves such a time as it is.</summary>
    [Fact]
    public async Task ATimeWithoutAnOffsetIsTheViewersOwn()
    {
        string[] times = ["2026-10-01T20:15:00", "2026-10-01T00:00", "2026-10-01T23:59:59.9999999", "2026-10-01T24:00:00", "2026-10-01"];
        using var server = new LoopbackApiServer(_ => (200, Airings("air_at", times)));
        var old = await ReadOldAsync(server, October, TimeZoneInfo.Local, Culture("en-GB"));
        using var page = await ReadAsync(server, October, TimeZoneInfo.Local);
        Assert.Equal(old.Days[0].Items.Select(item => $"{item.ContentId} {item.AirTime}"),
            Cards(page, 0, CalendarClock.Of(Culture("en-GB"))).Select(card => $"{card!["id"]} {card["caption"]}"));
    }

    [Fact]
    public async Task AWallClockIsReadAsNetReadsIt()
    {
        string[] hours = [.. Enumerable.Range(0, 26).SelectMany(hour => new[] { $"{hour}", $"{hour:00}" }), "", "007", "99"];
        string[] minutes = ["0", "5", "00", "07", "30", "59", "60", "99", "005", ""];
        string[] seconds = ["", ":0", ":7", ":59", ":60", ":00.0", ":00.0000001", ":30.5", ":30.123456789", ":005", ":0:0"];
        string[] ends = ["", "AM", " PM", "am", "  pm", " A", " p", " AMx", " a.m."];
        string[] spaces = ["", " ", "\t", "\u00a0", "\u2003"];
        var texts = (from hour in hours from minute in minutes from second in seconds from end in ends select $"{hour}:{minute}{second}{end}")
            .Concat(from hour in hours from end in ends select hour + end)
            .Concat(from a in spaces from b in spaces from c in spaces from d in spaces from end in ends select $"{a}8{b}:{c}30{end}{d}")
            .Distinct().ToArray();
        using var server = new LoopbackApiServer(_ => (200, Airings("air_time", texts)));
        using var page = await ReadAsync(server, October, TimeZoneInfo.Utc);
        var captions = Captions(page, 0, CalendarClock.Of(Culture("en-US")));
        for (var index = 0; index < texts.Length; index++)
        {
            var expected = CalendarFeedReference.DisplayAirTime(null, texts[index], TimeZoneInfo.Utc, Culture("en-US")) ?? "";
            Assert.True(expected == captions[$"{index}"], $"'{texts[index]}': {expected} is not {captions[$"{index}"]}");
        }
    }
}
