using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.UI.Xaml;

namespace Bale.Xbox;

public sealed partial class PlayerPage
{
    private RustSurface? _rustVersionNotice;
    private RustSurface? _rustBufferingNotice;

#if DEBUG_SERVER
    private long? _debugVersionNoticeAt;

    internal void DebugShowVersionNotice() => _debugVersionNoticeAt = Environment.TickCount64;

    internal void DebugShowBufferingNotice()
    {
        _bufferingNotice = BufferingQualityNotice.Lowered;
        _bufferingNoticeLeft = BufferingQualityController.NoticeMs;
        _bufferingNoticeShownAt = null;
    }

    internal string DebugRustNotices =>
        RustSurface.DebugLine("version_notice", _rustVersionNotice, VersionNoticeText.Text) +
        RustSurface.DebugLine("buffering_notice", _rustBufferingNotice, BufferingNoticeText.Text);
#endif

    private void UpdateVersionNotice()
    {
        try
        {
            var now = Environment.TickCount64;
#if DEBUG_SERVER
            if (_active && !_leaving && _debugVersionNoticeAt is { } demo && now - demo < PlaybackVersionNotice.HideMilliseconds)
            {
                ShowVersionNotice("Playback version changed", demo, now);
                return;
            }
#endif
            if (!_active || _leaving || _suspended || _state is not ("playing" or "paused")
                || _attempt is not { Plan: { } plan, Start: { } start, Media: { Started: true, FailureQueued: false } } attempt)
            {
                VersionNotice.Visibility = Visibility.Collapsed;
                _rustVersionNotice?.Dispose();
                return;
            }
            var notice = attempt.VersionNotice;
            notice.Observe(plan, attempt.Request.Selection, attempt.Request.Detail.Versions,
                start.ClientCapabilities.VideoDecode, now);
            if (!notice.Visible(now))
            {
                VersionNotice.Visibility = Visibility.Collapsed;
                _rustVersionNotice?.Dispose();
                return;
            }
            ShowVersionNotice(notice.Text!, notice.ShownAtMilliseconds!.Value, now);
        }
        catch (Exception ex) { LogFailure("version notice", ex); }
    }

    private void ShowVersionNotice(string message, long start, long now)
    {
        VersionNoticeText.Text = message;
        VersionNotice.Visibility = Visibility.Visible;
        if (RustPlayerSwitch.Enabled)
        {
            VersionNoticeSlide.X = 0;
            if (_rustVersionNotice?.Drawing != true) VersionNotice.Opacity = 1;
            (_rustVersionNotice ??= new RustSurface(VersionNotice, VersionNoticeIcon))
                .Show(start, PlaybackVersionNotice.HideMilliseconds);
            return;
        }
        _rustVersionNotice?.Dispose();
        // TvPlayerNoticeOverlay.kt: fade and slide from half the pill's width, then fade on exit.
        var elapsed = now - start;
        var enter = Math.Clamp(elapsed / 300.0, 0, 1);
        VersionNotice.Opacity = Math.Min(enter, Math.Clamp((PlaybackVersionNotice.HideMilliseconds - elapsed) / 300.0, 0, 1));
        VersionNoticeSlide.X = -VersionNotice.ActualWidth / 2 * (1 - enter);
    }
}
