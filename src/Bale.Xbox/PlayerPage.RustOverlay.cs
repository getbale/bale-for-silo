using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Xaml.Input;

using static Bale.Xbox.Services.RustOverlayPieces;

namespace Bale.Xbox;

/// <summary>Player layers are sent in drawing order. Each part retains its own Composition visuals and timer.</summary>
public sealed partial class PlayerPage
{
    private const string PlayNextUpLabel = "Play Next Up";
    private readonly RustAvatarPicture _rustUpNextStill = new();
    private string? _rustOverlaySent;
    private bool _rustOverlayShown;
    private enum OverlayFocus { None, Skip, Primary, Keep, PlayNext, Hide }
    private OverlayFocus _overlayFocus;

    private void FocusOverlay(OverlayFocus target)
    {
        if (!EnsureRustPlayer() || _rustControlsHost is not { } host) return;
        _overlayFocus = target;
        _rustControls?.SetFocused(false);
        UpdateRustOverlay();
        host.IsTabStop = true;
        FocusRetry.Until(host, () => _overlayFocus != target || host.Focus(FocusState.Keyboard));
        host.FocusChanged(-1, target switch
        {
            OverlayFocus.Skip => _skipMarkers.Pill?.Label ?? "",
            OverlayFocus.Primary => PrimaryLabel,
            OverlayFocus.Keep => BufferingQualityController.KeepAction,
            OverlayFocus.PlayNext => PlayNextUpLabel,
            _ => "Hide",
        });
    }

    private string PrimaryLabel => _bufferingPillShown == BufferingPillKind.Prompt
        ? BufferingQualityController.LowerAction : BufferingQualityController.UndoAction;

