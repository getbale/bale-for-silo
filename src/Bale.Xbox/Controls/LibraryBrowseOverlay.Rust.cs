#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Controls;

/// <summary>
/// Draws the Sort and Filter panels with the Rust menu panel (<see cref="DebugRustPanel"/>) when <see cref="UseRust"/>
/// is set (RustGridPage under rust-grid), looking as the XAML panel does: the same rows, marks, values and muted rows,
/// centred where the XAML panel sits. The XAML Modal stays collapsed; a host element holds focus and hands Rust its keys.
/// Toggle rows push new row state (<see cref="DebugRustPanel.Update"/>) so focus and scroll stay.
/// </summary>
public sealed partial class LibraryBrowseOverlay
{
    // The XAML panel's geometry (OpenSort/OpenFilter, SkylineLibraryBrowse* styles, LibraryBrowseOverlay.xaml), in epx.
    private const double SortWidth = 260, SortPadding = 10, SortMargin = 48;
    private const double FilterWidth = 360, FilterHeight = 400, FilterPadding = 16;
    // Measured on the console (1080p): XAML rows sit 69.3 px apart: a 32.65 epx row
    // (9 + 9 padding around Inter 12.04's 14.65 line) plus the 2 spacing. PanelRowPitch (36) is the XAML fade's estimate.
    private const double RowHeight = 9 + 14.65 + 9, RustRowPitch = RowHeight + PanelRowSpacing;
    // Sort's first row sits 5.5 epx lower in XAML than the eyebrow block alone puts it (console: 212 px vs 201 px).
    private const double SortHeaderExtra = 5.5;
    private const double EyebrowBlock = 4 + 15.48 + 6, HeaderSpacing = 3, TitleLine = 19.78, DividerBlock = 8 + 1 + 8;
    private const double ScrimOpacity = 0x8C / 255.0;

    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private DebugRustPanel? _rust;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>When true, Sort and Filter open in the Rust menu panel instead of the XAML Modal.</summary>
    internal bool UseRust { get; set; }

    private bool RustOpen => _rust is { IsOpen: true };

    /// <summary>The overlay whose Rust panel is open, for <see cref="RustStats"/>.</summary>
    private static LibraryBrowseOverlay? s_rustShown;

    /// <summary>
    /// The open Rust Sort/Filter panel for the rust-grid stats: which panel, the facet, focus and rows as the overlay
    /// holds them (the drawn state is DebugRustPanel.Stats); null when none is open.
    /// </summary>
    internal static string? RustStats()
    {
        if (s_rustShown is not { RustOpen: true } overlay) return null;
        var focus = overlay._panelIndex >= 0 && overlay._panelIndex < overlay._rows.Count ? overlay._rows[overlay._panelIndex].Title : string.Empty;
        var rows = string.Join(" | ", overlay._rows.Select(row =>
            (string.IsNullOrEmpty(row.Mark) ? string.Empty : row.Mark + " ") + row.Title
            + (string.IsNullOrEmpty(row.Detail) ? string.Empty : " [" + row.Detail + "]")
            + (row.RowOpacity < 1 ? " (muted)" : string.Empty)));
        return $"{(overlay._filterPanel ? "filter" : "sort")} facet={overlay._facet?.Title() ?? "-"} focus={overlay._panelIndex} \"{focus}\" "
            + $"draft={(overlay._draft.CanReset ? "set" : "empty")} rows: {rows}";
    }

