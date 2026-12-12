#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Path = Windows.UI.Xaml.Shapes.Path;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-shell`, round C: native/bale-ui draws the Library menu (both columns) and the For You menu
/// from pieces read off their laid-out XAML: every visible filled box (the panels' fills and hairlines, the focused
/// row's pill), every line of text and glyph font icon, and every filled path (the section and For You glyphs), in
/// paint order, at the place, colour, weight and clip XAML has now. The XAML stays laid out with its panels' fills
/// hidden, and keeps focus, keys, the dwell, routes and its open/close motion: the Rust host sits inside the moving
/// element, so the fade and scale apply to it too. The panels' shadows stay XAML. Sent after each focus move, open,
/// layout change or scroll (once per dispatcher pass, at low priority, so the focused state has painted): nothing per
/// frame. One slot moves between the two menus.
/// </summary>
public sealed partial class ShellPage
{
    private Border? _rustLibraryHost;
    private Border? _rustForYouHost;
    private DebugRustPieces? _rustPieces;
    private Border? _rustPiecesOwner;
    private bool _rustPiecesHooked;
    private bool _rustPiecesQueued;
    // The panels' fills hidden while Rust draws them; the walk takes them as shown.
    private readonly HashSet<UIElement> _rustHidden = [];

    // The XAML's own path data (ShellPage.xaml LibrarySectionTemplate/LibraryFlyoutTemplate, ForYouSelector.xaml): a
    // markup Path's geometry can't be read back, so a section's is known by its place and a For You row's by its name.
    private static readonly string[] SectionGlyphs =
    [
        "M19,9 L20.25,6.25 L23,5 L20.25,3.75 L19,1 L17.75,3.75 L15,5 L17.75,6.25 Z M11,9 L8.5,3 L6,9 L0,11.5 L6,14 L8.5,20 L11,14 L17,11.5 Z M19,15 L17.75,17.75 L15,19 L17.75,20.25 L19,23 L20.25,20.25 L23,19 L20.25,17.75 Z",
        "M3,3 H11 V11 H3 Z M13,3 H21 V11 H13 Z M3,13 H11 V21 H3 Z M13,13 H21 V21 H13 Z",
        "M22,16 V4 C22,2.9 21.1,2 20,2 H8 C6.9,2 6,2.9 6,4 V16 C6,17.1 6.9,18 8,18 H20 C21.1,18 22,17.1 22,16 Z M11,12 L13.03,14.71 L16,11 L20,16 H8 Z M2,6 V20 C2,21.1 2.9,22 4,22 H18 V20 H4 V6 Z",
    ];

    private static readonly Dictionary<string, string> ForYouGlyphs = new(StringComparer.Ordinal)
    {
        ["WatchlistRow"] = "M17,3 L7,3 C5.9,3 5.01,3.9 5.01,5 L5,21 L12,18 L19,21 L19,5 C19,3.9 18.1,3 17,3 Z",
        ["FavoritesRow"] = "M12,21.35 L10.55,20.03 C5.4,15.36 2,12.28 2,8.5 C2,5.42 4.42,3 7.5,3 C9.24,3 10.91,3.81 12,5.09 C13.09,3.81 14.76,3 16.5,3 C19.58,3 22,5.42 22,8.5 C22,12.28 18.6,15.36 13.45,20.04 Z",
        ["RecommendationsRow"] = "M19,9 L20.25,6.25 L23,5 L20.25,3.75 L19,1 L17.75,3.75 L15,5 L17.75,6.25 Z M11.5,9.5 L9,4 L6.5,9.5 L1,12 L6.5,14.5 L9,20 L11.5,14.5 L17,12 Z M19,15 L17.75,17.75 L15,19 L17.75,20.25 L19,23 L20.25,20.25 L23,19 L20.25,17.75 Z",
    };

