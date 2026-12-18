using Bale.Core.Detail;
using Bale.Core.Playback;
using System.Text;
using System.Text.Json;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>Rust draws and navigates the player. Playback actions stay on the UI thread here.</summary>
public sealed partial class PlayerPage
{
    private RustGridHost? _rustControlsHost;
    private ContainerVisual? _rustControlsContainer;
    private RustUi? _rustControls;
    private string? _rustControlsSent;
    // The Audio or Subtitles menu: the shared §B.3 menu panel drawn in Rust, hung from its button.
    private OverlayMenuPanel? _trackMenu;

    private static float RustPixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private sealed record TransportAction(string Glyph, string Name, Action Invoke, string? Label = null, string? Value = null);

    private TransportAction[] RustRow =>
    [
        new("skip-back", "Skip back 10 seconds", () => QueueSkip(false)),
        new("play-pause", "Play", () => OnPlayPauseClick(this, new RoutedEventArgs())),
        new("skip-forward", "Skip forward 30 seconds", () => QueueSkip(true)),
        .. _showUpNextButton ? new TransportAction[] { new("up-next", "Up Next", () => OnUpNextButtonClick(this, new RoutedEventArgs()), "Up next") } : Array.Empty<TransportAction>(),
        .. _showAudio ? new TransportAction[] { new("audio", "Audio", () => OpenTrackMenu(PlaybackSelectorKind.Audio, "audio", "Audio"), "Audio", _audioValue) } : Array.Empty<TransportAction>(),
        new("subtitles", "Subtitles", () => OpenTrackMenu(PlaybackSelectorKind.Subtitles, "subtitles", "Subtitles"), "Subtitles", _subtitlesValue),
        new("options", "Options", OpenOptions, "Options"),
        new("close", "Close", () => OnBack(closeControls: false), "Close"),
    ];

    private void RustControlsShown()
    {
        if (!EnsureRustPlayer()) return;
        if (_rustControls is not { } rust || _rustControlsHost is not { } host) return;
        host.Visibility = Visibility.Visible;
        host.IsTabStop = true;
        SendRustPlayer();
        UpdateControls(force: true);
        rust.ShowPlayer(true);
        rust.SetFocused(host.FocusState != FocusState.Unfocused);
    }

    private bool _layerFailed;
#if DEBUG_SERVER
    internal static bool ForcePlayerFailure { get; set; }

    internal void ResetPlayerLayer()
    {
        _controls.Hide();
        _scrub.Cancel();
        _overlayFocus = OverlayFocus.None;
        CloseRustPlayer();
        Focus(FocusState.Programmatic);
        UpdateSubtitleLift();
    }
#endif

    // Automatic refreshes must not repeatedly toast or reopen. A fresh user request may retry.
    private bool EnsureRustPlayer(bool retry = false)
    {
        if (!_active || _leaving || _layerFailed && !retry) return false;
        try
        {
#if DEBUG_SERVER
            if (!ForcePlayerFailure && OpenPlayerLayer())
#else
            if (OpenPlayerLayer())
#endif
            {
                _layerFailed = false;
                return true;
            }
        }
        catch (Exception ex) { LogFailure("player layer", ex); }
        _layerFailed = true;
        _controls.Hide();
        _overlayFocus = OverlayFocus.None;
        CloseRustPlayer();
        UpdateSubtitleLift();
        Log.Info("player: drawing layer could not open");
        Toasts.Show("This couldn't open");
        return false;
    }

