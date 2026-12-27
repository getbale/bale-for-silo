using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Media.Playback;

namespace Bale.Xbox;

/// <summary>
/// The server lost this session (idle expiry, restart, eviction: 404 playback_session_not_found, silo-server 60ee5122) on a
/// progress post or a replan. As Android does (PlaybackSessionLifecycle.kt handleSessionMissing, 64b73d366; TV
/// tvPausedWhenReady), the player starts a new session from the current position with the same file and tracks, staying
/// paused when the viewer was paused. The lost session gets no stop post. One renewal per loss
/// (<see cref="PlaybackSessionRenewalGate"/>): a session lost again right after fails as before. A media 404/410 never
/// renews by itself: the failure replan that follows it confirms the loss (PlaybackSessionLoss.Decide).
/// </summary>
public sealed partial class PlayerPage
{
    private readonly PlaybackSessionRenewalGate _renewalGate = new();

    /// <summary>
    /// A failure that says the server lost the session: renew (once) and return true, so the caller starts nothing else.
    /// False leaves the caller's own handling in place.
    /// </summary>
    private bool RenewedLostSession(Attempt attempt, Exception error, PlaybackSessionLossSource source) =>
        PlaybackSessionLoss.Decide(source, error) == PlaybackSessionLossAction.Renew && RenewedLostSession(attempt, source);

    /// <summary>The same for a session that is known to be lost.</summary>
    private bool RenewedLostSession(Attempt attempt, PlaybackSessionLossSource source)
    {
        if (!_active || _leaving || _suspended || !ReferenceEquals(_attempt, attempt)) return false;
        // Another request of this attempt already found the loss: its renewal replaces everything.
        if (attempt.Renewing) return true;
        if (!_renewalGate.TryRenew())
        {
            Log.Info($"player: session lost again right after a renewal source={source}; not renewing");
            return false;
        }
        attempt.Renewing = true;
        _ = RenewLostSessionAsync(attempt, source);
        return true;
    }

    private async Task RenewLostSessionAsync(Attempt attempt, PlaybackSessionLossSource source)
    {
        // Off the caller's stack: the heartbeat that found the loss must finish before the restart waits for it.
        await Task.Yield();
        try
        {
            while (_starting && _active && !_leaving) await Task.Delay(50);
            if (!_active || _leaving || _suspended || !ReferenceEquals(_attempt, attempt)) return;
            var position = SourcePosition(attempt);
            var paused = attempt.Media is { Opened: true, Player: { } player }
                ? player.PlaybackSession.PlaybackState == MediaPlaybackState.Paused
                : attempt.Media?.StartPaused ?? false;
            Log.Info($"player: session lost source={source.ToString().ToLowerInvariant()}; renewing at {position:0.###} paused={paused}");
            if (attempt.Attached && attempt.Services is { } services && attempt.SessionId is { } sessionId)
            {
                // No stop post: the server has nothing to stop. StopSessionAsync skips an unattached attempt.
                attempt.Attached = false;
                try { await services.Reporter.AbandonLostSessionAsync(sessionId); }
                catch (Exception ex) { LogFailure("lost session journal", ex); }
            }
            var plan = attempt.Plan;
            var request = attempt.Request with
            {
                Selection = PlaybackSessionLoss.RenewalSelection(attempt.Request.Selection,
                    plan?.Source?.MediaFileId ?? attempt.Start?.FileId, plan?.SelectedTracks?.Audio?.Index,
                    plan?.SelectedTracks?.Subtitle?.Index),
                StartPaused = paused,
            };
            // Without a picture so far there is no place to go on from: the start is made again as it was.
            _request = attempt.HasPlayed ? request with { OverridePosition = position, SuppressResumeRewind = true } : request;
            await StartAttemptAsync();
        }
        catch (Exception ex) { LogFailure("session renewal", ex); }
    }
}
