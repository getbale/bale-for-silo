using System.Text.Json;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Windows.Foundation;
using Windows.UI.Text;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// The parts of a Rust bar's JSON (bar_abi.rs parse_bar) that the shell's top bar and the back bar share (ui-components
/// B.4 Top bar, Back bar): the wordmark, the tabs' style and shades, and one tab. Text is measured at the tokens' styles
/// as TopBarChrome measures it. UI thread only.
/// </summary>
internal static class RustBarJson
{
    private static readonly Dictionary<string, double> LabelWidths = new(StringComparer.Ordinal);
    private static (double Width, double Height, double Spacing)? _wordmark;
    private static double? _labelLine;

    /// <summary>A label's advance (Inter, body size, regular).</summary>
    internal static double LabelWidth(string title)
    {
        if (LabelWidths.TryGetValue(title, out var width)) return width;
        var text = new TextBlock { Text = title, FontFamily = LayoutV2.Inter, FontSize = LayoutV2.Tokens.Body.Size, FontWeight = FontWeights.Normal };
        text.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        return LabelWidths[title] = text.DesiredSize.Width;
    }

    /// <summary>The wordmark's box and tracking at its style (TopBarChrome.StyleWordmark), measured once.</summary>
    internal static (double Width, double Height, double Spacing) Wordmark()
    {
        if (_wordmark is { } known) return known;
        var text = new TextBlock { Text = TopBarChrome.WordmarkText };
        TopBarChrome.StyleWordmark(text);
        text.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        (double Width, double Height, double Spacing) measured =
            (text.DesiredSize.Width, text.DesiredSize.Height, text.CharacterSpacing / 1000.0 * text.FontSize);
        if (measured.Height >= 1) _wordmark = measured;
        return measured;
    }

    /// <summary>A body line's height (Inter, body size).</summary>
    internal static double LabelLine()
    {
        if (_labelLine is { } known) return known;
        var probe = new TextBlock { Text = "Ag", FontFamily = LayoutV2.Inter, FontSize = LayoutV2.Tokens.Body.Size };
        probe.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        var line = probe.DesiredSize.Height;
        if (line >= 1) _labelLine = line;
        return line;
    }

    /// <summary>The wordmark at the bar's leading end, centred in its height.</summary>
    internal static void WriteWordmark(Utf8JsonWriter json, Size bar)
    {
        var (width, height, spacing) = Wordmark();
        json.WriteStartObject("wordmark");
        WriteRect(json, 0, (bar.Height - height) / 2, width, height);
        json.WriteString("text", TopBarChrome.WordmarkText);
        json.WriteNumber("size", LayoutV2.Tokens.Body.Size);
        json.WriteNumber("line", Math.Round(height, 2));
        json.WriteNumber("spacing", Math.Round(spacing, 3));
        json.WriteNumber("color", LayoutColors.TopBarWordmark);
        json.WriteEndObject();
    }

    /// <summary>The sign-in and profile pages' line after the wordmark (ui-pages B.2 item 9): body, quaternary, one
    /// top-bar-tab gap after it.</summary>
    internal static void WriteTagline(Utf8JsonWriter json, Size bar, string text)
    {
        var tokens = LayoutV2.Tokens;
        var width = LabelWidth(text);
        var line = LabelLine();
        json.WriteStartObject("tagline");
        WriteRect(json, Wordmark().Width + tokens.GapSmall, (bar.Height - line) / 2, width, line);
        json.WriteString("text", text);
        json.WriteNumber("size", tokens.Body.Size);
        json.WriteNumber("line", Math.Round(line, 2));
        json.WriteNumber("color", LayoutColors.TextQuaternary);
        json.WriteEndObject();
    }

