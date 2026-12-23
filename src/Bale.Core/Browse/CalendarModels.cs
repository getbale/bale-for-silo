using Bale.Core.Detail;

namespace Bale.Core.Browse;

/// <summary>The three TV calendar views (TvCalendarScreen.FilterBar).</summary>
public enum CalendarFilter
{
    Following,
    Trending,
    All,
}

public static class CalendarFilters
{
    public static CalendarFilter FromPreference(string? value) => value?.Trim().ToLowerInvariant() switch
    {
        "trending" => CalendarFilter.Trending,
        "all" or "everything" => CalendarFilter.All,
        _ => CalendarFilter.Following,
    };

    public static string Preference(CalendarFilter filter) => filter.ToString().ToLowerInvariant();
}

/// <summary>One release, retaining its own identity even when its detail target is the parent series.</summary>
public sealed record CalendarItem(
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

    /// <summary>TvCalendarScreen uses prose, not Home's zero-padded TvEpisodeTag.</summary>
    public string? Subtitle
    {
        get
        {
            var parts = new List<string>();
            if (IsEpisode)
            {
                if (SeasonNumber is { } season && EpisodeNumber is { } episode)
                {
                    parts.Add(Detail.EpisodeCode.Format(season, episode));
                }

                if (!string.IsNullOrWhiteSpace(EpisodeTitle))
                {
                    parts.Add(EpisodeTitle);
                }
            }
            else if (Type == "movie")
            {
                parts.Add("Movie");
            }

            return parts.Count > 0 ? string.Join(" · ", parts) : null;
        }
    }

    /// <summary>tvCalendarDetailTarget: incomplete episode hierarchies open the item itself.</summary>
    public SeriesDetailEntry? SeriesEntry =>
        IsEpisode && SeriesId?.Trim() is { Length: > 0 } series && SeasonNumber is { } season
            ? new SeriesDetailEntry(series, season, ContentId)
            : null;
}

public sealed record CalendarDay(DateOnly Date, IReadOnlyList<CalendarItem> Items);

/// <summary>One complete month response, including days with no releases.</summary>
public sealed record CalendarMonth(DateOnly Start, IReadOnlyList<CalendarDay> Days)
{
    public IReadOnlyList<CalendarItem> Releases(DateOnly date) =>
        date.Year == Start.Year && date.Month == Start.Month ? Days[date.Day - 1].Items : [];
}
