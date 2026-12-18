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
    // The track menu Rust draws (TrackMenu stays closed), with the options its rows stand for.
    private IReadOnlyList<Bale.Core.Detail.PlaybackSelectorOption>? _rustTrackMenu;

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
        _rustTrackMenu = null;
        _rustControls?.ShowPlayer(false);
        if (_rustControlsHost is not null)
        {
            // The overlay (pills, Up Next) stays drawn in the same host; the host takes no focus without the controls.
            _rustControlsHost.IsTabStop = _overlayFocus != OverlayFocus.None;
            if (!_rustOverlayShown) _rustControlsHost.Visibility = Visibility.Collapsed;
        }
    }

    /// <summary>OpenTrackMenu's way while the Rust controls are up: the list is drawn by Rust, over them.</summary>
    private bool ShowRustTrackMenu(string label, IReadOnlyList<Bale.Core.Detail.PlaybackSelectorOption> options, string opener)
    {
        if (_rustControls is not { } rust || _rustControlsHost is not { Visibility: Visibility.Visible } host) return false;
        var index = Array.FindIndex(RustRow, b => b.Glyph == opener);
        if (index < 0) return false;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("label", label.ToUpperInvariant());
            json.WriteNumber("opener", index);
            json.WriteStartArray("rows");
            foreach (var option in options)
            {
                json.WriteStartObject();
                json.WriteString("title", option.Title);
                json.WriteString("detail", option.Detail);
                json.WriteBoolean("selected", option.IsSelected);
                json.WriteBoolean("enabled", option.IsEnabled);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        _rustTrackMenu = options;
        rust.PlayerMenu(Encoding.UTF8.GetString(stream.ToArray()));
        host.Focus(FocusState.Keyboard);
        return true;
    }

    private void HideRustTrackMenu()
    {
        if (_rustTrackMenu is null) return;
        _rustTrackMenu = null;
        _rustControls?.PlayerMenu(null);
    }

    private void CloseRustPlayer()
    {
        _rustTrackMenu = null;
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
            case RustUi.PlayerEventKind.MenuFocus:
                _rustControlsHost?.FocusChanged(-1, text);
                break;
            case RustUi.PlayerEventKind.MenuChosen:
                if (_rustTrackMenu is { } options && first >= 0 && first < options.Count) OnTrackChosen(options[first]);
                break;
            case RustUi.PlayerEventKind.Chosen:
                if (first < 0) OnScrubberClick(this, new RoutedEventArgs());
                else if (first < row.Length) row[first].Invoke();
                break;
        }
    }
}
