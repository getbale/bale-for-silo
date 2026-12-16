#if DEBUG_SERVER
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

/// <summary>
/// The debug switch `rust-player` (DebugRustPlayer): native/bale-ui draws the on-screen controls (scrim, eyebrow and
/// title, timeline bar with chapter gaps and puck, times, transport buttons) in a host over the XAML controls, which
/// stay laid out, invisible, and keep every action: a choice in Rust presses its XAML button. Video, the media pipeline,
/// subtitles, and playback logic stay in the player. Rust also draws its track menus, pills, Up Next and Options.
/// Cost: the Rust page is opened when the controls first come up and is hidden (its visuals removed) while they are down;
/// it draws nothing per frame. While up it gets the position from UpdateControls (at most 4 times a second), which only
/// moves the bar and the puck and redraws a time whose text changed.
/// </summary>
public sealed partial class PlayerPage
{
    private RustGridHost? _rustControlsHost;
    private ContainerVisual? _rustControlsContainer;
    private DebugRustUi? _rustControls;
    private string? _rustControlsSent;
    // The track menu Rust draws (TrackMenu stays closed), with the options its rows stand for.
    private IReadOnlyList<Bale.Core.Detail.PlaybackSelectorOption>? _rustTrackMenu;

    private static float RustPixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private Button[] RustRow => [.. TransportRow.Where(button => button.Visibility == Visibility.Visible)];

    /// <summary>ShowControls' last step: open the Rust controls if the switch is on, show them and take focus.</summary>
    private void RustControlsShown()
    {
        if (!EnsureRustPlayer()) return;
        if (_rustControls is not { } rust || _rustControlsHost is not { } host) return;
        TransportControls.Opacity = 0;
        host.Visibility = Visibility.Visible;
        host.IsTabStop = true;
        SendRustPlayer();
        UpdateControls(force: true);
        rust.ShowPlayer(true);
        rust.SetFocused(host.FocusState != FocusState.Unfocused);
        RedirectRustControlsFocus();
    }