    /// <summary>The tabs' shared look, the group centred on <paramref name="center"/>, and both shades.</summary>
    internal static void WriteStyle(Utf8JsonWriter json, Size bar, double center, uint markColor)
    {
        var tokens = LayoutV2.Tokens;
        var labelLine = LabelLine();
        json.WriteStartObject("style");
        json.WriteNumber("center", Math.Round(center, 2));
        json.WriteNumber("top", Math.Round((bar.Height - tokens.TopBarHeight) / 2, 2));
        json.WriteNumber("height", tokens.TopBarHeight);
        json.WriteNumber("gap", tokens.GapSmall);
        json.WriteNumber("icon", tokens.TopBarIconSize);
        json.WriteNumber("icon_inset", TopBarLayout.IconInset(tokens));
        json.WriteNumber("label_left", TopBarLayout.LabelLeft(tokens));
        // As TopBarChrome: lifted like every button label.
        json.WriteNumber("label_top", Math.Round((tokens.TopBarHeight - labelLine - tokens.ButtonLabelMarginBottom) / 2, 2));
        json.WriteNumber("label_line", Math.Round(labelLine, 2));
        json.WriteNumber("label_size", tokens.Body.Size);
        json.WriteNumber("label_color", LayoutColors.TopBarLabel);
        json.WriteNumber("pill_color", LayoutColors.TopBarPill);
        json.WriteNumber("cursor_color", LayoutColors.TopBarCursor);
        json.WriteNumber("cursor_width", tokens.TopBarCursor);
        json.WriteNumber("mark_color", markColor);
        json.WriteNumber("mark_height", tokens.TopBarMarkHeight);
        json.WriteNumber("fade_ms", LayoutTokens.TopBarFadeMilliseconds);
        json.WriteNumber("move_ms", TopBarLayout.FocusMilliseconds);
        json.WriteEndObject();

        json.WriteStartArray("shade");
        foreach (var v in new double[] { Rgb(LayoutColors.ArtworkTextShadow), LayoutColors.ArtworkTextShadowOpacity, tokens.ArtworkTextShadowBlur, tokens.ArtworkTextShadowOffsetY })
            json.WriteNumberValue(v);
        json.WriteEndArray();
        json.WriteStartArray("wordmark_shade");
        foreach (var v in new double[] { Rgb(LayoutColors.TopBarWordmarkShadow), LayoutColors.TopBarWordmarkShadowOpacity, tokens.TopBarWordmarkShadowBlur, 0 })
            json.WriteNumberValue(v);
        json.WriteEndArray();
    }

    /// <summary>One tab as an array element; <paramref name="right"/> anchors its right edge there (the back bar's Back).</summary>
    internal static void WriteTab(Utf8JsonWriter json, string icon, string title, TopBarTabState state, bool cursor, double? right = null)
    {
        var tokens = LayoutV2.Tokens;
        var label = LabelWidth(title);
        json.WriteStartObject();
        json.WriteString("icon", icon);
        json.WriteString("title", title);
        json.WriteStartArray("widths");
        json.WriteNumberValue(Math.Round(TopBarLayout.Width(tokens, false, label), 2));
        json.WriteNumberValue(Math.Round(TopBarLayout.Width(tokens, true, label), 2));
        json.WriteEndArray();
        json.WriteStartArray("marks");
        foreach (var expanded in new[] { false, true })
        {
            var m = TopBarLayout.Mark(tokens, expanded, label);
            json.WriteStartArray();
            json.WriteNumberValue(Math.Round(m.X, 2));
            json.WriteNumberValue(Math.Round(m.Y, 2));
            json.WriteNumberValue(Math.Round(m.Width, 2));
            json.WriteEndArray();
        }
        json.WriteEndArray();
        json.WriteBoolean("current", state.Current);
        json.WriteBoolean("expanded", state.Expanded);
        json.WriteBoolean("cursor", state.Expanded && cursor);
        json.WriteNumber("pill", state.PillOpacity);
        json.WriteNumber("ink", state.IconOpacity);
        if (right is { } r) json.WriteNumber("right", Math.Round(r, 2));
        json.WriteEndObject();
    }

    internal static void WriteRect(Utf8JsonWriter json, double x, double y, double width, double height)
    {
        json.WriteStartArray("rect");
        foreach (var v in new[] { x, y, width, height }) json.WriteNumberValue(Math.Round(v, 2));
        json.WriteEndArray();
    }

    private static uint Rgb(uint argb) => argb & 0xFFFFFF;
}
