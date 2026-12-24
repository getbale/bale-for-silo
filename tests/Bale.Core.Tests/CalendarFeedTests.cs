using System.Globalization;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

public class CalendarFeedTests
{
    private static readonly CultureInfo English = CalendarTestSupport.EnglishCulture;
    private static readonly DateOnly Today = new(2026, 10, 31);

    private static async Task<CalendarMonth> LoadAsync(string calendar, TimeZoneInfo? timezone = null)
    {
        using var server = CalendarTestSupport.Server(calendar);
        using var client = CalendarTestSupport.SignedIn(server);
        return await client.Calendar.LoadMonthAsync(Today, CalendarFilter.Following, timezone ?? TimeZoneInfo.Utc, ArtworkWidths.Tv1080);
    }

    /// <summary>The caption of today's one release, whose kind has none of its own but the time.</summary>
    private static async Task<string> TimeAsync(string airing, string zone, CultureInfo culture)
    {
        using var month = await LoadAsync($$"""{"events":[{"date":"2026-10-31","items":[{"content_id":"id","type":"special",{{airing}}}]}]}""",
            TimeZoneInfo.FindSystemTimeZoneById(zone));
        return Assert.Single(CalendarTestSupport.Releases(month, Today, CalendarClock.Of(culture))).Caption;
    }

    [Theory]
    [InlineData(CalendarFilter.Following, "following")]
    [InlineData(CalendarFilter.Trending, "trending")]
    [InlineData(CalendarFilter.All, "all")]
    public async Task RequestsOneCalendarMonthInTheViewerTimezone(CalendarFilter filter, string queryFilter)
    {
        using var server = CalendarTestSupport.Server("""{"events": []}""");
        using var client = CalendarTestSupport.SignedIn(server);
        using var month = await client.Calendar.LoadMonthAsync(Today, filter, TimeZoneInfo.FindSystemTimeZoneById("America/Chicago"), ArtworkWidths.Tv1080);

        var request = Assert.Single(server.Requests, CalendarTestSupport.IsCalendar);
        Assert.Equal(["end=2026-10-31", $"filter={queryFilter}", "start=2026-10-01", "timezone=America/Chicago"],
            request.Parameters.Order(StringComparer.Ordinal));
        Assert.Equal(new DateOnly(2026, 10, 1), month.Start);
        for (var day = month.Start; day <= Today; day = day.AddDays(1)) Assert.Equal(0, month.Releases(day));
    }

    [Fact]
    public async Task KeepsLocalDayBucketsAndServerOrderWithoutCollapsingEpisodesOntoTheirSeries()
    {
        using var month = await LoadAsync("""
            {"events": [
              {"date": "2026-10-31", "items": [
                {"content_id": "e2", "type": "episode", "title": "A show", "series_id": "series", "season_number": 2,
                 "episode_number": 2, "episode_title": "Second", "air_date": "2026-11-01", "local_air_date": "2026-10-31",
                 "poster_url": "/api/v2/artwork/poster.jpg?sig=example", "poster_thumbhash": "hash", "watched": true,
                 "badges": ["series_premiere", "season_premiere", "finale", "future_badge"]},
                {"content_id": "e1", "type": "episode", "title": "A show", "series_id": "series", "season_number": 2,
                 "episode_number": 1, "air_date": "2026-10-31", "local_air_date": "2026-10-31"}
              ]},
              {"date": "2026-10-27", "items": [{"content_id": "m1", "type": "movie", "title": "A movie"}]},
              {"date": "2026-11-02", "items": [{"content_id": "outside", "title": "Outside week"}]}
            ]}
            """);

        var episodes = CalendarTestSupport.Releases(month, Today);
        Assert.Equal(new[] { ("e2", "S02E02", true), ("e1", "S02E01", false) }, episodes.Select(episode => (episode.ContentId, episode.Caption, episode.Played)));
        Assert.Equal("Movie", Assert.Single(CalendarTestSupport.Releases(month, new DateOnly(2026, 10, 27))).Caption);
        Assert.Equal((0, 0), (month.Releases(new DateOnly(2026, 11, 1)), month.Releases(new DateOnly(2026, 11, 2))));
        Assert.Equal(3, Enumerable.Range(0, 31).Sum(offset => month.Releases(month.Start.AddDays(offset))));
    }

    [Fact]
    public async Task MovesMidnightWallClockEntriesToTheUntimedEnd()
    {
        using var month = await LoadAsync("""
            {"events": [
              {"date": "2026-10-31", "items": [
                {"content_id": "midnight", "type": "episode", "title": "M show", "air_time": "00:00"},
                {"content_id": "real-midnight", "type": "episode", "title": "Z show", "air_at": "2026-10-31T00:00:00Z"},
                {"content_id": "evening", "type": "episode", "title": "B show", "air_time": "21:00"},
                {"content_id": "untimed-a", "type": "movie", "title": "A movie"},
                {"content_id": "untimed-z", "type": "movie", "title": "Z movie"}
              ]}
            ]}
            """);
        Assert.Equal(["real-midnight", "evening", "untimed-a", "midnight", "untimed-z"],
            CalendarTestSupport.Releases(month, Today).Select(release => release.ContentId));
    }

