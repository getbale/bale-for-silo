using Bale.Core;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// Back from the player to a series (behavior-spec PM-Series-5, RT-5): the page selects the episode that played, or the next
/// one once that was finished.
/// </summary>
public sealed partial class RustDetailPage
{
    // What the player recorded, until this visit's seasons are read.
    private SeriesPlaybackReturn? _landing;

    /// <summary>
    /// Takes the player's record on every visit, so that no later one finds an old one; only a Back uses it.
    /// </summary>
    private void TakeLanding()
    {
        var played = SeriesReturn.Take(_entry.ContentId);
        _landing = _returning ? played : null;
    }

    /// <summary>Makes the landed episode the remembered one and gives its season's number; null without a landing.</summary>
    private async Task<long?> LandAsync(SiloClient client, ItemDetail detail, IReadOnlyList<SeasonChoice> seasons, CancellationToken token)
    {
        if (_landing is not { } landing) return null;
        _landing = null;
        try
        {
            landing = await PlaybackUpNext.LandingAsync(landing, seasons,
                number => client.Detail.EpisodesAsync(detail.ContentId, number, token));
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
            return null;
        }
        catch (Exception ex)
        {
            // The episode that played stays, as when nothing follows it.
            Log.Error("Rust detail: playback return", ex);
        }
        _episodeId = landing.EpisodeId;
        if (landing.EpisodeId == _entry.Played) return landing.SeasonNumber;
        // Playback moved on, so the hero shows the new episode; else it stays as it was left (the series or the episode).
        _entry.EpisodeId = landing.EpisodeId;
        _entry.EpisodeSeason = landing.SeasonNumber;
        _seriesOverview = false;
        return landing.SeasonNumber;
    }
}
