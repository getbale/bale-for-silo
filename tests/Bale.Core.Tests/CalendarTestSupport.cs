using System.Globalization;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>What the tests of the Calendar's data share.</summary>
internal static class CalendarTestSupport
{
    public static CultureInfo EnglishCulture { get; } = CultureInfo.GetCultureInfo("en-US");
    public static CalendarClock English { get; } = CalendarClock.Of(EnglishCulture);

    /// <summary>A client without a login for the Silo server <see cref="SettingsTestSupport.Connect"/> calls.</summary>
    public static SiloClient Client(LoopbackApiServer server) =>
        new(new Uri(server.Uri, "silo/"), new ClientIdentity("device", "Test Xbox", "xbox", "Bale"));

    /// <summary>The same client with a login.</summary>
    public static SiloClient SignedIn(LoopbackApiServer server)
    {
        var client = Client(server);
        client.SignIn(new TokenPair { AccessToken = "access", RefreshToken = "refresh", ExpiresIn = 3600 }, "me", "proof");
        return client;
    }

    /// <summary>A server with one Calendar answer for every month and nothing else.</summary>
    public static LoopbackApiServer Server(string calendar) =>
        new(request => IsCalendar(request) ? (200, calendar) : (404, "{}"));

    public static bool IsCalendar(LoopbackApiRequest request) => request.Path == "/silo/api/v2/calendar";

    /// <summary>The releases of a day as the page asks for them.</summary>
    public static CalendarRelease[] Releases(CalendarMonth month, DateOnly day, CalendarClock? clock = null) =>
        Enumerable.Range(0, month.Releases(day)).Select(index => month.Release(day, index, clock ?? English)!).ToArray();

    /// <summary>The month of a day, read by Rust with these settings.</summary>
    public static async Task<BaleCorePage> ReadAsync(BaleCoreApi api, DateOnly date, CalendarFilter filter = CalendarFilter.All, TimeZoneInfo? zone = null,
        ArtworkWidths? widths = null, EpisodeImagePreference images = EpisodeImagePreference.Show, bool titleArt = true)
    {
        zone ??= TimeZoneInfo.Utc;
        var month = CalendarDayViewState.Month(date);
        var (answer, page) = await api.CallForPageAsync("calendar.month", BaleCoreApiJson.Default.CalendarMonthAnswer, default, json =>
        {
            json.WriteNumber("start", month.Start.DayNumber);
            json.WriteNumber("end", month.End.DayNumber);
            json.WriteString("filter", CalendarFilters.Preference(filter));
            json.WriteString("timezone", CalendarFeed.TimezoneId(zone));
            json.WriteStartArray("offsets");
            foreach (var (from, minutes) in CalendarOffsets.Of(zone, month.Start, month.End))
            {
                json.WriteStartArray();
                json.WriteNumberValue(from);
                json.WriteNumberValue(minutes);
                json.WriteEndArray();
            }
            json.WriteEndArray();
            (widths ?? ArtworkWidths.Tv1080).Write(json);
            WriteSettings(json, "settings", titleArt, images);
            WriteSettings(json, "known", !titleArt, EpisodeImagePreference.Unknown);
        });
        Assert.Equal((titleArt, PageSectionsOptions.EpisodeImagesName(images)), (answer.TitleArt, answer.EpisodeImages));
        // The page itself says what each day has.
        for (var day = 0; day < answer.Releases.Length; day++) Assert.Equal(answer.Releases[day], Releases(page!, day).Length);
        Assert.Empty(Releases(page!, answer.Releases.Length));
        return page!;
    }

    public static CalendarRelease[] Releases(BaleCorePage month, int day, CalendarClock? clock = null)
    {
        var releases = new List<CalendarRelease>();
        while (month.CalendarRelease(day, releases.Count, clock ?? English) is { } release) releases.Add(release);
        return [.. releases];
    }

    public static void WriteSettings(Utf8JsonWriter json, string name, bool titleArt, EpisodeImagePreference images)
    {
        json.WriteStartObject(name);
        json.WriteBoolean("title_art", titleArt);
        json.WriteString("episode_images", PageSectionsOptions.EpisodeImagesName(images));
        json.WriteEndObject();
    }
}