    [Theory]
    [InlineData("episode", " series ", 0L, true)]
    [InlineData(" Episode ", "series", 2L, true)]
    [InlineData("episode", " ", 2L, false)]
    [InlineData("episode", null, 2L, false)]
    [InlineData("episode", "series", null, false)]
    [InlineData("movie", "series", 2L, false)]
    [InlineData("season_premiere", "series", 2L, false)]
    public async Task DetailSelectionMatchesTvCalendarDetailTarget(string type, string? seriesId, long? season, bool opensSeries)
    {
        var release = System.Text.Json.JsonSerializer.Serialize(new { content_id = "event", type, series_id = seriesId, season_number = season });
        using var month = await LoadAsync($$"""{"events":[{"date":"2026-10-31","items":[{{release}}]}]}""");
        var opened = Assert.Single(CalendarTestSupport.Releases(month, Today));
        Assert.Equal("event", opened.ContentId);
        Assert.Equal(opensSeries ? new SeriesDetailEntry("series", season!.Value, "event") : null, opened.Series);
    }

    [Fact]
    public async Task AirAtIsConvertedToLocalTimeEvenForMidnight()
    {
        Assert.Equal("8:30 PM", await TimeAsync("""
            "air_at":"2026-11-01T01:30:00Z","air_time":"00:00"
            """, "America/Chicago", English));
        Assert.Equal("12:00 AM", await TimeAsync("""
            "air_at":"2026-10-31T00:00:00Z"
            """, "UTC", English));
    }

    [Theory]
    [InlineData("null", "")]
    [InlineData("\" \"", "")]
    [InlineData("\"00:00\"", "")]
    [InlineData("\"21:15\"", "9:15 PM")]
    [InlineData("\"TBA\"", "TBA")]
    public async Task LegacyAirTimeHidesDateOnlyMidnightAndDoesNotGuessItsTimezone(string time, string expected) =>
        Assert.Equal(expected, await TimeAsync($"\"air_time\":{time}", "America/Chicago", English));

    [Theory]
    [InlineData("de-DE", "21:15")]
    [InlineData("en-GB", "21:15")]
    [InlineData("en-US", "9:15 PM")]
    public async Task AirTimeUsesTheViewerLanguagesPreferredClock(string locale, string expected) =>
        Assert.Equal(expected, await TimeAsync("\"air_time\":\"21:15\"", "UTC", CultureInfo.GetCultureInfo(locale)));

    [Fact]
    public void WindowsTimezoneIdIsSentAsIana() =>
        Assert.Equal("America/Chicago", CalendarFeed.TimezoneId(TimeZoneInfo.FindSystemTimeZoneById("Central Standard Time")));

    [Theory]
    [InlineData("{}")]
    [InlineData("{\"events\":[{\"date\":\"2026-10-31\"}]}")]
    [InlineData("{\"events\":[{\"items\":[]}]}")]
    [InlineData("{\"events\":[{\"date\":\"2026-10-31\",\"items\":[{\"content_id\":\" \"}]}]}")]
    public async Task IncompleteResponsesAreNotSuccessfulEmptyMonths(string response)
    {
        var error = await Assert.ThrowsAsync<InvalidDataException>(() => LoadAsync(response));
        Assert.Equal("The server returned an incomplete calendar response.", error.Message);
        Assert.Equal("Failed to load calendar", CalendarFeed.ErrorMessage(error));
    }

    [Fact]
    public async Task EmptyFollowingDoesNotFallBackToAllUnlikeTheHomeUpcomingRail()
    {
        using var server = CalendarTestSupport.Server("""{"events": []}""");
        using var client = CalendarTestSupport.SignedIn(server);
        using var month = await client.Calendar.LoadMonthAsync(Today, CalendarFilter.Following, TimeZoneInfo.Utc, ArtworkWidths.Tv1080);
        Assert.Equal(0, Enumerable.Range(0, 31).Sum(offset => month.Releases(month.Start.AddDays(offset))));
        Assert.Single(server.Requests, CalendarTestSupport.IsCalendar);
    }

    private const string Contract = """{"api_version":1,"manifest_revision":17,"supports_batched_effective":true}""";
    private const string Protected = """{"items":[{"key":"ui.title_art","value":false},{"key":"catalog.hide_unwatched_episode_images","value":true}]}""";

    /// <summary>A server with empty months and these settings.</summary>
    private static LoopbackApiServer SettingsServer(Func<int> settings, Func<LoopbackApiRequest, int>? calendar = null) => new(request => request.Path switch
    {
        "/silo/api/v2/calendar" => (calendar?.Invoke(request) ?? 200, """{"events":[]}"""),
        "/silo/api/v2/settings/contract/capabilities" => (settings(), Contract),
        "/silo/api/v2/settings/values/effective" => (settings(), Protected),
        _ => (404, "{}"),
    });

    private static int SettingsReads(LoopbackApiServer server) => server.Requests.Count(request => request.Path.EndsWith("/effective", StringComparison.Ordinal));

