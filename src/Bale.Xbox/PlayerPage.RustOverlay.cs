using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

using static Bale.Xbox.Services.RustOverlayPieces;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-player`, second part: native/bale-ui draws the skip pill, the buffering pill and the Up Next
/// card in the controls' host. The XAML elements stay laid out, invisible, and keep focus, keys and actions; each tick
/// (and each focus change on them) reads their places, colours and text into pieces, sent only when they changed.
/// Countdown fills run as one composition animation each: a fill is sent again only when its timer starts, freezes or
/// resumes (the skip pill's grows over IntroSkipPrompt.PromptMs, the buffering pill's shrinks over the controller's
/// 15 s; both freeze while paused, as in XAML), never per tick.
/// </summary>
public sealed partial class PlayerPage
{
    private readonly RustAvatarPicture _rustUpNextStill = new();
    private string? _rustOverlaySent;
    private bool _rustOverlayShown;
    private bool _rustOverlayHooked;
    // The Up Next card's own background and border while Rust draws them.
    private (Brush? Background, Brush? Border)? _upNextChrome;
    // The skip fill as sent: its pill run, progress and whether it ran; re-sent when the run or running changes.
    private (int Run, double Progress, bool Running, double SeenProgress)? _skipFill;
    // The buffering fill as sent: the pill's deadline and remaining time it was computed from, and the result.
    private (long? Deadline, long Remaining, double From, double Ms)? _bufferingFill;

    /// <summary>OnTick's last step, and a focus change on a pill or the card: the overlay as XAML has it now.</summary>
    private void UpdateRustOverlay()
    {
        var wanted = RustPlayerSwitch.Enabled && _active && !_leaving && (SkipPillVisible || BufferingPillVisible || UpNextVisible || _feedback is not null || _buffering || _startVisible);
        if (!wanted)
        {
            if (_rustOverlayShown) HideRustOverlay();
            return;
        }
        if (!EnsureRustPlayer() || _rustControls is not { } rust || _rustControlsHost is not { } host) return;
        HookRustOverlayFocus();
        _rustUpNextStill.Show(UpNextVisible ? _nextEpisode?.StillUrl : null, RefreshRustStill);
        _rustOverlayShown = true;
        host.Visibility = Visibility.Visible;
        SetXamlOverlayShown(false);
        var parts = new[]
        {
            SkipPillVisible ? SkipPieces(host) : null,
            BufferingPillVisible ? BufferingPieces(host) : null,
            UpNextVisible ? UpNextPieces(host) : null,
            FeedbackPieces(host.ActualWidth, host.ActualHeight),
            BufferingPieces(host.ActualWidth, host.ActualHeight),
            StartPieces(0), StartPieces(1), StartPieces(2),
        };
        if (!SkipPillVisible) _skipFill = null;
        if (!BufferingPillVisible) _bufferingFill = null;
        var json = OverlayJson(parts);
        if (json == _rustOverlaySent) return;
        _rustOverlaySent = json;
        rust.PlayerOverlay(json);
    }

    private async void RefreshRustStill()
    {
        await Dispatcher.RunIdleAsync(_ => UpdateRustOverlay());
    }

    private void HideRustOverlay()
    {
        _rustUpNextStill.Show(null, RefreshRustStill);
        _rustOverlayShown = false;
        _skipFill = null;
        _bufferingFill = null;
        if (_rustControls is { IsOpen: true } rust && _rustOverlaySent is not null) rust.PlayerOverlay("""{"parts":[[],[],[],[],[],[],[],[]]}""");
        _rustOverlaySent = null;
        SetXamlOverlayShown(true);
        if (_rustControlsHost is { } host && !_controls.Visible) host.Visibility = Visibility.Collapsed;
    }

    /// <summary>CloseRustPlayer: the XAML overlay shows again.</summary>
    private void RustOverlayClosed()
    {
        _rustUpNextStill.Show(null, RefreshRustStill);
        _rustOverlayShown = false;
        _rustOverlaySent = null;
        _skipFill = null;
        _bufferingFill = null;
        SetXamlOverlayShown(true);
    }

    private void SetXamlOverlayShown(bool shown)
    {
        SkipPillHost.Opacity = shown ? 1 : 0;
        BufferingPill.Opacity = shown ? 1 : 0;
        if (UpNextCard.Child is Panel card)
            foreach (var child in card.Children)
                child.Opacity = shown ? 1 : 0;
        if (!shown && _upNextChrome is null)
        {
            _upNextChrome = (UpNextCard.Background, UpNextCard.BorderBrush);
            UpNextCard.Background = null;
            UpNextCard.BorderBrush = null;
        }
        else if (shown && _upNextChrome is { } chrome)
        {
            UpNextCard.Background = chrome.Background;
            UpNextCard.BorderBrush = chrome.Border;
            _upNextChrome = null;
        }
    }

    private void HookRustOverlayFocus()
    {
        if (_rustOverlayHooked) return;
        _rustOverlayHooked = true;
        foreach (var control in new Control[] { SkipPillButton, BufferingPrimaryButton, BufferingSecondaryButton, UpNextPlayButton, UpNextHideButton })
        {
            control.GotFocus += (_, _) => UpdateRustOverlay();
            control.LostFocus += (_, _) => UpdateRustOverlay();
        }
    }

    private List<Piece> SkipPieces(UIElement host)
    {
        var pieces = new List<Piece>();
        Fill? fill = null;
        if (_skipMarkers.Pill is { Timed: true } pill)
        {
            // The model gives the progress only; a change since the last tick means it runs.
            var running = _skipFill is not { } last || last.Run != pill.Run ? pill.Progress < 1
                : pill.Progress != last.SeenProgress;
            if (_skipFill is not { } sent || sent.Run != pill.Run || sent.Running != running)
                _skipFill = (pill.Run, pill.Progress, running, pill.Progress);
            else
                _skipFill = sent with { SeenProgress = pill.Progress };
            var (_, from, run, _) = _skipFill.Value;
            fill = new Fill(from, 1, run ? (1 - from) * IntroSkipPrompt.PromptMs : 0, Grow: false);
        }
        else _skipFill = null;
        Snapshot(SkipPillHost, host, pieces, SkipPillHost, fills: fill is { } f ? new() { [SkipPillFill] = f } : null);
        return pieces;
    }

    private List<Piece> BufferingPieces(UIElement host)
    {
        var pieces = new List<Piece>();
        if (_bufferingController?.Pill is not { } pill) return pieces;
        if (_bufferingFill is not { } sent || sent.Deadline != pill.DeadlineMs || sent.Remaining != pill.RemainingMs)
        {
            var left = pill.DeadlineMs is { } deadline ? Math.Max(0, deadline - Environment.TickCount64) : pill.RemainingMs;
            var from = Math.Clamp(left / (double)BufferingQualityController.PromptMs, 0, 1);
            _bufferingFill = (pill.DeadlineMs, pill.RemainingMs, from, pill.DeadlineMs is null ? 0 : left);
        }
        var (_, _, start, ms) = _bufferingFill.Value;
        // As UpdateBufferingPill: the fill's width is the pill's times the time left.
        var fill = new Fill(start, 0, ms, Grow: true, Width: BufferingPill.ActualWidth);
        Snapshot(BufferingPill, host, pieces, BufferingPill, fills: new() { [BufferingPillFill] = fill });
        return pieces;
    }

    private List<Piece> UpNextPieces(UIElement host)
    {
        var pieces = new List<Piece>();
        // The card's own chrome, as it was before Rust took it.
        if (_upNextChrome is { } chrome)
            pieces.Add(BoxPiece(Bounds(UpNextCard, host), UpNextCard.CornerRadius.TopLeft * DrawnScale(UpNextCard, host),
                chrome.Background, chrome.Border, UpNextCard.BorderThickness.Left * DrawnScale(UpNextCard, host), 1));
        if (UpNextCard.Child is Panel card)
            foreach (var child in card.Children.OfType<FrameworkElement>())
            {
                Snapshot(child, host, pieces, child, fills: null);
                if (child is Border frame && ReferenceEquals(child, UpNextStill.Parent)
                    && _rustUpNextStill.PathOnDisk is { } path && UpNextStill.ActualWidth > 0 && UpNextStill.ActualHeight > 0)
                    pieces.Add(new PictureP(Bounds(UpNextStill, host), frame.CornerRadius.TopLeft * DrawnScale(frame, host), path));
            }
        return pieces;
    }

}
