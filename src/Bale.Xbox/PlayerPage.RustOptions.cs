#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.Foundation;
using ContainerVisual = Windows.UI.Composition.ContainerVisual;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

public sealed partial class PlayerPage
{
    private Grid? _rustOptionsHost;
    private ContainerVisual? _rustOptionsContainer;
    private string? _rustOptionsSent;
    private bool _rustOptionsRendering;
    private bool _rustOptionsWanted;

    private void UpdateRustOptionsMode()
    {
        var wanted = OptionsOpen && DebugRustPlayer.Enabled && _active && !_leaving;
        if (_rustOptionsWanted == wanted) return;
        _rustOptionsWanted = wanted;
        if (wanted) StartRustOptions();
        else StopRustOptions();
    }

    private void StartRustOptions()
    {
        if (!EnsureRustPlayer() || OptionsPanel.Parent is not Panel parent) return;

        if (_rustOptionsHost is null)
        {
            // The card keeps its place above the debug HUD and below Up Next and the other player overlays.
            _rustOptionsHost = new Grid { IsHitTestVisible = false, Visibility = Visibility.Collapsed };
            parent.Children.Insert(parent.Children.IndexOf(OptionsPanel), _rustOptionsHost);
        }

        _rustOptionsContainer = Window.Current.Compositor.CreateContainerVisual();
        _rustOptionsHost.Visibility = Visibility.Visible;
        ElementCompositionPreview.SetElementChildVisual(_rustOptionsHost, _rustOptionsContainer);
        OptionsPanel.LayoutUpdated += OnRustOptionsChanged;
        OptionsPanel.GotFocus += OnRustOptionsChanged;
        OptionsPanel.LostFocus += OnRustOptionsChanged;
        AudioOptionsScroll.ViewChanged += OnRustOptionsChanged;
        SubtitleOptionsScroll.ViewChanged += OnRustOptionsChanged;
        ChaptersPane.ViewChanged += OnRustOptionsChanged;
        QueueRustOptions();
    }

    private void OnRustOptionsChanged(object? sender, object args) => QueueRustOptions();

    private void QueueRustOptions()
    {
        if (_rustOptionsContainer is null || _rustOptionsRendering) return;
        _rustOptionsRendering = true;
        CompositionTarget.Rendering += DrawRustOptions;
    }

    private void DrawRustOptions(object? sender, object args)
    {
        CompositionTarget.Rendering -= DrawRustOptions;
        _rustOptionsRendering = false;
        if (!OptionsOpen || _rustControls is not { IsOpen: true } rust || !DebugRustPlayer.Enabled)
        {
            StopRustOptions();
            return;
        }
        if (_rustOptionsHost is not { ActualWidth: > 0 } host || OptionsPanel.ActualHeight <= 0
            || OptionsTabButton(_optionsTab).ActualWidth <= 0 || OptionsPane(_optionsTab).ActualHeight <= 0
            || _rustOptionsContainer is not { } container) return;

        try
        {
            var (scroller, list) = _optionsTab switch
            {
                PlaybackOptionsTab.Audio => (AudioOptionsScroll, AudioRows),
                PlaybackOptionsTab.Subtitles => (SubtitleOptionsScroll, SubtitleRows),
                PlaybackOptionsTab.Chapters => (ChaptersPane, ChapterRows),
                _ => (null, null),
            };
            var chrome = new List<Piece>();
            Snapshot(OptionsPanel, host, chrome, OptionsPanel, fills: null, options: true, excluded: scroller);

            Rect? viewport = null;
            var scroll = 0.0;
            var rows = new List<Piece>();
            var focus = FocusManager.GetFocusedElement();
            var focusedRow = OptionsPaneRows(_optionsTab).FindIndex(row => ReferenceEquals(row, focus));
            if (scroller is not null && list is not null)
            {
                if (scroller.ViewportHeight <= 0 || scroller.ViewportWidth <= 0) return;
                var rect = Bounds(scroller, host);
                rect.Width = scroller.ViewportWidth;
                rect.Height = scroller.ViewportHeight;
                viewport = rect;
                scroll = scroller.VerticalOffset;

                // XAML owns bring-into-view and its animation. Send row geometry in content coordinates so Rust
                // can move the list under its fixed clip without drawing the same text again on each scroll frame.
                foreach (var row in list.Children.OfType<Button>())
                {
                    var bounds = Bounds(row, list);
                    if (bounds.Bottom <= scroll - rect.Height || bounds.Top >= scroll + 2 * rect.Height) continue;
                    Snapshot(row, list, rows, OptionsPanel, fills: null, options: true);
                }
            }

            var scale = RustPixelScale;
            using var stream = new MemoryStream();
            using (var json = new Utf8JsonWriter(stream))
            {
                json.WriteStartObject();
                json.WriteString("tab", _optionsTab.ToString());
                if (focusedRow >= 0) json.WriteNumber("focused_row", focusedRow);
                json.WriteNumber("scale", scale);
                json.WriteNumber("scroll", Math.Round(scroll, 2));
                if (viewport is { } rect) WriteRect(json, rect);
                WritePieces(json, chrome, "chrome");
                WritePieces(json, rows, "rows");
                json.WriteEndObject();
            }
            var snapshot = Encoding.UTF8.GetString(stream.ToArray());
            if (snapshot == _rustOptionsSent) return;
            if (rust.PlayerOptions(snapshot, _rustOptionsSent is null ? container : null))
            {
                _rustOptionsSent = snapshot;
                OptionsPanel.Opacity = 0;
            }
            else StopRustOptions();
        }
        catch (Exception ex)
        {
            StopRustOptions();
            LogFailure("Rust options", ex);
        }
    }

    private void StopRustOptions()
    {
        if (_rustOptionsContainer is null) return;
        if (_rustOptionsRendering)
        {
            CompositionTarget.Rendering -= DrawRustOptions;
            _rustOptionsRendering = false;
        }
        OptionsPanel.LayoutUpdated -= OnRustOptionsChanged;
        OptionsPanel.GotFocus -= OnRustOptionsChanged;
        OptionsPanel.LostFocus -= OnRustOptionsChanged;
        AudioOptionsScroll.ViewChanged -= OnRustOptionsChanged;
        SubtitleOptionsScroll.ViewChanged -= OnRustOptionsChanged;
        ChaptersPane.ViewChanged -= OnRustOptionsChanged;
        if (_rustControls is { IsOpen: true } rust) rust.PlayerOptions(null);
        _rustOptionsSent = null;
        OptionsPanel.Opacity = 1;
        if (_rustOptionsHost is { } host)
        {
            ElementCompositionPreview.SetElementChildVisual(host, null);
            host.Visibility = Visibility.Collapsed;
        }
        _rustOptionsContainer.Dispose();
        _rustOptionsContainer = null;
    }
}
#endif