    /// <summary>UpdateTopBarFocus and every menu change: the open menu sent again, once this dispatcher pass is done.</summary>
    private void QueueRustPieces()
    {
        if (_rustPiecesQueued) return;
        if (!DebugRustShell.Enabled)
        {
            CloseRustPieces();
            return;
        }
        HookRustPieces();
        _rustPiecesQueued = true;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, () =>
        {
            _rustPiecesQueued = false;
            try { SyncRustPieces(); }
            catch (Exception ex) { Log.Error("Rust menu pieces", ex); }
        });
    }

    private void HookRustPieces()
    {
        if (_rustPiecesHooked) return;
        _rustPiecesHooked = true;
        foreach (var menu in new FrameworkElement[] { LibraryMenu, ForYouPanel })
        {
            menu.GotFocus += (_, _) => QueueRustPieces();
            menu.LostFocus += (_, _) => QueueRustPieces();
            menu.SizeChanged += (_, _) => QueueRustPieces();
        }
        foreach (var panel in new FrameworkElement[] { LibraryPanel, LibrarySectionPanel })
            panel.SizeChanged += (_, _) => QueueRustPieces();
        LibraryListScroller.ViewChanged += (_, _) => QueueRustPieces();

        _rustLibraryHost = new Border { IsHitTestVisible = false };
        LibraryMenu.Children.Add(_rustLibraryHost);
        _rustForYouHost = new Border { IsHitTestVisible = false };
        // ForYouSelector is a UserControl: its panel and the host share a grid in its place.
        if (ForYouPanel.Content is UIElement selector)
        {
            ForYouPanel.Content = null;
            ForYouPanel.Content = new Grid { Children = { selector, _rustForYouHost } };
        }
        foreach (var host in new[] { _rustLibraryHost, _rustForYouHost })
            host.SizeChanged += (_, e) =>
            {
                if (ReferenceEquals(host, _rustPiecesOwner)) _rustPieces?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, RustBarScale);
                QueueRustPieces();
            };
    }

    private void SyncRustPieces()
    {
        if (!DebugRustShell.Enabled)
        {
            CloseRustPieces();
            return;
        }
        HideXamlPanels();
        var (host, name, roots) = _libraryMenu.IsOpen
            ? (_rustLibraryHost, "library", new FrameworkElement[] { LibraryPanel, LibrarySectionPanel })
            : _forYouMenu.IsOpen ? (_rustForYouHost, "for-you", new FrameworkElement[] { ForYouPanel })
            : (null, "none", []);
        if (_rustPieces is { } open) open.Menu = name;
        if (host is null || host.ActualWidth < 1 || host.ActualHeight < 1) return;
        if (_rustPieces is not { IsOpen: true } || !ReferenceEquals(host, _rustPiecesOwner))
        {
            if (_rustPiecesOwner is not null) ElementCompositionPreview.SetElementChildVisual(_rustPiecesOwner, null);
            _rustPiecesOwner = null;
            var compositor = Window.Current.Compositor;
            var container = compositor.CreateContainerVisual();
            _rustPieces = DebugRustPieces.Open(compositor, container, (float)host.ActualWidth, (float)host.ActualHeight, RustBarScale);
            if (_rustPieces is null)
            {
                ShowXamlPanels();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(host, container);
            _rustPiecesOwner = host;
        }
        var walk = new PieceWalk(host, _rustHidden, ForYouPanel, ShellRowFocused);
        foreach (var root in roots) walk.Visit(root, null, 1, column: Array.IndexOf(roots, root));
        _rustPieces.Set(walk.Json());
        _rustPieces.Menu = name;
        _rustPieces.Pieces = walk.Count;
        _rustPieces.Rows = walk.Rows;
    }

    private void CloseRustPieces()
    {
        if (_rustPieces is null && _rustHidden.Count == 0) return;
        _rustPieces?.Dispose();
        _rustPieces = null;
        if (_rustPiecesOwner is not null) ElementCompositionPreview.SetElementChildVisual(_rustPiecesOwner, null);
        _rustPiecesOwner = null;
        ShowXamlPanels();
    }

    /// <summary>Each SkylinePanel's fill (its template's Border over the shadow host) hidden; the shadow stays.</summary>
    private void HideXamlPanels()
    {
        foreach (var panel in new Control[] { LibraryPanel, LibrarySectionPanel, ForYouPanel.Content is Grid { Children.Count: > 0 } g && g.Children[0] is Control c ? c : ForYouPanel })
        {
            if (VisualTreeHelper.GetChildrenCount(panel) == 0 || VisualTreeHelper.GetChild(panel, 0) is not Grid grid) continue;
            foreach (var child in grid.Children)
                if (child is Border { Name: not "ShadowHost" } fill && _rustHidden.Add(fill)) fill.Opacity = 0;
        }
    }

    private void ShowXamlPanels()
    {
        foreach (var element in _rustHidden) element.Opacity = 1;
        _rustHidden.Clear();
    }

    /// <summary>The XAML under a menu's panels, in paint order, as pieces in the host's epx.</summary>
    private sealed class PieceWalk(UIElement host, HashSet<UIElement> hidden, UIElement motion, Func<Control, bool> isFocused)
    {
        private readonly MemoryStream _stream = new();
        private Utf8JsonWriter? _json;
        private readonly List<string> _rows = [];
        private string _focused = "none";

        internal int Count { get; private set; }

        internal string Rows => $"{_rows.Count}, focused {_focused}";

        private Utf8JsonWriter Writer
        {
            get
            {
                if (_json is null)
                {
                    _json = new Utf8JsonWriter(_stream);
                    _json.WriteStartObject();
                    _json.WriteStartArray("pieces");
                }
                return _json;
            }
        }

        internal string Json()
        {
            var json = Writer;
            json.WriteEndArray();
            json.WriteEndObject();
            json.Flush();
            return Encoding.UTF8.GetString(_stream.ToArray());
        }

        private Rect Bounds(FrameworkElement element) =>
            element.TransformToVisual(host).TransformBounds(new Rect(0, 0, element.ActualWidth, element.ActualHeight));

        private static uint Argb(Windows.UI.Color c, double opacity) =>
            (uint)Math.Round(c.A * opacity) << 24 | (uint)c.R << 16 | (uint)c.G << 8 | c.B;

        /// <summary>A solid brush's colour; a gradient's first stop (the top of the panels' vertical chrome).</summary>
        private static uint Argb(Brush? brush, double opacity) => brush switch
        {
            SolidColorBrush solid => Argb(solid.Color, solid.Opacity * opacity),
            GradientBrush { GradientStops.Count: > 0 } gradient => Argb(gradient.GradientStops.OrderBy(s => s.Offset).First().Color, gradient.Opacity * opacity),
            _ => 0,
        };

        /// <summary>A vertical gradient's last stop; null for anything else (drawn solid).</summary>
        private static uint? ArgbEnd(Brush? brush, double opacity) =>
            brush is GradientBrush { GradientStops.Count: > 1 } gradient
                ? Argb(gradient.GradientStops.OrderBy(s => s.Offset).Last().Color, gradient.Opacity * opacity)
                : null;

        private void Rect(string name, Rect r)
        {
            Writer.WriteStartArray(name);
            foreach (var v in new[] { r.X, r.Y, r.Width, r.Height }) Writer.WriteNumberValue(Math.Round(v, 2));
            Writer.WriteEndArray();
        }

        private void Begin(string kind, Rect rect, Rect? clip)
        {
            Count++;
            Writer.WriteStartObject();
            Writer.WriteString("kind", kind);
            Rect("rect", rect);
            if (clip is { } c) Rect("clip", c);
        }

        internal void Visit(DependencyObject node, Rect? clip, double opacity, int column)
        {
            if (node is UIElement element)
            {
                if (element.Visibility != Visibility.Visible) return;
                // Hidden fills count as shown; the open/close fade applies to the host too, so it isn't counted twice.
                if (!hidden.Contains(element) && !ReferenceEquals(element, motion)) opacity *= element.Opacity;
                if (opacity <= 0) return;
            }
            if (node is FrameworkElement { ActualWidth: <= 0 } or FrameworkElement { ActualHeight: <= 0 }) return;
            switch (node)
            {
                case ScrollViewer scroller:
                    var view = Bounds(scroller);
                    if (clip is { } outer) view.Intersect(outer);
                    clip = view;
                    break;
                case Button button:
                    var label = FirstText(button);
                    if (isFocused(button)) _focused = $"column {column} row {_rows.Count(r => r.StartsWith($"{column}:", StringComparison.Ordinal))} {label}";
                    _rows.Add($"{column}:{label}");
                    break;
                case Border border:
                    Box(border, border.Background, border.BorderBrush, border.BorderThickness.Left, border.CornerRadius.TopLeft, clip, opacity);
                    break;
                case Grid grid:
                    Box(grid, grid.Background, grid.BorderBrush, grid.BorderThickness.Left, grid.CornerRadius.TopLeft, clip, opacity);
                    break;
                case StackPanel stack:
                    Box(stack, stack.Background, stack.BorderBrush, stack.BorderThickness.Left, stack.CornerRadius.TopLeft, clip, opacity);
                    break;
                case TextBlock text:
                    Text(text, text.Text, text.FontFamily, text.FontSize, text.FontWeight.Weight, text.Foreground, text.CharacterSpacing, clip, opacity);
                    return;
                case FontIcon icon:
                    Text(icon, icon.Glyph, icon.FontFamily, icon.FontSize, icon.FontWeight.Weight, icon.Foreground, 0, clip, opacity);
                    return;
                case Path path:
                    if (GlyphOf(path) is { } data) Glyph(path, data, path.Fill, clip, opacity);
                    return;
                case PathIcon pathIcon:
                    if (GlyphOf(pathIcon) is { } iconData) Glyph(pathIcon, iconData, pathIcon.Foreground, clip, opacity);
                    return;
            }
            var count = VisualTreeHelper.GetChildrenCount(node);
            for (var i = 0; i < count; i++) Visit(VisualTreeHelper.GetChild(node, i), clip, opacity, column);
        }

        private static string FirstText(DependencyObject node)
        {
            if (node is TextBlock { Text: { Length: > 0 } text }) return text;
            var count = VisualTreeHelper.GetChildrenCount(node);
            for (var i = 0; i < count; i++)
                if (FirstText(VisualTreeHelper.GetChild(node, i)) is { Length: > 0 } found && found.Length > 1) return found;
            return string.Empty;
        }

        private void Box(FrameworkElement element, Brush? fill, Brush? stroke, double line, double radius, Rect? clip, double opacity)
        {
            var (fillArgb, strokeArgb) = (Argb(fill, opacity), line > 0 ? Argb(stroke, opacity) : 0);
            if (fillArgb >> 24 == 0 && strokeArgb >> 24 == 0) return;
            Begin("box", Bounds(element), clip);
            Writer.WriteNumber("radius", radius);
            Writer.WriteNumber("fill", fillArgb);
            Writer.WriteNumber("stroke", strokeArgb);
            Writer.WriteNumber("line", strokeArgb == 0 && ArgbEnd(stroke, opacity) is null ? 0 : line);
            if (ArgbEnd(fill, opacity) is { } fillEnd) Writer.WriteNumber("fill_end", fillEnd);
            if (line > 0 && ArgbEnd(stroke, opacity) is { } strokeEnd) Writer.WriteNumber("stroke_end", strokeEnd);
            Writer.WriteEndObject();
        }

        private void Text(FrameworkElement element, string text, FontFamily family, double size, ushort weight, Brush? color, int spacing, Rect? clip, double opacity)
        {
            if (string.IsNullOrEmpty(text)) return;
            Begin("text", Bounds(element), clip);
            Writer.WriteString("text", text);
            Writer.WriteNumber("size", size);
            Writer.WriteNumber("color", Argb(color, opacity));
            Writer.WriteNumber("weight", weight);
            // The container's inner right edge: XAML's box for a letter-spaced caption leaves out its last spacing.
            var right = Bounds(element).Right;
            if (VisualTreeHelper.GetParent(element) is FrameworkElement parent)
                right = Math.Max(right, Bounds(parent).Right - (parent is Border b ? b.Padding.Right : 0));
            Writer.WriteNumber("right", Math.Round(right, 2));
            // Inter (the app font, a package path) or a system family by name: an icon font.
            Writer.WriteString("family", family.Source.Contains('#') || family.Source.Contains('/') ? string.Empty : family.Source);
            Writer.WriteNumber("spacing", Math.Round(spacing / 1000.0 * size, 3));
            Writer.WriteEndObject();
        }

        private void Glyph(FrameworkElement element, string data, Brush? color, Rect? clip, double opacity)
        {
            Begin("path", Bounds(element), clip);
            Writer.WriteString("data", data);
            Writer.WriteNumber("color", Argb(color, opacity));
            Writer.WriteEndObject();
        }

        /// <summary>A For You glyph by its row's x:Name; otherwise a section glyph by its place in its 24-unit grid.</summary>
        private static string? GlyphOf(FrameworkElement element)
        {
            // First: a PathIcon draws through a Path of its own in a Grid, which the place rule took for a section's.
            for (DependencyObject? node = element; node is not null; node = VisualTreeHelper.GetParent(node))
                if (node is Button { Name: { Length: > 0 } name } && ForYouGlyphs.TryGetValue(name, out var data)) return data;
            if (element is Path && VisualTreeHelper.GetParent(element) is Grid grid)
            {
                var index = grid.Children.IndexOf(element);
                return index >= 0 && index < SectionGlyphs.Length ? SectionGlyphs[index] : null;
            }
            return null;
        }
    }
}
#endif
