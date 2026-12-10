using System.Globalization;

namespace Bale.Core.Detail;

/// <summary>
/// One spelling for an episode everywhere it shows: "S01E01" (owner, 2026-11-17). The official TV apps use it
/// under the season row but "S1E1", "S1 · E1" and "S1:E1" elsewhere (Resume, Calendar, Play button, player
/// title, Up Next); Bale keeps the season row's form throughout.
/// </summary>
public static class EpisodeCode
{
    /// <summary>
    /// "S01E01"; "E01" without a season. Numbers above 99 keep all their digits. A multi-episode file (the
    /// server's episode_number_end, Android ad1e17c33 / Apple 45978a13) prints its range with an en dash:
    /// "S12E15–E16". An end at or below the first number prints the single code.
    /// </summary>
    public static string Format(long? season, long episode, long? end = null)
    {
        var code = season is { } s
            ? string.Create(CultureInfo.InvariantCulture, $"S{s:00}E{episode:00}")
            : string.Create(CultureInfo.InvariantCulture, $"E{episode:00}");
        return end is { } last && last > episode
            ? string.Create(CultureInfo.InvariantCulture, $"{code}\u2013E{last:00}")
            : code;
    }
}