    /// <summary>Opens the Rust player page if the switch is on (for the controls or the overlay); false when it is not open.</summary>
    private bool EnsureRustPlayer()
    {
        if (_rustControls is { IsOpen: false }) CloseRustPlayer();
        if (!DebugRustPlayer.Enabled || !_active || _leaving)
        {
            CloseRustPlayer();
            return false;
        }
        if (TransportControls.Parent is not Panel parent || parent.ActualWidth < 1 || parent.ActualHeight < 1) return _rustControls is not null;
        if (_rustControls is null)
        {
            if (_rustControlsHost is null)
            {
                _rustControlsHost = new RustGridHost
                {
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    VerticalAlignment = VerticalAlignment.Stretch,
                    IsTabStop = true,
                    UseSystemFocusVisuals = false,
                    XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
                    Title = "Player controls",
                };
                _rustControlsHost.SizeChanged += (_, e) => _rustControls?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, RustPixelScale);
                _rustControlsHost.KeyDown += OnRustControlsKey;
                _rustControlsHost.KeyUp += (_, e) =>
                {
                    if (_rustControls?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustControlsHost.GotFocus += (_, _) => _rustControls?.SetFocused(true);
                _rustControlsHost.LostFocus += (_, _) => _rustControls?.SetFocused(false);
                // XAML focus on the invisible controls (ShowControls' Play/Pause, a closed track menu's return) moves to
                // the same control in Rust.
                TransportControls.GotFocus += (_, _) => RedirectRustControlsFocus();
                // Over the XAML controls, under the notices, pills, stats, Options and menus that follow them.
                parent.Children.Insert(parent.Children.IndexOf(TransportControls) + 1, _rustControlsHost);
            }
            var compositor = Window.Current.Compositor;
            _rustControlsContainer = compositor.CreateContainerVisual();
            _rustControls = DebugRustUi.OpenPlayer(compositor, _rustControlsContainer, (float)parent.ActualWidth, (float)parent.ActualHeight,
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

    /// <summary>HideControls: the Rust controls go away with the XAML ones; focus goes back to the page there.</summary>
    private void RustControlsHidden()
    {
        _rustTrackMenu = null;
        _rustControls?.ShowPlayer(false);
        if (_rustControlsHost is not null)
        {
            // The overlay (pills, Up Next) stays drawn in the same host; the host takes no focus without the controls.
            _rustControlsHost.IsTabStop = false;
            if (!_rustOverlayShown) _rustControlsHost.Visibility = Visibility.Collapsed;
        }
    }

    /// <summary>OpenTrackMenu's way while the Rust controls are up: the list is drawn by Rust, over them.</summary>
    private bool ShowRustTrackMenu(string label, IReadOnlyList<Bale.Core.Detail.PlaybackSelectorOption> options, Button opener)
    {
        if (_rustControls is not { } rust || _rustControlsHost is not { Visibility: Visibility.Visible } host) return false;
        var index = Array.IndexOf(RustRow, opener);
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
        _rustControlsHost.Visibility = Visibility.Collapsed;
        TransportControls.Opacity = 1;
        RustOverlayClosed();
    }

    private static string RustGlyph(Button button, PlayerPage page) =>
        button == page.SkipBackButton ? "skip-back"
        : button == page.PlayPauseButton ? "play-pause"
        : button == page.SkipForwardButton ? "skip-forward"
        : button == page.UpNextButton ? "up-next"
        : button == page.AudioButton ? "audio"
        : button == page.SubtitlesButton ? "subtitles"
        : button == page.OptionsButton ? "options"
        : "close";

    /// <summary>The controls' content as the XAML controls have it now; sent only when it changed.</summary>
    private void SendRustPlayer()
    {
        if (_rustControls is not { } rust) return;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("eyebrow", ControlsEyebrow.Visibility == Visibility.Visible ? ControlsEyebrow.Text : string.Empty);
            json.WriteString("title", ControlsTitle.Text);
            json.WriteStartArray("buttons");
            foreach (var button in RustRow)
            {
                json.WriteStartObject();
                json.WriteString("glyph", RustGlyph(button, this));
                json.WriteString("name", AutomationProperties.GetName(button));
                if (button.Content is StackPanel labelled)
                {
                    var texts = labelled.Children.OfType<TextBlock>().ToList();
                    json.WriteString("label", texts.FirstOrDefault()?.Text ?? string.Empty);
                    json.WriteString("value", texts.Skip(1).FirstOrDefault()?.Text ?? string.Empty);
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

    /// <summary>UpdateControls' last step: the position, play state and times as the XAML controls show them.</summary>
    private void RustProgress(double fraction, bool playing) =>
        _rustControls?.PlayerProgress(fraction, playing, _scrub.Active, ControlsElapsed.Text, ControlsRemaining.Text);

    private void RedirectRustControlsFocus()
    {
        if (_rustControls is not { } rust || _rustControlsHost is not { } host || !_controls.Visible) return;
        var focused = FocusManager.GetFocusedElement();
        if (ReferenceEquals(focused, host)) return;
        if (ReferenceEquals(focused, ScrubberButton)) rust.FocusPlayer(-1);
        else if (focused is Button button && Array.IndexOf(RustRow, button) is >= 0 and var index) rust.FocusPlayer(index);
        else return;
        host.Focus(FocusState.Keyboard);
    }

    private void OnRustControlsKey(object sender, KeyRoutedEventArgs e)
    {
        switch (_rustControls?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                // Up from the bar: the skip pill above its end, if one is up; else focus stays.
                if (SkipPillVisible) SkipPillButton.Focus(FocusState.Keyboard);
                e.Handled = true;
                break;
            // LeaveBack: the page's Back (OnBack) closes a scrub preview, then the controls.
        }
    }

    private void OnRustControlsEvent(DebugRustUi.PlayerEventKind kind, int first, int second, string text)
    {
        if (!_active || _leaving || _rustControls is null) return;
        var row = RustRow;
        switch (kind)
        {
            case DebugRustUi.PlayerEventKind.Focus:
                // As OnScrubberFocus: leaving the bar ends a scrub preview.
                if (first >= 0 && _scrub.Active)
                {
                    _scrub.Cancel();
                    UpdateControls(force: true);
                }
                _rustControlsHost?.FocusChanged(-1, text);
                break;
            case DebugRustUi.PlayerEventKind.Nudge:
                if (_attempt is { } attempt)
                {
                    _scrub.Nudge(_skipTarget ?? SourcePosition(attempt), _duration, first == 1);
                    UpdateControls(force: true);
                }
                break;
            case DebugRustUi.PlayerEventKind.MenuFocus:
                _rustControlsHost?.FocusChanged(-1, text);
                break;
            case DebugRustUi.PlayerEventKind.MenuChosen:
                if (_rustTrackMenu is { } options && first >= 0 && first < options.Count) OnTrackChosen(options[first]);
                break;
            case DebugRustUi.PlayerEventKind.Chosen:
                if (first < 0) OnScrubberClick(ScrubberButton, new RoutedEventArgs());
                else if (first < row.Length) new ButtonAutomationPeer(row[first]).Invoke();
                break;
        }
    }
}
#endif
