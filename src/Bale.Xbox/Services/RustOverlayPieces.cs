using System.Text;
using System.Text.Json;
using Windows.Foundation;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>What a XAML element shows, as the boxes and lines of text that Rust draws in its place (surface_abi.rs).</summary>
internal static class RustOverlayPieces
{
    internal abstract record Piece;
    internal sealed record BoxP(Rect Rect, double Radius, uint Fill, uint Border, double BorderWidth) : Piece;
    internal sealed record TextP(Rect Rect, string Text, int Weight, double Size, double Line, uint Color, int Lines, bool Centered, bool Right, string? SystemFont, double Spacing) : Piece;

    /// <summary>
    /// Reads <paramref name="element"/> and what it holds, in drawing order, into pieces: a Border's or Panel's background and
    /// border and a TextBlock's text. <paramref name="hidden"/> is the element Rust
    /// hid (its own opacity counts as 1).
    /// </summary>
    internal static void Snapshot(FrameworkElement element, UIElement host, List<Piece> into, UIElement hidden, double opacity = 1)
    {
        if (element.Visibility != Visibility.Visible) return;
        opacity *= ReferenceEquals(element, hidden) ? 1 : element.Opacity;
        if (opacity <= 0) return;
        if (element.ActualWidth <= 0 || element.ActualHeight <= 0) return;
        switch (element)
        {
            case Border border:
                into.Add(BoxPiece(Bounds(border, host), border.CornerRadius.TopLeft * DrawnScale(border, host), border.Background,
                    border.BorderBrush, border.BorderThickness.Left * DrawnScale(border, host), opacity));
                break;
            case Panel { Background: not null } panel:
                into.Add(BoxPiece(Bounds(panel, host), 0, panel.Background, null, 0, opacity));
                break;
            case TextBlock text:
                if (string.IsNullOrEmpty(text.Text)) return;
                var scale = DrawnScale(text, host);
                var size = text.FontSize * scale;
                // Inter's own line (ascent and descent) where the style sets none.
                var line = (text.LineHeight > 0 ? text.LineHeight : text.FontSize * 1.21) * scale;
                var bounds = Bounds(text, host);
                // Its box is from the last layout, which may be older than its text: left-aligned text may run to its parent's right edge.
                if (text.TextAlignment == TextAlignment.Left && VisualTreeHelper.GetParent(text) is FrameworkElement parent
                    && parent.ActualWidth > 0)
                {
                    var room = Bounds(parent, host);
                    bounds.Width = Math.Max(bounds.Width, room.Right - bounds.X);
                }
                into.Add(new TextP(bounds, text.Text, text.FontWeight.Weight, size, line, Argb(text.Foreground, opacity),
                    Math.Max(1, (int)Math.Round(bounds.Height / line)), text.TextAlignment == TextAlignment.Center,
                    text.TextAlignment == TextAlignment.Right, SystemFont(text.FontFamily), text.CharacterSpacing * size / 1000));
                return;
        }
        var count = VisualTreeHelper.GetChildrenCount(element);
        for (var i = 0; i < count; i++)
            if (VisualTreeHelper.GetChild(element, i) is FrameworkElement child)
                Snapshot(child, host, into, hidden, opacity);
    }

    private static string? SystemFont(FontFamily? font)
    {
        var family = font?.Source;
        if (family?.Contains("InterVariable.ttf", StringComparison.OrdinalIgnoreCase) == true) return null;
        return family;
    }

    private static BoxP BoxPiece(Rect rect, double radius, Brush? fill, Brush? border, double borderWidth, double opacity) =>
        new(rect, radius, Argb(fill, opacity), Argb(border, opacity), borderWidth);

    private static Rect Bounds(FrameworkElement element, UIElement host) =>
        element.TransformToVisual(host).TransformBounds(new Rect(0, 0, element.ActualWidth, element.ActualHeight));

    /// <summary>How much bigger than its own size the element is drawn (a focus scale).</summary>
    private static double DrawnScale(FrameworkElement element, UIElement host) =>
        element.ActualWidth > 0 ? Bounds(element, host).Width / element.ActualWidth : 1;

    private static uint Argb(Brush? brush, double opacity)
    {
        if (brush is not SolidColorBrush solid) return 0;
        var c = solid.Color;
        var alpha = (uint)Math.Clamp(Math.Round(c.A * solid.Opacity * opacity), 0, 255);
        return alpha << 24 | (uint)c.R << 16 | (uint)c.G << 8 | c.B;
    }

    internal static string SnapshotJson(List<Piece> pieces)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartArray("pieces");
            foreach (var piece in pieces) Write(json, piece);
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    private static void Write(Utf8JsonWriter json, Piece piece)
    {
        json.WriteStartObject();
        switch (piece)
        {
            case BoxP box:
                json.WriteString("kind", "box");
                WriteRect(json, box.Rect);
                json.WriteNumber("radius", Math.Round(box.Radius, 2));
                json.WriteNumber("fill", box.Fill);
                json.WriteNumber("border", box.Border);
                json.WriteNumber("border_width", Math.Round(box.BorderWidth, 2));
                break;
            case TextP text:
                json.WriteString("kind", "text");
                WriteRect(json, text.Rect);
                json.WriteString("text", text.Text);
                json.WriteNumber("weight", text.Weight);
                json.WriteNumber("size", Math.Round(text.Size, 2));
                json.WriteNumber("line", Math.Round(text.Line, 2));
                json.WriteNumber("color", text.Color);
                json.WriteNumber("lines", text.Lines);
                json.WriteBoolean("centered", text.Centered);
                json.WriteBoolean("right", text.Right);
                if (text.SystemFont is { } font) json.WriteString("system_font", font);
                json.WriteNumber("spacing", text.Spacing);
                break;
        }
        json.WriteEndObject();
    }

    private static void WriteRect(Utf8JsonWriter json, Rect rect)
    {
        json.WriteStartArray("rect");
        json.WriteNumberValue(Math.Round(rect.X, 2));
        json.WriteNumberValue(Math.Round(rect.Y, 2));
        json.WriteNumberValue(Math.Round(rect.Width, 2));
        json.WriteNumberValue(Math.Round(rect.Height, 2));
        json.WriteEndArray();
    }
}
