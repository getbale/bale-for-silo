using System.Text;
using System.Text.Json;
using Windows.Foundation;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>Measured XAML geometry sent to the shared Rust overlay renderer.</summary>
internal static class RustOverlayPieces
{
    internal sealed record Fill(double From, double To, double Ms, bool Grow, double Width = 0);

    internal abstract record Piece;
    internal sealed record SkipLiftP(double Y, bool Animate) : Piece;
    internal sealed record ArtworkTextP : Piece;
    internal sealed record LoadingBarP(Rect Rect, bool Animate, bool Timeline) : Piece;
    internal sealed record BufferShadeP(Rect Rect) : Piece;
    internal sealed record SkipChipP(Rect Rect, string Change, string Landing) : Piece;
    internal sealed record TransportShadeP(Rect Rect) : Piece;
    internal sealed record BoxP(Rect Rect, double Radius, uint Fill, uint Border, double BorderWidth) : Piece;
    internal sealed record TextP(Rect Rect, string Text, int Weight, double Size, double Line, uint Color, int Lines, bool Centered, bool Right, string? SystemFont, double Spacing) : Piece;
    internal sealed record PictureP(Rect Rect, double Radius, string Path, double Blur = 0, bool Logo = false) : Piece;
    internal sealed record StartShadeP(Rect Rect) : Piece;
    internal sealed record FadeP(double Ms) : Piece;
    internal sealed record ClipP(Rect Rect) : Piece;
    internal sealed record FillP(Rect Rect, double Radius, uint Color, Fill Fill) : Piece;

    /// <summary>
    /// Reads <paramref name="element"/> and what it holds, in drawing order, into pieces: a Border's or Panel's background and
    /// border, a TextBlock's text, and a countdown fill in a fill element's place. <paramref name="hidden"/> is the element
    /// Rust hid (its own opacity counts as 1).
    /// </summary>
    internal static void Snapshot(FrameworkElement element, UIElement host, List<Piece> into, UIElement hidden,
        Dictionary<FrameworkElement, Fill>? fills, double opacity = 1)
    {
        if (element.Visibility != Visibility.Visible) return;
        opacity *= ReferenceEquals(element, hidden) ? 1 : element.Opacity;
        if (opacity <= 0) return;
        // Before the size check: a fill XAML has at 0 wide still has its place.
        if (fills is not null && fills.TryGetValue(element, out var fill) && element is Border fillBorder)
        {
            var rect = Bounds(element, host);
            var scale = DrawnScale(element, host);
            if (fill.Width > 0) rect.Width = fill.Width * scale;
            into.Add(new FillP(rect, fillBorder.CornerRadius.TopLeft * scale, Argb(fillBorder.Background, opacity), fill));
            return;
        }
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
                // Its box is from the last layout, which may be older than its text (a countdown that changed this
                // tick): left-aligned text may run to its parent's right edge.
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
                Snapshot(child, host, into, hidden, fills, opacity);
    }

    internal static string? SystemFont(FontFamily? font)
    {
        var family = font?.Source;
        if (family?.Contains("InterVariable.ttf", StringComparison.OrdinalIgnoreCase) == true) return null;
        return family;
    }

    internal static BoxP BoxPiece(Rect rect, double radius, Brush? fill, Brush? border, double borderWidth, double opacity) =>
        new(rect, radius, Argb(fill, opacity), Argb(border, opacity), borderWidth);

    internal static Rect Bounds(FrameworkElement element, UIElement host) =>
        element.TransformToVisual(host).TransformBounds(new Rect(0, 0, element.ActualWidth, element.ActualHeight));

    /// <summary>How much bigger than its own size the element is drawn (a focus scale).</summary>
    internal static double DrawnScale(FrameworkElement element, UIElement host) =>
        element.ActualWidth > 0 ? Bounds(element, host).Width / element.ActualWidth : 1;

    internal static uint Argb(Brush? brush, double opacity)
    {
        if (brush is not SolidColorBrush solid) return 0;
        var c = solid.Color;
        var alpha = (uint)Math.Clamp(Math.Round(c.A * solid.Opacity * opacity), 0, 255);
        return alpha << 24 | (uint)c.R << 16 | (uint)c.G << 8 | c.B;
    }