    private bool OpenRust()
    {
        CloseRust();
        if (!UseRust || Content is not Grid root) return false;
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
            _rustHost.SizeChanged += (_, e) =>
            {
                _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                SendRust(update: true);
            };
            _rustHost.KeyDown += OnRustKeyDown;
            _rustHost.KeyUp += (_, e) =>
            {
                if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
            };
            _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
            _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
            root.Children.Add(_rustHost);
        }
        var bounds = Window.Current.Bounds;
        var width = ActualWidth >= 1 ? ActualWidth : bounds.Width;
        var height = ActualHeight >= 1 ? ActualHeight : bounds.Height;
        var compositor = Window.Current.Compositor;
        _rustContainer = compositor.CreateContainerVisual();
        _rust = DebugRustPanel.Open(compositor, _rustContainer, (float)width, (float)height, PixelScale, OnRustEvent);
        if (_rust is null)
        {
            _rustContainer.Dispose();
            _rustContainer = null;
            return false;
        }
        DebugRustPanel.Host = _rustHost;
        s_rustShown = this;
        _rustHost.Title = _filterPanel ? "Filters" : "Sort";
        _rustHost.Visibility = Visibility.Visible;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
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
        if (ReferenceEquals(DebugRustPanel.Host, _rustHost)) DebugRustPanel.Host = null;
        if (ReferenceEquals(s_rustShown, this)) s_rustShown = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private void OnRustKeyDown(object sender, KeyRoutedEventArgs e)
    {
        // The XAML panel's Left edge in a facet (RouterPanel's FacetBack): back to the facet list.
        if (e.OriginalKey is VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft
            && _filterPanel && _facet is not null)
        {
            e.Handled = true;
            if (!e.KeyStatus.WasKeyDown) ReturnToFacets();
            return;
        }
        if (e.Key == VirtualKey.Tab)
        {
            e.Handled = true;
            return;
        }
        if (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown) == DebugRustUi.KeyReply.Handled) e.Handled = true;
    }

    /// <summary>Opens the Rust panel for the rows built (Show); false keeps the XAML Modal.</summary>
    private bool ShowRust(int index)
    {
        if (!OpenRust()) return false;
        OpenChanged?.Invoke(true);
        FocusRust(index);
        return true;
    }

    /// <summary>New rows (a panel opened, a facet entered or left): focus on <paramref name="index"/>.</summary>
    private void FocusRust(int index)
    {
        if (_rows.Count == 0) return;
        _panelIndex = Math.Clamp(index, 0, _rows.Count - 1);
        _rustHost?.Focus(FocusState.Programmatic);
        SendRust(update: false);
    }

    private void SendRust(bool update)
    {
        if (_rust is not { IsOpen: true } rust || _rustHost is null || _rows.Count == 0) return;
        var hostWidth = _rustHost.ActualWidth >= 1 ? _rustHost.ActualWidth : ActualWidth >= 1 ? ActualWidth : Window.Current.Bounds.Width;
        var hostHeight = _rustHost.ActualHeight >= 1 ? _rustHost.ActualHeight : ActualHeight >= 1 ? ActualHeight : Window.Current.Bounds.Height;
        var titled = PanelTitle.Visibility == Visibility.Visible;
        var header = titled ? EyebrowBlock + HeaderSpacing + TitleLine + HeaderSpacing + DividerBlock : EyebrowBlock + SortHeaderExtra;
        var listHeight = _rows.Count * RustRowPitch - PanelRowSpacing;
        double panelWidth, panelHeight, padding;
        if (_filterPanel)
        {
            (panelWidth, panelHeight, padding) = (FilterWidth, FilterHeight, FilterPadding);
        }
        else
        {
            padding = SortPadding;
            panelWidth = SortWidth;
            panelHeight = Math.Min(2 * padding + header + listHeight, Math.Max(0, hostHeight - 2 * SortMargin));
        }
        var rowsHeight = Math.Max(0, panelHeight - 2 * padding - header);
        var left = Math.Round((hostWidth - panelWidth) / 2);
        var top = Math.Round((hostHeight - panelHeight) / 2);

        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream))
        {
            writer.WriteStartObject();
            writer.WriteString("title", titled ? PanelTitle.Text : string.Empty);
            writer.WriteString("eyebrow", PanelEyebrow.Text);
            writer.WriteBoolean("header_divider", titled);
            writer.WriteNumber("focus", _panelIndex);
            writer.WriteNumber("scrim", ScrimOpacity);
            writer.WriteStartArray("panel");
            writer.WriteNumberValue(left);
            writer.WriteNumberValue(top);
            writer.WriteNumberValue(panelWidth);
            writer.WriteNumberValue(panelHeight);
            writer.WriteEndArray();
            writer.WriteNumber("rows_height", rowsHeight);
            writer.WriteBoolean("capped", listHeight > rowsHeight + 0.5);
            writer.WriteBoolean("show_header", true);
            writer.WriteNumber("pad", padding);
            writer.WriteNumber("gap_s", 8);
            writer.WriteNumber("gap_m", 12);
            writer.WriteNumber("radius", 11);
            writer.WriteNumber("header_h", header);
            writer.WriteNumber("one_line_h", RowHeight);
            writer.WriteNumber("two_line_h", RowHeight);
            writer.WriteNumber("row_radius", 8);
            writer.WriteNumber("row_gap", PanelRowSpacing);
            writer.WriteNumber("mark_w", 15);
            writer.WriteNumber("row_pad", 12);
            writer.WriteBoolean("focus_bold", false);
            writer.WriteBoolean("chrome", true);
            WriteSize(writer, "row_text", 12.04, 16);
            WriteSize(writer, "eyebrow_text", 12.04, 15.48);
            WriteSize(writer, "title_text", 16.34, 19.78);
            writer.WriteStartArray("rows");
            foreach (var row in _rows)
            {
                writer.WriteStartObject();
                writer.WriteString("label", row.Title);
                if (!string.IsNullOrWhiteSpace(row.Mark)) writer.WriteString("mark", row.Mark);
                if (!string.IsNullOrWhiteSpace(row.Detail)) writer.WriteString("trail", row.Detail);
                writer.WriteBoolean("muted", row.RowOpacity < 1);
                writer.WriteBoolean("enabled", true);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
            writer.WriteEndObject();
        }
        var json = Encoding.UTF8.GetString(stream.ToArray());
        if (update) rust.Update(json);
        else rust.Set(json);
    }

    private static void WriteSize(Utf8JsonWriter writer, string name, double size, double line)
    {
        writer.WriteStartArray(name);
        writer.WriteNumberValue(size);
        writer.WriteNumberValue(line);
        writer.WriteEndArray();
    }

    private void OnRustEvent(DebugRustPanel.EventKind kind, int index, string name)
    {
        if (!RustOpen) return;
        switch (kind)
        {
            case DebugRustPanel.EventKind.Focus when index >= 0 && index < _rows.Count:
                _panelIndex = index;
                _rustHost?.FocusChanged(index, name);
                break;
            case DebugRustPanel.EventKind.Choose when index >= 0 && index < _rows.Count:
                _rows[index].Choose();
                break;
            case DebugRustPanel.EventKind.Back:
                OnBack();
                break;
        }
    }
}
#endif