    private void OverlayKey(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key is VirtualKey.Enter or VirtualKey.GamepadA or VirtualKey.Space)
        {
            e.Handled = true;
            if (e.KeyStatus.WasKeyDown) return;
            switch (_overlayFocus)
            {
                case OverlayFocus.Skip: SelectSkipPill(); break;
                case OverlayFocus.Primary: OnBufferingPrimaryClick(sender, e); break;
                case OverlayFocus.Keep: OnBufferingSecondaryClick(sender, e); break;
                case OverlayFocus.PlayNext: _ = AdvanceToNextAsync(); break;
                case OverlayFocus.Hide: DismissUpNext(); break;
            }
        }
        else if (SkipPillHasFocus()) OnSkipPillKeyDown(sender, e);
        else if (BufferingPillHasFocus()) OnBufferingPillKeyDown(sender, e);
        else if (e.Key is VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft)
        {
            e.Handled = true;
            FocusOverlay(OverlayFocus.PlayNext);
        }
        else if (e.Key is VirtualKey.Right or VirtualKey.GamepadDPadRight or VirtualKey.GamepadLeftThumbstickRight)
        {
            e.Handled = true;
            FocusOverlay(OverlayFocus.Hide);
        }
    }

    // The skip fill as sent: its pill run, progress and whether it ran; re-sent when the run or running changes.
    private (int Run, double Progress, bool Running, double SeenProgress)? _skipFill;
    // The buffering fill as sent: the pill's deadline and remaining time it was computed from, and the result.
    private (long? Deadline, long Remaining, double From, double Ms)? _bufferingFill;

    /// <summary>Send changed layers on ticks and focus changes.</summary>
    private void UpdateRustOverlay()
    {
        bool stats = false;
#if DEBUG_SERVER
        stats = DebugStatsVisible && _renderedStatsRows.Count > 0;
#endif
        var wanted = _active && !_leaving && (stats || SkipPillVisible || BufferingPillVisible || UpNextVisible || _feedback is not null || _buffering || _startVisible);
        if (!wanted)
        {
            if (_rustOverlayShown) HideRustOverlay();
            return;
        }
        if (ActualWidth < 1 || ActualHeight < 1 || !EnsureRustPlayer() || _rustControls is not { } rust || _rustControlsHost is not { } host) return;
        _rustUpNextStill.Show(UpNextVisible ? _nextEpisode?.StillUrl : null, RefreshRustStill);
        _rustOverlayShown = true;
        host.Visibility = Visibility.Visible;
        if (host.ActualWidth < 1 || host.ActualHeight < 1) return;
        var parts = new[]
        {
            SkipPillVisible ? SkipPieces(host) : null,
            BufferingPillVisible ? BufferingPieces(host) : null,
            UpNextVisible ? UpNextPieces(host) : null,
            FeedbackPieces(host.ActualWidth, host.ActualHeight),
            BufferingPieces(host.ActualWidth, host.ActualHeight),
            StartPieces(0), StartPieces(1), StartPieces(2),
#if DEBUG_SERVER
            stats ? StatsPieces(rust) : null,
#endif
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
        if (_rustControls is { IsOpen: true } rust && _rustOverlaySent is not null) rust.PlayerOverlay("""{"parts":[[],[],[],[],[],[],[],[],[]]}""");
        _rustOverlaySent = null;
        if (_rustControlsHost is { } host && !_controls.Visible && !OptionsOpen) host.Visibility = Visibility.Collapsed;
    }

    /// <summary>Release images and invalidate the sent model on close.</summary>
    private void RustOverlayClosed()
    {
        _rustUpNextStill.Show(null, RefreshRustStill);
        _rustOverlayShown = false;
        _rustOverlaySent = null;
        _skipFill = null;
        _bufferingFill = null;
    }

    private static TextP Label(Rect rect, string text, int weight, double size, uint color, bool centered = false,
        bool right = false, int lines = 1, double? line = null) =>
        new(rect, text, weight, size, line ?? size * 1.21, color, lines, centered, right, null, 0);

    // Sample once per marker update. Focus, artwork and stats repaints are not timer ticks.
    private void SampleSkipFill()
    {
        if (_skipMarkers.Pill is { Timed: true } pill)
        {
            // The model gives the progress only; a change since the last tick means it runs.
            var running = _skipFill is not { } last || last.Run != pill.Run ? pill.Progress < 1
                : pill.Progress != last.SeenProgress;
            if (_skipFill is not { } sent || sent.Run != pill.Run || sent.Running != running)
                _skipFill = (pill.Run, pill.Progress, running, pill.Progress);
            else
                _skipFill = sent with { SeenProgress = pill.Progress };
        }
        else _skipFill = null;
    }

    private List<Piece> SkipPieces(FrameworkElement host)
    {
        var pieces = new List<Piece>();
        if (_skipMarkers.Pill is not { } current || _rustControls is not { } rust) return pieces;
        Fill? fill = _skipFill is { } timerState
            ? new Fill(timerState.Progress, 1, timerState.Running ? (1 - timerState.Progress) * IntroSkipPrompt.PromptMs : 0, Grow: false)
            : null;
        double width = rust.MeasurePlayer(current.Label, 15.48, 500) + 68;
        pieces.Add(new SkipLiftP(_controls.Visible ? 56 - 200 : 0, _startMotion.AnimationsEnabled));
        double top = host.ActualHeight - 56 - 56;
        double end = host.ActualWidth - 32;
        var box = new Rect(end - width, top, width, 56);
        bool focused = SkipPillHasFocus();
        if (current.Caption is { } caption)
            pieces.Add(Label(new Rect(0, top - 21, end - 12, 15), caption, 500, 12.04, 0xB3FFFFFF, right: true));
        pieces.Add(new BoxP(box, 28, 0xA6000000, 0, 0));
        if (fill is { } timer) pieces.Add(new FillP(box, 28, focused ? 0x66FFFFFFu : 0x24FFFFFFu, timer));
        pieces.Add(new BoxP(box, 28, 0, focused ? 0xFFFFFFFFu : 0x40FFFFFFu, 2));
        pieces.Add(Label(new Rect(box.X, top + 18.63, width, 19), current.Label, 500, 15.48,
            focused ? 0xFFFFFFFFu : 0x8CFFFFFFu, centered: true));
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
        if (_rustControls is not { } rust) return pieces;
        bool prompt = pill.Kind == BufferingPillKind.Prompt;
        var heading = prompt ? BufferingQualityController.PromptTitle : BufferingQualityController.UndoCaption;
        double size = prompt ? 15.48 : 12.04;
        double line = prompt ? 20.64 : size * 1.21;
        double primary = rust.MeasurePlayer(PrimaryLabel, 15.48, 600) + 48;
        double secondary = prompt ? rust.MeasurePlayer(BufferingQualityController.KeepAction, 15.48, 500) + 52 : 0;
        double width = Math.Min(560, 40 + Math.Max(rust.MeasurePlayer(heading, size, 500), primary + (prompt ? secondary + 12 : 0)));
        var box = new Rect(32, 32, width, 84 + line);
        pieces.Add(new BoxP(box, 16, 0xB8000000, 0, 0));
        pieces.Add(new FillP(box, 16, 0x1AFFFFFF, new Fill(start, 0, ms, Grow: true)));
        pieces.Add(Label(new Rect(52, 46, width - 40, line), heading, 500, size, prompt ? 0xFFFFFFFFu : 0xB3FFFFFFu, line: line));
        AddAction(pieces, new Rect(52, 58 + line, primary, 44), PrimaryLabel, OverlayFocus.Primary);
        if (prompt) AddAction(pieces, new Rect(64 + primary, 58 + line, secondary, 44), BufferingQualityController.KeepAction, OverlayFocus.Keep);
        return pieces;
    }

    private void AddAction(List<Piece> pieces, Rect box, string label, OverlayFocus action)
    {
        bool focused = _overlayFocus == action;
        bool card = action is OverlayFocus.PlayNext or OverlayFocus.Hide;
        bool keep = action == OverlayFocus.Keep;
        double size = card ? 13 : 15.48;
        pieces.Add(new BoxP(box, box.Height / 2, focused ? 0xFFEDEDEDu : card ? 0x14FFFFFFu : keep ? 0 : 0x3DFFFFFFu,
            focused ? 0 : card ? 0x1FFFFFFFu : keep ? 0x59FFFFFFu : 0, card ? 0.5 : keep ? 2 : 0));
        pieces.Add(Label(new Rect(box.X, box.Y + (box.Height - size * 1.21) / 2, box.Width, size * 1.21),
            label, keep ? 500 : 600, size, focused ? 0xFF000000u : keep ? 0xCCFFFFFFu : card ? 0xFFEDEDEDu : 0xFFFFFFFFu, centered: true));
    }

    private List<Piece> UpNextPieces(FrameworkElement host)
    {
        var pieces = new List<Piece>();
        if (_nextEpisode is not { } next || _rustControls is not { } rust) return pieces;
        string title = $"{next.Code} · {next.Title}";
        double titleHeight = Math.Min(2 * 14.2 * 1.21, rust.MeasurePlayer(title, 14.2, 600, 310));
        double height = 30 + 12 + 176 + titleHeight + 12.04 * 1.21 + 32 + 40;
        double x = host.ActualWidth - 48 - 340, y = host.ActualHeight - 26 - height;
        pieces.Add(new BoxP(new Rect(x, y, 340, height), 14, 0xF3131417, 0x1AFFFFFF, 1));
        x += 15;
        y += 15;
        pieces.Add(Label(new Rect(x, y, 310, 12), "UP NEXT", 600, 9.46, 0x99EDEDED, line: 12) with { Spacing = 9.46 * 0.14 });
        var still = new Rect(x, y + 22, 310, 176);
        pieces.Add(new BoxP(still, 8, 0x14FFFFFF, 0, 0));
        if (_rustUpNextStill.PathOnDisk is { } path) pieces.Add(new PictureP(still, 8, path));
        y += 208;
        pieces.Add(Label(new Rect(x, y, 310, titleHeight), title, 600, 14.2, 0xFFEDEDED, lines: 2));
        y += titleHeight + 10;
        if (_upNext.Countdown is { } seconds)
            pieces.Add(Label(new Rect(x, y, 310, 15), $"Starts in {seconds}", 400, 12.04, 0x99EDEDED));
        y += 12.04 * 1.21 + 10;
        double play = rust.MeasurePlayer(PlayNextUpLabel, 13, 600) + 37;
        AddAction(pieces, new Rect(x, y, play, 32), PlayNextUpLabel, OverlayFocus.PlayNext);
        AddAction(pieces, new Rect(x + play + 10, y, rust.MeasurePlayer("Hide", 13, 600) + 37, 32), "Hide", OverlayFocus.Hide);
        return pieces;
    }
}
