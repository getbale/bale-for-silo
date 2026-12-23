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
