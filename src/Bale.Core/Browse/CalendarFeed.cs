using System.Globalization;
using Bale.Core.Api;
using Bale.Core.Api.Api.V2.Calendar;
using Bale.Core.Api.Models;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Browse;

/// <summary>Reads a complete Calendar month in the viewer's time zone.</summary>
public sealed class CalendarFeed
{
    private readonly SiloApiClient _api;
    private readonly BrowseFeed _browse;
    public CalendarFeed(SiloApiClient api, BrowseFeed browse)
    {
        _api = api;
        _browse = browse;
    }

    public async Task<CalendarMonth> LoadMonthAsync(DateOnly date, CalendarFilter filter, TimeZoneInfo timezone,
        CultureInfo culture, CancellationToken cancellationToken = default)
    {
        var month = CalendarDayViewState.Month(date);
        var days = await LoadRangeAsync(month.Start, month.End, filter, timezone, culture, cancellationToken).ConfigureAwait(false);
        return new CalendarMonth(month.Start, days);
    }

    private async Task<CalendarDay[]> LoadRangeAsync(DateOnly start, DateOnly end, CalendarFilter filter,
        TimeZoneInfo timezone, CultureInfo culture, CancellationToken cancellationToken)
    {
        var zone = TimezoneId(timezone);
        var response = await _api.Api.V2.Calendar.GetAsync(config =>
        {
            config.QueryParameters.Start = new Date(start.Year, start.Month, start.Day);
            config.QueryParameters.End = new Date(end.Year, end.Month, end.Day);
            config.QueryParameters.Timezone = zone;
            config.QueryParameters.Filter = filter switch
            {
                CalendarFilter.Following => GetFilterQueryParameterType.Following,
                CalendarFilter.Trending => GetFilterQueryParameterType.Trending,
                _ => GetFilterQueryParameterType.All,
            };
        }, cancellationToken).ConfigureAwait(false);

        if (response?.Events is not { } events || events.Any(day => day.Date is null || day.Items is null
            || day.Items.Any(item => string.IsNullOrWhiteSpace(item.ContentId))))
        {
            // DefaultCalendarApi rejects missing events/items and blank event identities too.
            throw new InvalidOperationException("The server returned an incomplete calendar response.");
        }

        // Keep the server's local-day buckets and item order; never regroup by the source air_date. The one change:
        // a "00:00" wall clock shows no time, so it joins the untimed entries at the end (owner 12-05).
        return Enumerable.Range(0, end.DayNumber - start.DayNumber + 1).Select(offset =>
        {
            var day = start.AddDays(offset);
            var bucket = events.FirstOrDefault(value => value.Date is { } valueDate
                && valueDate.Year == day.Year && valueDate.Month == day.Month && valueDate.Day == day.Day);
            return new CalendarDay(day, UntimedLast(bucket?.Items?.Select(item => ToItem(item, timezone, culture)) ?? []));
        }).ToArray();
    }

    /// <summary>
    /// The server sorts a legacy "00:00" as midnight, but it is shown as date-only (CalendarTimeFormatter), so it moves
    /// to the untimed entries, ordered by title like the server's date-only entries (ordinal, stable).
    /// </summary>
    internal static CalendarItem[] UntimedLast(IEnumerable<CalendarItem> items)
    {
        var list = items.ToArray();
        return [.. list.Where(item => item.AirTime is not null),
            .. list.Where(item => item.AirTime is null).OrderBy(item => item.Title, StringComparer.Ordinal)];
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

    internal CalendarItem ToItem(CalendarEvent item, TimeZoneInfo timezone, CultureInfo? culture = null) => new(
        item.ContentId!,
        item.Type?.Trim().ToLowerInvariant() ?? string.Empty,
        item.Title ?? string.Empty,
        item.EpisodeTitle,
        item.SeriesId,
        item.SeasonNumber,
        item.EpisodeNumber,
        _browse.Resolve(item.PosterUrl),
        item.PosterThumbhash,
        item.Watched == true,
        (item.Badges ?? []).Select(BadgeLabel).OfType<string>().ToArray(),
        DisplayAirTime(item.AirAt, item.AirTime, timezone, culture));

    /// <summary>
    /// CalendarModels.kt calendarBadgeLabel (Android 64ae5f08c, Apple a82ff603): the web's labels; a movie is
    /// listed on its first home release, tagged digital or physical. Unknown badges are hidden.
    /// </summary>
    internal static string? BadgeLabel(string badge) => badge switch
    {
        "series_premiere" => "PREMIERE",
        "season_premiere" => "NEW SEASON",
        "finale" => "FINALE",
        "digital" => "DIGITAL",
        "physical" => "PHYSICAL",
        _ => null,
    };

    /// <summary>CalendarTimeFormatter: authoritative instant first; legacy midnight means date-only.</summary>
    internal static string? DisplayAirTime(DateTimeOffset? airAt, string? airTime, TimeZoneInfo timezone, CultureInfo? culture = null)
    {
        culture ??= CultureInfo.CurrentUICulture;
        if (airAt is { } instant)
        {
            return CalendarLocale.Time(TimeOnly.FromDateTime(TimeZoneInfo.ConvertTime(instant, timezone).DateTime), culture);
        }

        if (string.IsNullOrWhiteSpace(airTime) || airTime == "00:00")
        {
            return null;
        }

        return TimeOnly.TryParse(airTime, CultureInfo.InvariantCulture, DateTimeStyles.None, out var wallClock)
            ? CalendarLocale.Time(wallClock, culture)
            : airTime;
    }
}