    [Fact]
    public async Task TheFirstMonthOfAVisitReadsTheSettingsForTheOthers()
    {
        var status = 200;
        using var server = SettingsServer(() => status);
        using var client = CalendarTestSupport.SignedIn(server);
        Task<CalendarMonth> Load(int months, Task<CalendarMonth>? first = null) =>
            client.Calendar.LoadMonthAsync(Today.AddMonths(months), CalendarFilter.All, TimeZoneInfo.Utc, ArtworkWidths.Tv1080, first);

        var first = Load(0);
        foreach (var load in new[] { first, Load(1, first), Load(-1, first) })
        {
            using var month = await load;
            Assert.Equal((false, EpisodeImagePreference.HideUnwatched), month.Settings);
        }
        Assert.Equal((3, 1), (server.Requests.Count(CalendarTestSupport.IsCalendar), SettingsReads(server)));

        // The next visit reads them again; settings that can't be read stay as they were.
        status = 500;
        using var later = await Load(0);
        Assert.Equal((false, EpisodeImagePreference.HideUnwatched), later.Settings);
        Assert.Equal((false, EpisodeImagePreference.HideUnwatched), (client.Settings.KnownArtwork().TitleArt, client.Settings.KnownArtwork().EpisodeImages));
    }

    [Fact]
    public async Task AFirstMonthThatFailsLeavesTheSettingsToTheNextOne()
    {
        using var server = SettingsServer(() => 200, request => request.Query["start"] == "2026-10-01" ? 500 : 200);
        using var client = CalendarTestSupport.SignedIn(server);
        var first = client.Calendar.LoadMonthAsync(Today, CalendarFilter.All, TimeZoneInfo.Utc, ArtworkWidths.Tv1080);
        using var next = await client.Calendar.LoadMonthAsync(Today.AddMonths(1), CalendarFilter.All, TimeZoneInfo.Utc, ArtworkWidths.Tv1080, first);
        Assert.Equal((false, EpisodeImagePreference.HideUnwatched), next.Settings);
        Assert.True(first.IsFaulted);
        Assert.Equal("Failed to load calendar", CalendarFeed.ErrorMessage(first.Exception!.InnerException!));
    }

    [Fact]
    public async Task AMonthThatIsCancelledEndsAsCancelled()
    {
        using var server = new LoopbackApiServer(_ => null);
        using var client = CalendarTestSupport.SignedIn(server);
        using var visit = new CancellationTokenSource();
        var first = client.Calendar.LoadMonthAsync(Today, CalendarFilter.All, TimeZoneInfo.Utc, ArtworkWidths.Tv1080, null, visit.Token);
        var next = client.Calendar.LoadMonthAsync(Today.AddMonths(1), CalendarFilter.All, TimeZoneInfo.Utc, ArtworkWidths.Tv1080, first, visit.Token);
        visit.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => first);
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => next);
        Assert.True(first.IsCanceled && next.IsCanceled);
    }

    /// <summary>Every way in which a request of Rust's ends without an answer (http.rs); 3 is the time limit.</summary>
    [Fact]
    public void ARequestWithoutAnAnswerUsesTheNetworkCopy()
    {
        for (uint failure = 1; failure < 11; failure++)
            Assert.Equal(failure == 3 ? "The server took too long to respond. Try again." : "Network error. Check your connection.",
                CalendarFeed.ErrorMessage(BaleCoreApi.NetworkFailure(failure)));
    }

    [Fact]
    public void ErrorsUseServerDetailAndOfficialNetworkCopy()
    {
        Assert.Equal("Calendar unavailable", CalendarFeed.ErrorMessage(new Problem { Detail = "Calendar unavailable" }));
        Assert.Equal("Failed to load calendar", CalendarFeed.ErrorMessage(new Problem { Detail = " " }));
        Assert.Equal("Failed to load calendar", CalendarFeed.ErrorMessage(new InvalidOperationException("Invalid payload")));
        Assert.Equal("Network error. Check your connection.", CalendarFeed.ErrorMessage(new HttpRequestException("Offline")));
        Assert.Equal("The server took too long to respond. Try again.", CalendarFeed.ErrorMessage(new TaskCanceledException()));
        Assert.Equal("The server took too long to respond. Try again.", CalendarFeed.ErrorMessage(new HttpRequestException("Timed out", new TimeoutException())));
    }

    [Theory]
    [InlineData(null, CalendarFilter.Following)]
    [InlineData("everything", CalendarFilter.All)]
    [InlineData("all", CalendarFilter.All)]
    [InlineData("trending", CalendarFilter.Trending)]
    [InlineData("unknown", CalendarFilter.Following)]
    public void PreferencesUseOnlyTheThreeTvViews(string? value, CalendarFilter expected)
    {
        var filter = CalendarFilters.FromPreference(value);
        Assert.Equal(expected, filter);
        Assert.Equal(filter, CalendarFilters.FromPreference(CalendarFilters.Preference(filter)));
        Assert.False(string.IsNullOrWhiteSpace(CalendarLocale.Filter(filter, English)));
    }
}
