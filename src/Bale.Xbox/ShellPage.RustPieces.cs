using System.Text;
using System.Text.Json;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.UI.Core;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-shell`, step 3 (menus as data): native/bale-ui lays out and draws the Library menu (both
/// columns) and the For You menu from a model this sends: the libraries (name, type glyph, check or chevron), the
/// sections, the For You rows, the open state, the model's focused row and where the menu hangs under its tab. Rust
/// keeps the library list's scroll, aligns the sections column on the anchored library, draws the panels' shadows and
/// runs the 120 ms open/close motion in composition. Nothing here reads the menus' XAML layout: the XAML panels stay
/// laid out (they still hold the rows the model invokes) but are hidden. Sent after each focus move, open, close or
/// anchor change (once per dispatcher pass): nothing per frame. The slot covers the page, under the profile menu.
/// </summary>
public sealed partial class ShellPage
{
    private Border? _rustPiecesHost;
    private RustPieces? _rustPieces;
    private bool _rustPiecesQueued;
    private bool _rustPanelsHidden;
    private (double Row, double Header, double Trailing)? _rustMenuMetrics;

    /// <summary>UpdateTopBarFocus and every menu change: the open menu sent again, once this dispatcher pass is done.</summary>
    private void QueueRustPieces()
    {
        if (_rustPiecesQueued) return;
        if (!RustShellSwitch.Enabled)
        {
            CloseRustPieces();
            return;
        }
        _rustPiecesQueued = true;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, () =>
        {
            _rustPiecesQueued = false;
            try { SyncRustPieces(); }
            catch (Exception ex) { Log.Error("Rust menus", ex); }
        });
    }

    private void SyncRustPieces()
    {
        if (!RustShellSwitch.Enabled)
        {
            CloseRustPieces();
            return;
        }
        if (_rustPiecesHost is null)
        {
            _rustPiecesHost = new Border { IsHitTestVisible = false };
            _rustPiecesHost.SizeChanged += (_, e) =>
            {
                _rustPieces?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, RustBarScale);
                QueueRustPieces();
            };
            // Over the page and the bar, under the profile menu (as the XAML menus are).
            Root.Children.Insert(Root.Children.IndexOf(ForYouPanel) + 1, _rustPiecesHost);
            return; // Laid out on the next pass, which SizeChanged queues.
        }
        if (_rustPiecesHost.ActualWidth < 1 || _rustPiecesHost.ActualHeight < 1) return;
        SetXamlPanelsShown(false);
        // Nothing open and no slot: nothing to draw or fade.
        if (_rustPieces is null && !_libraryMenu.IsOpen && !_forYouMenu.IsOpen) return;
        if (_rustPieces is not { IsOpen: true })
        {
            var compositor = Window.Current.Compositor;
            var container = compositor.CreateContainerVisual();
            _rustPieces = RustPieces.Open(compositor, container, (float)_rustPiecesHost.ActualWidth, (float)_rustPiecesHost.ActualHeight, RustBarScale);
            if (_rustPieces is null)
            {
                SetXamlPanelsShown(true);
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustPiecesHost, container);
        }
        SetXamlPanelsShown(false);
#if DEBUG_SERVER
        var (json, menu) = RustMenuModel(out var rows);
        _rustPieces.Menu = menu;
        _rustPieces.Rows = rows;
#else
        var (json, menu) = RustMenuModel();
#endif
        _rustPieces.Set(json);
        // Closed: the slot and its surfaces go once the close motion is over; the next open draws again.
        _rustPiecesRelease ??= NewPiecesRelease();
        if (menu == "none") _rustPiecesRelease.Start();
        else _rustPiecesRelease.Stop();
    }

    private DispatcherTimer? _rustPiecesRelease;

    private DispatcherTimer NewPiecesRelease()
    {
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(300) };
        timer.Tick += (_, _) =>
        {
            timer.Stop();
            if (_libraryMenu.IsOpen || _forYouMenu.IsOpen || _rustPieces is null) return;
            _rustPieces.Dispose();
            _rustPieces = null;
            if (_rustPiecesHost is not null) ElementCompositionPreview.SetElementChildVisual(_rustPiecesHost, null);
        };
        return timer;
    }

    private void CloseRustPieces()
    {
        if (_rustPieces is null && !_rustPanelsHidden) return;
        _rustPieces?.Dispose();
        _rustPieces = null;
        if (_rustPiecesHost is not null) ElementCompositionPreview.SetElementChildVisual(_rustPiecesHost, null);
        SetXamlPanelsShown(true);
    }

    /// <summary>The XAML panels (chrome, rows and shadows) hidden while Rust draws the menus; still laid out.</summary>
    private void SetXamlPanelsShown(bool shown)
    {
        if (_rustPanelsHidden == !shown) return;
        _rustPanelsHidden = !shown;
        var opacity = shown ? 1 : 0;
        LibraryPanel.Opacity = opacity;
        LibrarySectionPanel.Opacity = opacity;
        if (ForYouPanel.Content is UIElement selector) selector.Opacity = opacity;
    }

    /// <summary>TextBlock lines at the row and header styles and the trailing glyph's width, measured once.</summary>
    private (double Row, double Header, double Trailing) RustMenuMetrics()
    {
        if (_rustMenuMetrics is { } known) return known;
        var font = LayoutV2.Inter;
        var row = new TextBlock { Text = "Ag", FontFamily = font, FontSize = 12.04 };
        row.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        // The header style's values set directly: a detached TextBlock doesn't resolve the style's StaticResource size,
        // and measured at the default size (a line about 17 epx where XAML's is under 9).
        var header = new TextBlock { Text = "AG", FontFamily = font, FontSize = 7, CharacterSpacing = 260 };
        header.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        var trailing = new FontIcon { Glyph = "", FontSize = 10 };
        trailing.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        (double Row, double Header, double Trailing) measured = (row.DesiredSize.Height, header.DesiredSize.Height, trailing.DesiredSize.Width >= 1 ? trailing.DesiredSize.Width : 10);
        if (measured.Row >= 1 && measured.Header >= 1) _rustMenuMetrics = measured;
        return measured;
    }

    private static readonly (string Kind, string Title)[] ForYouRows =
        [("watchlist", "Watchlist"), ("favorites", "Favorites"), ("recommendations", "Recommendations")];

    /// <summary>The open menu and its name, used to release the slot after the closing motion.</summary>
    private (string Json, string Menu) RustMenuModel(
#if DEBUG_SERVER
        out string rows
#endif
        )
    {
        var focus = _shellModel?.State is ({ X: 3 } f, _) ? (Column: f.Y, Row: f.Z) : ((int Column, int Row)?)null;
        var (rowLine, headerLine, trailing) = RustMenuMetrics();
        using var stream = new MemoryStream();
        string menu;
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteBoolean("animate", new UISettings().AnimationsEnabled);
            json.WriteStartObject("metrics");
            json.WriteNumber("row_line", Math.Round(rowLine, 3));
            json.WriteNumber("header_line", Math.Round(headerLine, 3));
            json.WriteNumber("trailing_width", Math.Round(trailing, 3));
            json.WriteEndObject();
            if (focus is { } at)
            {
                json.WriteStartArray("focus");
                json.WriteNumberValue(at.Column);
                json.WriteNumberValue(at.Row);
                json.WriteEndArray();
            }
#if DEBUG_SERVER
            var labels = new List<string>[] { [], [] };
#endif
            if (_libraryMenu.IsOpen && _panelTab is { } libraryTab)
            {
                menu = "library";
                var single = SingleLibrarySections.Visibility == Visibility.Visible;
                var libraries = single ? [] : (LibraryRows.ItemsSource as IEnumerable<LibraryChoiceView>)?.ToList() ?? [];
                var sections = ((single ? SingleLibrarySections : LibrarySectionRows).ItemsSource as IEnumerable<LibrarySectionChoiceView>)?.ToList() ?? [];
                var width = single ? LibraryPanel.Width : LibraryPanel.Width + 9 + LibrarySectionPanel.Width;
                Place(json, "library", LibraryMenu.Margin, CascadePlacement(libraryTab, width).CenterX);
                json.WriteString("header", LibraryPanelHeader.Text);
                json.WriteNumber("anchor", Math.Max(0, libraries.FindIndex(l => l.Id == _cascadeLibrary?.Id)));
                json.WriteNumber("current", Math.Max(0, libraries.FindIndex(l => l.IsCurrent)));
                json.WriteStartArray("libraries");
                foreach (var library in libraries)
                {
                    json.WriteStartObject();
                    json.WriteString("name", library.Name);
                    json.WriteString("glyph", library.Icon);
                    json.WriteString("trailing", library.Trailing);
                    json.WriteEndObject();
#if DEBUG_SERVER
                    labels[0].Add(library.Name);
#endif
                }
                json.WriteEndArray();
                json.WriteString("section_header", single ? string.Empty : LibrarySectionHeader.Text);
                json.WriteStartArray("sections");
                foreach (var section in sections)
                {
                    json.WriteStartObject();
                    json.WriteString("title", section.Title);
                    json.WriteString("kind", section.Section.ToString().ToLowerInvariant());
                    json.WriteEndObject();
#if DEBUG_SERVER
                    labels[single ? 0 : 1].Add(section.Title);
#endif
                }
                json.WriteEndArray();
            }
            else if (_forYouMenu.IsOpen && _panelTab is { } forYouTab)
            {
                menu = "for-you";
                Place(json, "for-you", ForYouPanel.Margin, CascadePlacement(forYouTab, ForYouPanel.Width).CenterX);
                json.WriteString("header", "FOR YOU");
                json.WriteStartArray("rows");
                foreach (var (kind, title) in ForYouRows)
                {
                    json.WriteStartObject();
                    json.WriteString("title", title);
                    json.WriteString("kind", kind);
                    json.WriteEndObject();
#if DEBUG_SERVER
                    labels[0].Add(title);
#endif
                }
                json.WriteEndArray();
            }
            else
            {
                menu = "none";
                json.WriteBoolean("open", false);
                json.WriteString("menu", "none");
            }
            json.WriteEndObject();
#if DEBUG_SERVER
            var focused = focus is { } spot && spot.Column is 0 or 1 && spot.Row >= 0 && spot.Row < labels[spot.Column].Count
                ? $"column {spot.Column} row {spot.Row} {labels[spot.Column][spot.Row]}"
                : "none";
            rows = $"{labels[0].Count + labels[1].Count}, focused {focused}; lines row {rowLine:0.##} header {headerLine:0.##} trailing {trailing:0.##}";
#endif
        }
        return (Encoding.UTF8.GetString(stream.ToArray()), menu);

        static void Place(Utf8JsonWriter json, string menu, Thickness margin, double centerX)
        {
            json.WriteBoolean("open", true);
            json.WriteString("menu", menu);
            json.WriteNumber("left", Math.Round(margin.Left, 2));
            json.WriteNumber("top", Math.Round(margin.Top, 2));
            json.WriteNumber("center_x", Math.Round(centerX, 2));
        }
    }
}
