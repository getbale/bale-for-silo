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
        ? $"content={DebugNavigationHistory.Identity(entry.Line?.Title.ContentId ?? entry.ContentId)} episode={DebugNavigationHistory.Identity(entry.Episode ?? "none")}"
        : string.Empty;

    /// <summary>
    /// loading, loaded, not-found or failed; "loaded" once the title, a series' seasons and Play's own detail are in and
    /// it is known what Auto goes by.
    /// </summary>
    internal string DebugNavigationState
    {
        get
        {
            if (_rust is null || _page?.Progress() is not { } progress) return "loading";
            var waits = !progress.SeasonsRead || progress.PlayLoading || _entry.Auto is null;
            return progress.State == "loaded" && waits ? "loading" : progress.State;
        }
    }

    internal async Task<(string Status, string Body)> DebugSelectPlaybackAsync(DebugNavigationRequest request, CancellationToken cancellation)
    {
        if (DebugNavigationState != "loaded" || _page is not { } page || _rust is not { } rust)
            return ("409 Conflict", "Detail is not ready\n");
        if (!request.MatchesTarget(page.Line()?.Title.ContentId, page.Play()?.Id))
            return ("409 Conflict", "requested content is not the Detail Play target\n");
        if (request.FileId is not null)
        {
            if (Session.Client is not { } client || page.Play()?.Id is not { } target)
                return ("409 Conflict", "Detail Play target is not ready\n");
            var profile = client.ProfileId;
            var picks = _entry.TrackPicks;
            bool Current() => ReferenceEquals(page, _page) && DebugNavigationState == "loaded" && page.Play()?.Id == target
                && picks == _entry.TrackPicks && ReferenceEquals(client, Session.Client) && profile == client.ProfileId;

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
            if (!request.SelectFile(refreshed, _entry.Picks))
                return ("404 Not Found", "unknown file id for the Detail Play target (checked fresh server detail)\n");

            // Keep the details line, the selectors and Play on the same inventory.
            page.TakeTracks(refreshed, withPosition: true);
        }
        if (page.Play() is null) return ("409 Conflict", "Detail has no Play\n");
        // The first button is Play where there is one.
        rust.FocusAction(0);
        return ("200 OK", "");
    }

    internal Task DebugOpenPlayerAsync(DebugNavigationRequest request) => _page is { } page && page.Play() is { } play
        ? PlayAsync(page, play.Id, play.EpisodeNumberEnd, request.StartSeconds, exactStart: request.StartSeconds is not null)
        : Task.CompletedTask;

    internal string DebugSelection =>
        $"Selection: content={_page?.Play()?.Id ?? "none"} file={_entry.Picks.For(_page?.Line()?.Playable).FileId ?? "auto"}\n";
}
#endif
