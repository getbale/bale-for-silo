using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Core.Browse;

/// <summary>Reads the Calendar's months, which Rust builds and holds (native/bale-core/src/calendar_calls.rs).</summary>
public sealed class CalendarFeed
{
    private readonly BaleCoreApi _native;
    private readonly PlaybackSettingsFeed _settings;

    internal CalendarFeed(BaleCoreApi native, PlaybackSettingsFeed settings)
    {
        _native = native;
        _settings = settings;
    }

    /// <summary>The month of <paramref name="date"/>, its releases on the viewer's local days.</summary>
    /// <param name="first">
    /// The month a visit to the Calendar began with. That one reads the settings the cards' art follows; every other
    /// month of the visit waits for it and takes them from there. Null: this is the first.
    /// </param>
    public async Task<CalendarMonth> LoadMonthAsync(DateOnly date, CalendarFilter filter, TimeZoneInfo timezone, ArtworkWidths widths,
        Task<CalendarMonth>? first = null, CancellationToken cancellationToken = default)
    {
        if (first is not null) await ((Task)first).ConfigureAwait(ConfigureAwaitOptions.SuppressThrowing);
        // A first month that failed leaves the settings to this one.
        var given = first is { IsCompletedSuccessfully: true } ? first.Result.Settings : ((bool TitleArt, EpisodeImagePreference EpisodeImages)?)null;
        var known = _settings.KnownArtwork();
        var start = new DateOnly(date.Year, date.Month, 1);
        var end = start.AddMonths(1).AddDays(-1);
        var (answer, page) = await _native.CallForPageAsync("calendar.month", BaleCoreApiJson.Default.CalendarMonthAnswer, cancellationToken, json =>
        {
            json.WriteNumber("start", start.DayNumber);
            json.WriteNumber("end", end.DayNumber);
            json.WriteString("filter", CalendarFilters.Preference(filter));
            json.WriteString("timezone", TimezoneId(timezone));
            WriteOffsets(json, CalendarOffsets.Of(timezone, start, end));
            widths.Write(json);
            if (given is { } settings) WriteSettings(json, "settings", settings.TitleArt, settings.EpisodeImages);
            WriteSettings(json, "known", known.TitleArt, known.EpisodeImages);
        }).ConfigureAwait(false);
        return new CalendarMonth(_native, page ?? throw new BaleCoreException("calendar.month made no page."), start, answer.Releases, widths,
            given ?? _settings.KeepArtwork(known.Generation, new ArtworkSettings(answer.TitleArt, answer.EpisodeImages)));
    }

    /// <summary>The API takes IANA zones; Windows/Xbox reports Windows timezone identifiers.</summary>
    public static string TimezoneId(TimeZoneInfo timezone) =>
        TimeZoneInfo.TryConvertWindowsIdToIanaId(timezone.Id, out var iana) ? iana : timezone.Id;

    /// <summary>ApiResult.errorMessage: server detail when available, otherwise the TV's network copy.</summary>
    public static string ErrorMessage(Exception exception)
    {
        if (exception is Problem problem && !string.IsNullOrWhiteSpace(problem.Detail))
        {
            return problem.Detail;
        }

        for (Exception? cause = exception; cause is not null; cause = cause.InnerException)
        {
            if (cause is TimeoutException or OperationCanceledException)
            {
                return "The server took too long to respond. Try again.";
            }
        }

        return exception is HttpRequestException ? "Network error. Check your connection." : "Failed to load calendar";
    }

    /// <param name="titleArt">Null while it was never read.</param>
    internal static void WriteSettings(Utf8JsonWriter json, string name, bool? titleArt, EpisodeImagePreference episodeImages)
    {
        json.WriteStartObject(name);
        if (titleArt is { } shown) json.WriteBoolean("title_art", shown);
        else json.WriteNull("title_art");
        json.WriteString("episode_images", PageSectionsOptions.EpisodeImagesName(episodeImages));
        json.WriteEndObject();
    }

    internal static void WriteOffsets(Utf8JsonWriter json, IReadOnlyList<(long From, int Minutes)> offsets)
    {
        json.WriteStartArray("offsets");
        foreach (var (from, minutes) in offsets)
        {
            json.WriteStartArray();
            json.WriteNumberValue(from);
            json.WriteNumberValue(minutes);
            json.WriteEndArray();
        }
        json.WriteEndArray();
    }
}
