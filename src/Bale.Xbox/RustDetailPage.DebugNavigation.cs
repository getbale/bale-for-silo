#if DEBUG_SERVER
using Bale.Core.Detail;
using Bale.Xbox.Services;
using Microsoft.Kiota.Abstractions;

namespace Bale.Xbox;

/// <summary>
/// The debug `open` and `play` routes on Detail (DebugServer.Navigation.cs): wait for the title and its Play target,
/// pick an exact file when asked, focus Play, and start the player on Play's target.
/// </summary>
public sealed partial class RustDetailPage
{
    /// <summary>The navlog line's parameters for a Detail entry.</summary>
    internal static string DebugHistoryParameters(object? parameter) => parameter is RustDetailEntry entry
        ? $"content={DebugNavigationHistory.Identity(entry.ContentId)} episode={DebugNavigationHistory.Identity(entry.EpisodeId ?? "none")}"
        : string.Empty;

    /// <summary>
    /// loading, loaded, not-found or failed; "loaded" once the title, a series' seasons and Play's own detail are in and
    /// the audio capabilities are known (as the C# page's state).
    /// </summary>
    internal string DebugNavigationState => LoadState != "loaded" ? LoadState
        : _rust is null || !SeasonsRead || _playDetailLoading || _audioCapabilities is null ? "loading" : "loaded";

    internal async Task<(string Status, string Body)> DebugSelectPlaybackAsync(DebugNavigationRequest request, CancellationToken cancellation)
    {
        if (DebugNavigationState != "loaded" || _detail is not { } detail || _rust is not { } rust)
            return ("409 Conflict", "Detail is not ready\n");
        if (!request.MatchesTarget(detail.ContentId, PlayTarget))
            return ("409 Conflict", "requested content is not the Detail Play target\n");
        if (request.FileId is not null)
        {
            if (Session.Client is not { } client || PlayTarget is not { } target)
                return ("409 Conflict", "Detail Play target is not ready\n");
            var profile = client.ProfileId;
            var revision = _trackChoiceRevision;
            bool Current() => ReferenceEquals(rust, _rust) && DebugNavigationState == "loaded" && _detail?.ContentId == detail.ContentId
                && PlayTarget == target && revision == _trackChoiceRevision && ReferenceEquals(client, Session.Client)
                && profile == client.ProfileId;

            ItemDetail refreshed;
            try
            {
                // GetAsync reuses a five-minute preloaded inventory; an exact debug pick must see the fresh one, as the
                // CLI's detail does, before declaring a file unknown.
                refreshed = await client.Detail.LoadAsync(target, cancellation);
            }
            catch (ApiException ex) when (ex.ResponseStatusCode == 404)
            {
                cancellation.ThrowIfCancellationRequested();
                return Current()
                    ? ("404 Not Found", "Detail Play target no longer exists on the server\n")
                    : ("409 Conflict", "Detail target, playback choices or profile changed during file refresh\n");
            }
            cancellation.ThrowIfCancellationRequested();
            if (!Current()) return ("409 Conflict", "Detail target, playback choices or profile changed during file refresh\n");
            if (refreshed.ContentId != target || refreshed.PlaysEpisodes)
                return ("409 Conflict", "server detail does not describe the Detail Play target\n");
            if (!request.SelectFile(refreshed, _selections))
                return ("404 Not Found", "unknown file id for the Detail Play target (checked fresh server detail)\n");

            // Keep the details line, the selectors and Play on the same inventory; keep concurrent flag edits.
            if (detail.PlaysEpisodes)
            {
                _playDetail = refreshed;
                _playDetailFor = refreshed.ContentId;
            }
            else _detail = _detail! with
            {
                Versions = refreshed.Versions,
                PlaybackVariants = refreshed.PlaybackVariants,
                LastFileId = refreshed.LastFileId,
                LastEditionKey = refreshed.LastEditionKey,
                PlaybackPositionSeconds = refreshed.PlaybackPositionSeconds,
                EffectiveSubtitleLanguage = refreshed.EffectiveSubtitleLanguage,
                EffectiveSubtitleMode = refreshed.EffectiveSubtitleMode,
                EffectiveShowForcedSubtitles = refreshed.EffectiveShowForcedSubtitles,
                EffectiveSubtitleTrackSignature = refreshed.EffectiveSubtitleTrackSignature,
            };
        }
        Show(rust);
        var play = -1;
        for (var i = 0; i < _actions.Count; i++)
            if (_actions[i].Kind == "play") { play = i; break; }
        if (play < 0) return ("409 Conflict", "Detail has no Play\n");
        _entry.Card = null;
        _entry.Action = "play";
        rust.FocusAction(play);
        return ("200 OK", "");
    }

    internal async Task DebugOpenPlayerAsync(DebugNavigationRequest request)
    {
        if (_detail is not { } detail || Session.Client is not { } client || PlayTarget is null || PlaybackDetail is null) return;
        await OpenPlayerAsync(detail, client, request.StartSeconds, exactStart: request.StartSeconds is not null);
    }

    internal string DebugSelection => $"Selection: content={PlayTarget ?? "none"} file={_selections.For(PlaybackDetail).FileId ?? "auto"}\n";
}
#endif
