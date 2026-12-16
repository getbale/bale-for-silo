#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>
/// Draws <see cref="OverlayMenuPanel"/> in Rust (<see cref="DebugRustPanel"/>) when <see cref="UseRust"/> is set:
/// 40% scrim, floating surface, header with count and drill-in prefix, rows (24u two-line / 20u one-line, pill focus,
/// › or ✓), and half-row scroll hints. The XAML panel stays open and invisible for Back on release, outside-tap
/// dismiss, and focus boundary; choosing a row runs its <see cref="OverlayMenuRow.Choose"/> handler.
/// </summary>
public sealed partial class OverlayMenuPanel
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private Brush? _rustScrim;
    private DebugRustPanel? _rust;
    private IReadOnlyList<OverlayMenuRow> _rustRows = Array.Empty<OverlayMenuRow>();
    private bool _rustDrillIn;
    private bool _rustSent;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>When true, <see cref="Show"/> renders the panel with <see cref="DebugRustPanel"/> instead of XAML.</summary>
    internal bool UseRust { get; set; }

    /// <summary>A key the caller takes before the Rust panel sees it (true: handled), e.g. Left back out of a drill-in.</summary>
    internal Func<VirtualKey, bool, bool>? RustKeyDown { get; set; }

    /// <summary>The focused row of the open Rust panel.</summary>
    internal int RustFocusedRow => RustShown ? _focusedRow : -1;

    /// <summary>
    /// New state for the same rows of the open Rust panel (a toggle chosen): focus and scroll stay. False when no Rust
    /// panel is open or the row count changed; the caller then shows the panel again.
    /// </summary>
    internal bool UpdateRust(IReadOnlyList<OverlayMenuRow> rows)
    {
        if (!RustShown || rows.Count != _rustRows.Count) return false;
        _rustRows = rows;
        SendRust(update: true);
        return true;
    }

    internal bool RustShown => _rust is { IsOpen: true };

    private bool OpenRust(IReadOnlyList<OverlayMenuRow> rows, bool drillIn)
    {
        CloseRust();
        if (!UseRust || rows.Count == 0) return false;
        if (_rustHost is null)
        {
            _rustHost = new RustGridHost
            {
                HorizontalAlignment = HorizontalAlignment.Stretch,
                VerticalAlignment = VerticalAlignment.Stretch,
                IsTabStop = true,
                UseSystemFocusVisuals = false,
                XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
                Visibility = Visibility.Collapsed,
            };
            _rustHost.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
            _rustHost.KeyDown += (_, e) =>
            {
                if (RustKeyDown?.Invoke(e.OriginalKey, e.KeyStatus.WasKeyDown) == true)
                {
                    e.Handled = true;
                    return;
                }
                if (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown) == DebugRustUi.KeyReply.Handled) e.Handled = true;
            };
            _rustHost.KeyUp += (_, e) =>
            {
                if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
            };
            _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
            _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
            Scrim.Children.Add(_rustHost);
        }
        var bounds = Window.Current.Bounds;
        var width = Scrim.ActualWidth >= 1 ? Scrim.ActualWidth : bounds.Width;
        var height = Scrim.ActualHeight >= 1 ? Scrim.ActualHeight : bounds.Height;
        var compositor = Window.Current.Compositor;
        _rustContainer = compositor.CreateContainerVisual();
        _rust = DebugRustPanel.Open(compositor, _rustContainer, (float)width, (float)height, PixelScale, OnRustEvent);
        if (_rust is null)
        {
            _rustContainer.Dispose();
            _rustContainer = null;
            return false;
        }
        _rustRows = rows;
        _rustDrillIn = drillIn;
        DebugRustPanel.Host = _rustHost;
        _rustHost.Title = _title ?? "Card actions";
        _rustHost.Visibility = Visibility.Visible;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
        _rustScrim = Scrim.Background;
        Scrim.Background = null;
        Panel.Opacity = 0;
        Panel.IsHitTestVisible = false;
        Application.Current.Suspending += OnRustSuspending;
        Application.Current.Resuming += OnRustResuming;
        return true;
    }

    private void CloseRust()
    {
        if (_rustHost is null) return;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, null);
        _rust?.Dispose();
        _rust = null;
        _rustSent = false;
        if (ReferenceEquals(DebugRustPanel.Host, _rustHost)) DebugRustPanel.Host = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
        _rustRows = Array.Empty<OverlayMenuRow>();
        if (_rustScrim is not null) Scrim.Background = _rustScrim;
        _rustScrim = null;
        Panel.Opacity = 1;
        Panel.IsHitTestVisible = true;
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private void SendRust(bool update = false)
    {
        if (_rust is not { } rust || _rustRows.Count == 0 || _layout.Width <= 0) return;
        var tokens = LayoutV2.Tokens;
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream))
        {
            writer.WriteStartObject();
            writer.WriteString("title", _title ?? string.Empty);
            writer.WriteBoolean("drill_in", _rustDrillIn);
            writer.WriteNumber("focus", _focusedRow);
            writer.WriteNumber("divider_before", _dividerBefore);
            writer.WriteNumber("accent", ProfileAccent.Mark);
            writer.WriteNumber("scrim", HomeLayout is null ? LayoutTokens.MenuScrimOpacity : 0);
            writer.WriteStartArray("panel");
            writer.WriteNumberValue(_layout.Left);
            writer.WriteNumberValue(_layout.Top);
            writer.WriteNumberValue(_layout.Width);
            writer.WriteNumberValue(_layout.Height);
            writer.WriteEndArray();
            writer.WriteNumber("rows_height", _layout.RowsHeight);
            writer.WriteBoolean("capped", _layout.IsCapped);
            writer.WriteBoolean("show_header", _title is not null || _layout.IsCapped);
            writer.WriteNumber("pad", HomeLayout?.OptionsPadding ?? tokens.MenuPanelPadding);
            writer.WriteNumber("gap_s", tokens.GapSmall);
            writer.WriteNumber("gap_m", tokens.GapMedium);
            writer.WriteNumber("radius", tokens.PanelRadius);
            writer.WriteNumber("header_h", tokens.MenuHeaderHeight);
            writer.WriteNumber("header_top", tokens.MenuHeaderTopInset);
            writer.WriteNumber("icon_size", tokens.ButtonIconSize);
            writer.WriteNumber("one_line_h", HomeLayout is null ? tokens.MenuRowHeightFor(false) : tokens.ButtonHeight);
            writer.WriteNumber("group_h", tokens.Caption.LineHeight + 2 * tokens.GapSmall);
            writer.WriteNumber("two_line_h", tokens.MenuRowHeightFor(true));
            writer.WriteStartArray("rows");
            foreach (var row in _rustRows)
            {
                writer.WriteStartObject();
                writer.WriteString("label", row.Label);
                if (!string.IsNullOrWhiteSpace(row.Value)) writer.WriteString("value", row.Value);
                writer.WriteBoolean("drill_in", row.DrillIn);
                writer.WriteBoolean("selected", row.Selected);
                writer.WriteBoolean("enabled", row.Enabled);
                writer.WriteBoolean("muted", row.Muted);
                writer.WriteBoolean("heading", row.Heading);
                writer.WriteBoolean("destructive", row.Destructive);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
            writer.WriteEndObject();
        }
        var json = Encoding.UTF8.GetString(stream.ToArray());
        if (update || _rustSent) rust.Update(json);
        else
        {
            _rustSent = true;
            rust.Set(json);
        }
    }

    private void OnRustEvent(DebugRustPanel.EventKind kind, int index, string name)
    {
        if (!IsOpen) return;
        switch (kind)
        {
            case DebugRustPanel.EventKind.Focus when index >= 0 && index < _rustRows.Count:
                _focusedRow = index;
                _rustHost?.FocusChanged(index, name);
                break;
            case DebugRustPanel.EventKind.Choose when index >= 0 && index < _rustRows.Count && _rustRows[index] is { Enabled: true, Heading: false }:
                _rustRows[index].Choose();
                break;
            case DebugRustPanel.EventKind.Back:
                Dismissed?.Invoke();
                break;
        }
    }
}
#endif
