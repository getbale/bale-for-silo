using System.Globalization;
using System.Text.Json.Nodes;
using Bale.Core.Browse;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// A month of the Calendar as Rust reads it (native/bale-core/src/calendar_calls.rs) against the C# feed, over a server on
/// this machine: the same request, days, order, texts and failures.
/// </summary>
public class RustPortCalendarMonthDifferentialTests
{
    internal static readonly DateOnly October = new(2026, 10, 1);
    private static readonly string[] Languages = ["en-US", "en-GB", "de-DE", "fr-CA", "ja-JP", "ar-SA", "pt-BR", "he-IL", "ko-KR", "zh-TW"];
    private static readonly string[] Zones = ["UTC", "America/Chicago", "Asia/Kathmandu", "Pacific/Auckland", "America/St_Johns"];

    internal static CultureInfo Culture(string name) => CultureInfo.GetCultureInfo(name);

    internal static async Task<BaleCorePage> ReadAsync(LoopbackApiServer server, DateOnly date, TimeZoneInfo zone)
    {
        using var api = SettingsTestSupport.Connect(server);
        return await CalendarTestSupport.ReadAsync(api, date, zone: zone);
    }

    internal static async Task<CalendarMonthReference> ReadOldAsync(LoopbackApiServer server, DateOnly date, TimeZoneInfo zone, CultureInfo culture)
    {
        using var client = CalendarTestSupport.Client(server);
        return await new CalendarFeedReference(GeneratedClient.Of(client), client.Browse).LoadMonthAsync(date, CalendarFilter.All, zone, culture);
    }

    internal static JsonArray Cards(BaleCorePage page, int day, CalendarClock clock)
    {
        using var cards = page.CalendarDay(day, clock);
        return JsonNode.Parse(cards.Span)!.AsArray();
    }

    /// <summary>A day with a release for each of these <c>air_at</c> or <c>air_time</c>, with no caption but the time.</summary>
    internal static string Airings(string field, IEnumerable<string> times, DateOnly? day = null) => CalendarAnswers.Answer([CalendarAnswers.Bucket(day ?? October,
        times.Select((time, index) => $"{{\"content_id\":\"{index}\",\"type\":\"special\",\"{field}\":{JsonValue.Create(time)!.ToJsonString()}}}"))]);

    [Fact]
    public async Task RandomMonthsHaveTheSameDaysOrderAndTexts()
    {
        var incomplete = 0;
        var (json, readable) = ("", "");
        using var server = new LoopbackApiServer(_ => (200, json));
        using var oldServer = new LoopbackApiServer(_ => (200, readable));
        using var api = SettingsTestSupport.Connect(server);
        using var client = CalendarTestSupport.Client(oldServer);
        var feed = new CalendarFeedReference(GeneratedClient.Of(client), client.Browse);
        for (var seed = 0; seed < 400; seed++)
        {
            var rng = new Random(seed);
            var date = October.AddDays(rng.Next(500));
            var window = CalendarDayViewState.Month(date);
            var culture = Culture(Languages[rng.Next(Languages.Length)]);
            var zone = TimeZoneInfo.FindSystemTimeZoneById(Zones[rng.Next(Zones.Length)]);
            var filter = (CalendarFilter)rng.Next(3);
            (json, readable) = CalendarAnswers.Month(rng, window.Start, window.End.DayNumber - window.Start.DayNumber + 1);

            CalendarMonthReference? old = null;
            var expected = await Record.ExceptionAsync(async () => old = await feed.LoadMonthAsync(date, filter, zone, culture));
            BaleCorePage? read = null;
            var actual = await Record.ExceptionAsync(async () => read = await CalendarTestSupport.ReadAsync(api, date, filter, zone));

            Assert.Equal((seed + 1, seed + 1), (oldServer.Requests.Length, server.Requests.Length));
            Assert.Equal(oldServer.Requests[seed].Target, server.Requests[seed].Target);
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
                Assert.Equal(releases.Select(release => Card(release, culture)), Cards(page, day, clock).Select(WithoutArt));
                Assert.Equal(releases.Select(release => new CalendarRelease(release.ContentId, release.Type, release.Title,
                    ReferenceCalendarLocale.Caption(release, culture), release.Watched, release.SeriesEntry, "", false)),
                    CalendarTestSupport.Releases(page, day, clock).Select(release => release with { Art = "", ArtOverPoster = false }));
            }
            Assert.Empty(CalendarTestSupport.Releases(page, old.Days.Count));
        }
        Assert.InRange(incomplete, 5, 40);

        // The art has tests of its own (RustPortCalendarArtDifferentialTests).
        static string WithoutArt(JsonNode? card)
        {
            Assert.True(card!.AsObject().Remove("art"));
            return card.ToJsonString();
        }

        // What the page wrote for a card.
        static string Card(CalendarItem release, CultureInfo culture)
        {
            var caption = ReferenceCalendarLocale.Caption(release, culture);
            return new JsonObject
            {
                ["id"] = release.ContentId, ["title"] = release.Title, ["caption"] = caption,
                ["name"] = caption.Length == 0 ? release.Title : release.Title + ", " + caption,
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
