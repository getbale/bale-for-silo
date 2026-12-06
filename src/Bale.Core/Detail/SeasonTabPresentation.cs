namespace Bale.Core.Detail;

/// <summary>Count and progress shown by the season tab, using the rollup already in the season list.</summary>
public readonly record struct SeasonTabPresentation(string CountLabel, string AccessibleCount, double WatchedFraction)
{
    public static SeasonTabPresentation For(SeasonChoice? season)
    {
        var total = Math.Max(0, season?.EpisodeCount ?? 0);
        var watched = Math.Max(0, season?.WatchedCount ?? 0);
        var unplayed = Math.Max(0, season?.UnplayedCount ?? total - watched);
        var started = season is { Played: false } && watched > 0 && unplayed > 0;
        var episodes = Episodes(started ? unplayed : total);

        // detail_episodesLeft uses the short form on the tab and spells out episodes for narration.
        return started
            ? new($"{unplayed} left", $"{episodes} left", watched < total ? (double)watched / total : 0)
            : new(episodes, episodes, 0);
    }

    private static string Episodes(long count) => count == 1 ? "1 episode" : $"{count} episodes";
}
