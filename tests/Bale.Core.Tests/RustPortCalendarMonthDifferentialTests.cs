using System.Globalization;
using System.Text.Json.Nodes;
using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core.Tests;

/// <summary>
/// A month of the Calendar as Rust reads it (native/bale-core/src/calendar_calls.rs) against the C# feed, over a server on
/// this machine: the same request, days, order, texts and failures.
/// </summary>
public class RustPortCalendarMonthDifferentialTests
{
    private static readonly DateOnly October = new(2026, 10, 1);
    private static readonly string[] Languages = ["en-US", "en-GB", "de-DE", "fr-CA", "ja-JP", "ar-SA", "pt-BR", "he-IL", "ko-KR", "zh-TW"];
    private static readonly string[] Zones = ["UTC", "America/Chicago", "Asia/Kathmandu", "Pacific/Auckland", "America/St_Johns"];

    private static CultureInfo Culture(string name) => CultureInfo.GetCultureInfo(name);

    private static async Task<BaleCorePage> ReadAsync(LoopbackApiServer server, DateOnly date, TimeZoneInfo zone, CalendarFilter filter = CalendarFilter.All)
    {
        using var api = SettingsTestSupport.Connect(server);
        return await CalendarTestSupport.ReadAsync(api, date, filter, zone);
    }

    private static async Task<CalendarMonth> ReadOldAsync(LoopbackApiServer server, DateOnly date, TimeZoneInfo zone, CultureInfo culture, CalendarFilter filter = CalendarFilter.All)
    {
        using var client = CalendarTestSupport.Client(server);
        return await new CalendarFeed(client.Api, client.Browse).LoadMonthAsync(date, filter, zone, culture);
    }

    private static JsonArray Cards(BaleCorePage page, int day, CalendarClock clock)
    {
        using var cards = page.CalendarDay(day, clock);
        return JsonNode.Parse(cards.Span)!.AsArray();
    }

    /// <summary>The captions of a day by the releases' ids.</summary>
    private static Dictionary<string, string> Captions(BaleCorePage page, int day, CalendarClock clock) =>
        Cards(page, day, clock).ToDictionary(card => (string)card!["id"]!, card => (string)card!["caption"]!);

    /// <summary>A day with a release for each of these <c>air_at</c> or <c>air_time</c>, with no caption but the time.</summary>
    private static string Airings(string field, IEnumerable<string> times, DateOnly? day = null) => CalendarAnswers.Answer([CalendarAnswers.Bucket(day ?? October,
        times.Select((time, index) => $"{{\"content_id\":\"{index}\",\"type\":\"special\",\"{field}\":{JsonValue.Create(time)!.ToJsonString()}}}"))]);

    [Fact]
    public async Task RandomMonthsHaveTheSameDaysOrderAndTexts()
    {
        var incomplete = 0;
        for (var seed = 0; seed < 400; seed++)
        {
            var rng = new Random(seed);
            var date = October.AddDays(rng.Next(500));
            var window = CalendarDayViewState.Month(date);
            var culture = Culture(Languages[rng.Next(Languages.Length)]);
            var zone = TimeZoneInfo.FindSystemTimeZoneById(Zones[rng.Next(Zones.Length)]);
            var filter = (CalendarFilter)rng.Next(3);
            var (json, readable) = CalendarAnswers.Month(rng, window.Start, window.End.DayNumber - window.Start.DayNumber + 1);
            using var server = new LoopbackApiServer(_ => (200, json));
            using var oldServer = new LoopbackApiServer(_ => (200, readable));

            CalendarMonth? old = null;
            var expected = await Record.ExceptionAsync(async () => old = await ReadOldAsync(oldServer, date, zone, culture, filter));
            BaleCorePage? read = null;
            var actual = await Record.ExceptionAsync(async () => read = await ReadAsync(server, date, zone, filter));

            Assert.Equal(Assert.Single(oldServer.Requests).Target, Assert.Single(server.Requests).Target);
            if (expected is not null)
            {
                incomplete++;
                Assert.IsType<InvalidOperationException>(expected);
                Assert.Equal(expected.Message, Assert.IsType<InvalidDataException>(actual).Message);
                continue;
            }
            Assert.Null(actual);
            using var page = read!;
            var clock = CalendarClock.Of(culture);
            for (var day = 0; day < old!.Days.Count; day++)
            {
                var releases = old.Days[day].Items;
                Assert.Equal(releases.Select(release => Card(release, culture)), Cards(page, day, clock).Select(card => card!.ToJsonString()));
                Assert.Equal(releases.Select(release => new CalendarRelease(release.ContentId, release.Type, release.Title,
                    CalendarLocale.Caption(release, culture), release.Watched, release.SeriesEntry)), CalendarTestSupport.Releases(page, day, clock));
            }
            Assert.Empty(CalendarTestSupport.Releases(page, old.Days.Count));
        }
        Assert.InRange(incomplete, 5, 40);

        // What the page wrote for a card whose art isn't known.
        static string Card(CalendarItem release, CultureInfo culture)
        {
            var caption = CalendarLocale.Caption(release, culture);
            return new JsonObject
            {
                ["id"] = release.ContentId, ["title"] = release.Title, ["caption"] = caption,
                ["name"] = caption.Length == 0 ? release.Title : release.Title + ", " + caption,
                ["art"] = new JsonObject { ["kind"] = "none" },
            }.ToJsonString();
        }
    }

