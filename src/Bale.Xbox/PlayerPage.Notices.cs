using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// The player's toasts (ui-components B.3 item 6; the player has no top bar, so they sit on the content's top-right
/// corner): the version notice (TvPlayerViewModel.kt showPlayerMessage) and the buffering-quality notice. Core still
/// decides when each is due; each due notice is shown once and times itself (TM-17).
/// </summary>
public sealed partial class PlayerPage
{
    /// <summary>The version notice shown (its Core start time) and its toast, to show each notice once.</summary>
    private long? _versionToastAt;
    private long _versionToast;

    private bool VersionToastShowing => _versionToast != 0 && Toasts.IsShowing(_versionToast);

#if DEBUG_SERVER
    private long? _debugVersionNoticeAt;

    internal void DebugShowVersionNotice() => _debugVersionNoticeAt = Environment.TickCount64;

    internal void DebugShowBufferingNotice() => _bufferingNotice = BufferingQualityNotice.Lowered;
#endif

    private void UpdateVersionNotice()
    {
        try
        {
            var now = Environment.TickCount64;
#if DEBUG_SERVER
            if (_active && !_leaving && _debugVersionNoticeAt is { } demo && now - demo < PlaybackVersionNotice.HideMilliseconds)
            {
                ShowVersionToast("Playback version changed", demo);
                return;
            }
#endif
            if (!_active || _leaving || _suspended || _state is not ("playing" or "paused")
                || _attempt is not { Plan: { } plan, Start: { } start, Media: { Started: true, FailureQueued: false } } attempt)
            {
                HideVersionToast();
                return;
            }
            var notice = attempt.VersionNotice;
            notice.Observe(plan, attempt.Request.Selection, attempt.Request.Detail.Versions,
                start.ClientCapabilities.VideoDecode, now);
            if (notice.Visible(now)) ShowVersionToast(notice.Text!, notice.ShownAtMilliseconds!.Value);
        }
        catch (Exception ex) { LogFailure("version notice", ex); }
    }

    private void ShowVersionToast(string message, long shownAt)
    {
        if (_versionToastAt == shownAt) return;
        _versionToastAt = shownAt;
        _versionToast = Toasts.Show(message);
    }

    /// <summary>The player left or its media went: a version notice still showing goes with it.</summary>
    private void HideVersionToast()
    {
        if (_versionToast != 0) Toasts.Hide(_versionToast);
    }
}
