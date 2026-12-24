// The C# original, before the Rust port (docs/rust-port.md, "Page data"), for differential tests only.
using Bale.Core.Api.Models;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// A season tab: its name, the count shown while focused, a started season's watched share, and the count as Narrator
/// says it ("4 episodes left").
/// </summary>
internal sealed record RustSeasonTab(string Name, string Count, double Watched, string AccessibleCount);

/// <summary>Count and progress shown by the season tab, using the rollup already in the season list.</summary>
internal static class SeasonTabPresentation
{
    public static RustSeasonTab For(string name, Season season)
    {
        var total = Math.Max(0, season.EpisodeCount ?? 0);
        var watched = Math.Max(0, season.UserData?.WatchedCount ?? 0);
        var unplayed = Math.Max(0, season.UserData?.UnplayedCount ?? total - watched);
        var started = season.UserData?.Played != true && watched > 0 && unplayed > 0;
        var episodes = Episodes(started ? unplayed : total);

        // detail_episodesLeft uses the short form on the tab and spells out episodes for narration.
        return started
            ? new(name, $"{unplayed} left", watched < total ? (double)watched / total : 0, $"{episodes} left")
            : new(name, episodes, 0, episodes);
    }

    private static string Episodes(long count) => count == 1 ? "1 episode" : $"{count} episodes";
}