    [Theory]
    [InlineData(200, "{\"events\":")]
    [InlineData(200, "null")]
    [InlineData(200, "")]
    [InlineData(200, "[]")]
    [InlineData(404, "")]
    [InlineData(403, "{\"title\":\"Forbidden\"}")]
    [InlineData(422, "{\"title\":\"Bad\",\"detail\":\"The window is too long\"}")]
    [InlineData(500, "oops")]
    public async Task AFailureShowsTheSameWords(int status, string body)
    {
        using var server = new LoopbackApiServer(_ => (status, body));
        var expected = await Assert.ThrowsAnyAsync<Exception>(() => ReadOldAsync(server, October, TimeZoneInfo.Utc, Culture("en-US")));
        var actual = await Assert.ThrowsAnyAsync<Exception>(() => ReadAsync(server, October, TimeZoneInfo.Utc));
        Assert.Equal(CalendarFeed.ErrorMessage(expected), CalendarFeed.ErrorMessage(actual));
    }

    [Theory]
    [InlineData("{}")]
    [InlineData("\"\"")]
    [InlineData("0")]
    [InlineData("false")]
    public async Task AnythingButAListOfDaysIsAnEmptyMonth(string events)
    {
        using var server = new LoopbackApiServer(_ => (200, $"{{\"events\":{events}}}"));
        var old = await ReadOldAsync(server, October, TimeZoneInfo.Utc, Culture("en-US"));
        Assert.All(old.Days, day => Assert.Empty(day.Items));
        using var page = await ReadAsync(server, October, TimeZoneInfo.Utc);
        for (var day = 0; day < old.Days.Count; day++) Assert.Empty(CalendarTestSupport.Releases(page, day));
    }

    [Fact]
    public async Task AServerThatIsGoneShowsTheSameWords()
    {
        var server = new LoopbackApiServer(_ => null);
        server.Dispose();
        var expected = await Assert.ThrowsAnyAsync<Exception>(() => ReadOldAsync(server, October, TimeZoneInfo.Utc, Culture("en-US")));
        var actual = await Assert.ThrowsAnyAsync<Exception>(() => ReadAsync(server, October, TimeZoneInfo.Utc));
        Assert.Equal("Network error. Check your connection.", CalendarFeed.ErrorMessage(expected));
        Assert.Equal("Network error. Check your connection.", CalendarFeed.ErrorMessage(actual));
    }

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

    [Fact]
    public async Task EveryCultureWritesTheSameTimes()
    {
        TimeOnly[] times = [new(0, 0), new(0, 5), new(9, 5), new(11, 59), new(12, 0), new(13, 30), new(20, 0), new(23, 59)];
        using var server = new LoopbackApiServer(_ => (200, Airings("air_at", times.Select(time => $"2026-10-01T{time:HH:mm}:00Z"))));
        using var page = await ReadAsync(server, October, TimeZoneInfo.Utc);
        foreach (var culture in CultureInfo.GetCultures(CultureTypes.AllCultures))
        {
            var captions = Captions(page, 0, CalendarClock.Of(culture));
            Assert.True(times.Select(time => CalendarLocale.Time(time, culture)).SequenceEqual(times.Select((_, index) => captions[$"{index}"])), culture.Name);
        }
    }

    [Fact]
    public async Task EveryZoneShowsAnInstantAtTheSameTime()
    {
        var clock = CalendarClock.Of(Culture("en-GB"));
        var asked = new HashSet<string>();
        foreach (var zone in TimeZoneInfo.GetSystemTimeZones())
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
                // Rust sees only the offsets, and many zones share them.
                if (!asked.Add(start + " " + string.Join(' ', offsets))) continue;
                var json = Airings("air_at", instants.Select(instant =>
                    DateTimeOffset.FromUnixTimeSeconds(instant).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", CultureInfo.InvariantCulture)), start);
                using var server = new LoopbackApiServer(_ => (200, json));
                using var page = await ReadAsync(server, start, zone);
                var captions = Captions(page, 0, clock);
                Assert.Equal(instants.Select(instant => TimeZoneInfo.ConvertTime(DateTimeOffset.FromUnixTimeSeconds(instant), zone).ToString("HH:mm", CultureInfo.InvariantCulture)),
                    instants.Select((_, index) => captions[$"{index}"]));
            }
        }
        Assert.InRange(asked.Count, 500, 5000);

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
            var expected = CalendarFeed.DisplayAirTime(null, texts[index], TimeZoneInfo.Utc, Culture("en-US")) ?? "";
            Assert.True(expected == captions[$"{index}"], $"'{texts[index]}': {expected} is not {captions[$"{index}"]}");
        }
    }

    [Fact]
    public async Task FocusReturnsToTheCardOrToWhatTookItsPlace()
    {
        using var server = new LoopbackApiServer(_ => (200, Airings("air_time", ["20:00", "21:00", "22:00"])));
        using var page = await ReadAsync(server, October, TimeZoneInfo.Utc);
        Assert.Equal(2, page.CalendarCard(0, "2", 0));
        Assert.Equal(1, page.CalendarCard(0, "gone", 1));
        Assert.Equal(2, page.CalendarCard(0, "gone", 7));
        Assert.Null(page.CalendarCard(1, "2", 0));
    }
}