    internal static string OverlayJson(IReadOnlyList<List<Piece>?> parts)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartArray("parts");
            foreach (var part in parts)
                WritePieces(json, part);
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    internal static void WritePieces(Utf8JsonWriter json, List<Piece>? pieces, string? name = null)
    {
        if (name is null) json.WriteStartArray();
        else json.WriteStartArray(name);
        foreach (var piece in pieces ?? [])
        {
            json.WriteStartObject();
            switch (piece)
            {
                case ArtworkTextP:
                    json.WriteString("kind", "artwork_text");
                    WriteRect(json, default);
                    break;
                case SkipLiftP lift:
                    json.WriteString("kind", "skip_lift");
                    WriteRect(json, new Rect(0, lift.Y, 0, 0));
                    json.WriteBoolean("animate", lift.Animate);
                    break;
                case LoadingBarP bar:
                    json.WriteString("kind", "loading_bar");
                    WriteRect(json, bar.Rect);
                    json.WriteBoolean("animate", bar.Animate);
                    json.WriteBoolean("timeline", bar.Timeline);
                    break;
                case BufferShadeP buffer:
                    json.WriteString("kind", "buffer_shade");
                    WriteRect(json, buffer.Rect);
                    break;
                case TransportShadeP shade:
                    json.WriteString("kind", "transport_shade");
                    WriteRect(json, shade.Rect);
                    break;
                case SkipChipP chip:
                    json.WriteString("kind", "skip_chip");
                    WriteRect(json, chip.Rect);
                    json.WriteString("change", chip.Change);
                    json.WriteString("landing", chip.Landing);
                    break;
                case BoxP box:
                    json.WriteString("kind", "box");
                    WriteRect(json, box.Rect);
                    json.WriteNumber("radius", Math.Round(box.Radius, 2));
                    json.WriteNumber("fill", box.Fill);
                    json.WriteNumber("border", box.Border);
                    json.WriteNumber("border_width", Math.Round(box.BorderWidth, 2));
                    break;
                case StartShadeP start:
                    json.WriteString("kind", "start_shade");
                    WriteRect(json, start.Rect);
                    break;
                case FadeP fade:
                    json.WriteString("kind", "fade");
                    WriteRect(json, default);
                    json.WriteNumber("ms", fade.Ms);
                    break;
                case PictureP picture:
                    if (picture.Logo) json.WriteBoolean("logo", true);
                    if (picture.Blur > 0) json.WriteNumber("blur", picture.Blur);
                    json.WriteString("kind", "picture");
                    WriteRect(json, picture.Rect);
                    json.WriteNumber("radius", Math.Round(picture.Radius, 2));
                    json.WriteString("path", picture.Path);
                    break;
                case ClipP clip:
                    json.WriteString("kind", "clip");
                    WriteRect(json, clip.Rect);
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
                case FillP fill:
                    json.WriteString("kind", "fill");
                    WriteRect(json, fill.Rect);
                    json.WriteNumber("radius", Math.Round(fill.Radius, 2));
                    json.WriteNumber("color", fill.Color);
                    json.WriteBoolean("grow", fill.Fill.Grow);
                    json.WriteNumber("from", Math.Round(fill.Fill.From, 4));
                    json.WriteNumber("to", fill.Fill.To);
                    json.WriteNumber("ms", Math.Round(fill.Fill.Ms));
                    break;
            }
            json.WriteEndObject();
        }
        json.WriteEndArray();
    }

    internal static void WriteRect(Utf8JsonWriter json, Rect rect)
    {
        json.WriteStartArray("rect");
        json.WriteNumberValue(Math.Round(rect.X, 2));
        json.WriteNumberValue(Math.Round(rect.Y, 2));
        json.WriteNumberValue(Math.Round(rect.Width, 2));
        json.WriteNumberValue(Math.Round(rect.Height, 2));
        json.WriteEndArray();
    }
}