    private bool OpenPlayerLayer()
    {
        if (_rustControls is { IsOpen: false }) CloseRustPlayer();
        if (VideoHost.Parent is not Panel parent || parent.ActualWidth < 1 || parent.ActualHeight < 1) return _rustControls is not null;
        if (_rustControls is null)
        {
            if (_rustControlsHost is null)
            {
                _rustControlsHost = new RustGridHost
                {
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    VerticalAlignment = VerticalAlignment.Stretch,
                    IsTabStop = false,
                    UseSystemFocusVisuals = false,
                    XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
                    Title = "Player controls",
                };
                _rustControlsHost.SizeChanged += (_, e) =>
                {
                    _rustControls?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, RustPixelScale);
                    UpdateRustOverlay();
                };
                _rustControlsHost.KeyDown += OnRustControlsKey;
                _rustControlsHost.KeyUp += (_, e) =>
                {
                    if (_rustControls?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustControlsHost.GotFocus += (_, _) => _rustControls?.SetFocused(_overlayFocus == OverlayFocus.None);
                _rustControlsHost.LostFocus += (_, _) => _rustControls?.SetFocused(false);
                parent.Children.Add(_rustControlsHost);
            }
            var compositor = Window.Current.Compositor;
            _rustControlsContainer = compositor.CreateContainerVisual();
            _rustControls = RustUi.OpenPlayer(compositor, _rustControlsContainer, (float)parent.ActualWidth, (float)parent.ActualHeight,
                RustPixelScale, OnRustControlsEvent);
            if (_rustControls is null)
            {
                CloseRustPlayer();
                return false;
            }
            _rustControlsSent = null;
            _rustOverlaySent = null;
            ElementCompositionPreview.SetElementChildVisual(_rustControlsHost, _rustControlsContainer);
        }
        return true;
    }

    /// <summary>Hide the controls without hiding any independent overlay.</summary>
    private void RustControlsHidden()
    {
        // A track menu goes with the controls it hangs from (the caller places focus).
        if (TrackMenuOpen)
        {
            _trackMenu!.Hide();
            _trackMenuKind = null;
            _trackMenuOpener = null;
        }
        _rustControls?.ShowPlayer(false);
        if (_rustControlsHost is not null)
        {
            // The overlay (pills, Up Next) stays drawn in the same host; the host takes no focus without the controls.
            _rustControlsHost.IsTabStop = _overlayFocus != OverlayFocus.None;
            if (!_rustOverlayShown) _rustControlsHost.Visibility = Visibility.Collapsed;
        }
    }

    /// <summary>
    /// OpenTrackMenu's way while the Rust controls are up: the shared menu panel (ui-components §B.3 item 3, the same
    /// <see cref="OverlayMenuPanel"/> as every other menu), 128u wide, right edge on the content edge, bottom level with
    /// the opener's bottom (<see cref="Bale.Core.Layout.OverlayMenuLayout.ForDetail"/>), capped at the safe top. False
    /// (nothing open) when the controls aren't drawn or the panel's drawing layer can't open; no XAML copy stands in.
    /// </summary>
    private bool ShowRustTrackMenu(string label, IReadOnlyList<PlaybackSelectorOption> options, string opener)
    {
        if (_rustControls is not { } rust || _rustControlsHost is not { Visibility: Visibility.Visible } host) return false;
        var index = Array.FindIndex(RustRow, b => b.Glyph == opener);
        if (rust.PlayerButtonRect(index) is not { } button || EnsureTrackMenu() is not { } menu) return false;
        var rows = new OverlayMenuRow[options.Count];
        for (var i = 0; i < options.Count; i++)
        {
            var option = options[i];
            rows[i] = new OverlayMenuRow(option.Title, () => OnTrackChosen(option),
                Value: string.IsNullOrWhiteSpace(option.Detail) ? null : option.Detail,
                Selected: option.IsSelected, Enabled: option.IsEnabled);
        }
        // Focus opens on the selected enabled row, else the first enabled one (the panel skips a disabled initial row).
        var initial = Math.Max(0, options.ToList().FindIndex(option => option.IsSelected && option.IsEnabled));
        // The button's rect as drawn, in the controls host's pixels, then in the menu's own coordinates.
        menu.Show(label, rows, () =>
        {
            var width = host.ActualWidth;
            return host.TransformToVisual(menu).TransformBounds(
                new Windows.Foundation.Rect(button.X * width, button.Y * width, button.Width * width, button.Height * width));
        }, initialRow: initial);
        if (menu.RustShown) return true;
        // ST-6a/ST-6b: the panel's drawing layer didn't open. Nothing stands in for it; the caller toasts.
        menu.Hide();
        return false;
    }

    private OverlayMenuPanel? EnsureTrackMenu()
    {
        if (_trackMenu is not null) return _trackMenu;
        if (Content is not Grid root) return null;
        var menu = new OverlayMenuPanel { UseRust = true, Visibility = Visibility.Collapsed };
        // The panel's Back (and an outside tap): close, focus back on the opener.
        menu.Dismissed += () =>
        {
            if (TrackMenuOpen) CloseTrackMenu();
        };
        // Over the controls host (added to the same grid before any menu can open).
        root.Children.Add(menu);
        _trackMenu = menu;
        return menu;
    }

    private void HideRustTrackMenu()
    {
        if (_trackMenu is not { IsOpen: true } menu) return;
        // Focus goes to the controls host before the panel's host collapses (FocusControl then puts it on the opener).
        menu.Hide(_controls.Visible ? _rustControlsHost : null);
    }

    private void CloseRustPlayer()
    {
        _trackMenu?.Hide();
        StopRustOptions();
        if (_rustControlsHost is null) return;
        ElementCompositionPreview.SetElementChildVisual(_rustControlsHost, null);
        _rustControls?.Dispose();
        _rustControls = null;
        _rustControlsContainer?.Dispose();
        _rustControlsContainer = null;
        _rustControlsSent = null;
        _rustControlsHost.Clear();
        _rustControlsHost.IsTabStop = false;
        _rustControlsHost.Visibility = Visibility.Collapsed;
        RustOverlayClosed();
    }

    private void SendRustPlayer()
    {
        if (_rustControls is not { } rust || _attempt is not { Request.Detail: var detail }) return;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("eyebrow", PlaybackControlsText.Eyebrow(detail) ?? string.Empty);
            json.WriteString("title", PlaybackControlsText.Title(detail));
            json.WriteStartArray("buttons");
            foreach (var button in RustRow)
            {
                json.WriteStartObject();
                json.WriteString("glyph", button.Glyph);
                json.WriteString("name", button.Name);
                if (button.Label is { } label)
                {
                    json.WriteString("label", label);
                    json.WriteString("value", button.Value ?? string.Empty);
                    json.WriteBoolean("right", true);
                }
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteStartArray("chapters");
            if (_attempt is { } attempt && _duration is > 0 and { } duration && double.IsFinite(duration))
            {
                var fileId = attempt.Plan?.Source?.MediaFileId ?? attempt.Start?.FileId;
                var chapters = attempt.Request.Detail.Versions.FirstOrDefault(version => version.FileId == fileId)?.Chapters ?? [];
                // As DrawChapterGaps: none at 0 or at the end.
                foreach (var start in chapters.Select(chapter => chapter.StartSeconds).OfType<double>())
                    if (double.IsFinite(start) && start > 1 && start < duration - 1) json.WriteNumberValue(start / duration);
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        var text = Encoding.UTF8.GetString(stream.ToArray());
        if (text == _rustControlsSent) return;
        _rustControlsSent = text;
        rust.SetPlayer(text);
    }

    private void FocusControl(string glyph)
    {
        if (_rustControlsHost is not { } host || _rustControls is not { } rust) return;
        _overlayFocus = OverlayFocus.None;
        rust.SetFocused(true);
        rust.FocusPlayer(Array.FindIndex(RustRow, button => button.Glyph == glyph));
        FocusRetry.Until(host, () => !_controls.Visible || host.Focus(FocusState.Keyboard));
    }

    private void OnRustControlsKey(object sender, KeyRoutedEventArgs e)
    {
        if (_overlayFocus != OverlayFocus.None) { OverlayKey(sender, e); return; }
        if (OptionsOpen) { OnOptionsKeyDown(sender, e); return; }
        switch (_rustControls?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                // Up from the bar: the skip pill above its end, if one is up; else focus stays.
                if (SkipPillVisible) FocusOverlay(OverlayFocus.Skip);
                e.Handled = true;
                break;
            // LeaveBack: the page's Back (OnBack) closes a scrub preview, then the controls.
        }
    }

    private void OnRustControlsEvent(RustUi.PlayerEventKind kind, int first, int second, string text)
    {
        if (!_active || _leaving || _rustControls is null) return;
        if (OptionsOpen || _overlayFocus != OverlayFocus.None || !_controls.Visible) return;
        var row = RustRow;
        switch (kind)
        {
            case RustUi.PlayerEventKind.Focus:
                // As OnScrubberFocus: leaving the bar ends a scrub preview.
                if (first >= 0 && _scrub.Active)
                {
                    _scrub.Cancel();
                    UpdateControls(force: true);
                }
                _rustControlsHost?.FocusChanged(-1, text);
                break;
            case RustUi.PlayerEventKind.Nudge:
                if (_attempt is { } attempt)
                {
                    _scrub.Nudge(_skipTarget ?? SourcePosition(attempt), _duration, first == 1);
                    UpdateControls(force: true);
                }
                break;
            case RustUi.PlayerEventKind.Chosen:
                if (first < 0) OnScrubberClick(this, new RoutedEventArgs());
                else if (first < row.Length) row[first].Invoke();
                break;
        }
    }
}
