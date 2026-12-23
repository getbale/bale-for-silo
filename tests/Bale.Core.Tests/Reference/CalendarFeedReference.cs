// The C# originals of the Calendar's data before the Rust port (docs/rust-port.md, "Page data"), for differential tests
// only: CalendarFeed with its month, day and release.
using System.Globalization;
using Bale.Core.Api;
using Bale.Core.Api.Api.V2.Calendar;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests.Reference;

/// <summary>Reads a complete Calendar month in the viewer's time zone.</summary>
internal sealed class CalendarFeedReference
{
    private readonly SiloApiClient _api;
    private readonly BrowseFeed _browse;
    public CalendarFeedReference(SiloApiClient api, BrowseFeed browse)
    {
        _api = api;
        _browse = browse;
    }

    public async Task<CalendarMonthReference> LoadMonthAsync(DateOnly date, CalendarFilter filter, TimeZoneInfo timezone,
        CultureInfo culture, CancellationToken cancellationToken = default)
    {
        var month = CalendarDayViewState.Month(date);
        var days = await LoadRangeAsync(month.Start, month.End, filter, timezone, culture, cancellationToken).ConfigureAwait(false);
        return new CalendarMonthReference(month.Start, days);
    }

    private async Task<CalendarDay[]> LoadRangeAsync(DateOnly start, DateOnly end, CalendarFilter filter,
        TimeZoneInfo timezone, CultureInfo culture, CancellationToken cancellationToken)
    {
        var zone = CalendarFeed.TimezoneId(timezone);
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
            return ReferenceCalendarLocale.Time(TimeOnly.FromDateTime(TimeZoneInfo.ConvertTime(instant, timezone).DateTime), culture);
        }

        if (string.IsNullOrWhiteSpace(airTime) || airTime == "00:00")
        {
            return null;
        }

        return TimeOnly.TryParse(airTime, CultureInfo.InvariantCulture, DateTimeStyles.None, out var wallClock)
            ? ReferenceCalendarLocale.Time(wallClock, culture)
            : airTime;
    }
}

/// <summary>One release, retaining its own identity even when its detail target is the parent series.</summary>
internal sealed record CalendarItem(
    string ContentId,
    string Type,
    string Title,
    string? EpisodeTitle,
    string? SeriesId,
    long? SeasonNumber,
    long? EpisodeNumber,
    Uri? PosterUrl,
    string? PosterThumbhash,
    bool Watched,
    IReadOnlyList<string> Badges,
    string? AirTime)
{
    public bool IsEpisode => Type == "episode";

    /// <summary>A whole season, listed by its own date while its first episode has none. <see cref="ContentId"/> is the season's.</summary>
    public bool IsSeasonPremiere => Type == "season_premiere";

    /// <summary>tvCalendarDetailTarget: incomplete episode hierarchies open the item itself.</summary>
    public SeriesDetailEntry? SeriesEntry =>
        IsEpisode && SeriesId?.Trim() is { Length: > 0 } series && SeasonNumber is { } season
            ? new SeriesDetailEntry(series, season, ContentId)
            : null;
}

internal sealed record CalendarDay(DateOnly Date, IReadOnlyList<CalendarItem> Items);

/// <summary>One complete month response, including days with no releases.</summary>
internal sealed record CalendarMonthReference(DateOnly Start, IReadOnlyList<CalendarDay> Days)
{
    public IReadOnlyList<CalendarItem> Releases(DateOnly date) =>
        date.Year == Start.Year && date.Month == Start.Month ? Days[date.Day - 1].Items : [];
}
