using Bale.Core.Browse;

namespace Bale.Xbox.Controls;

/// <summary>
/// The colours of Silo's card badges for a preset and the server's style, which the Rust pages hand to bale_ui with each
/// card's badges.
/// </summary>
internal static class CardOverlayColors
{
    private static readonly CardOverlayColor White = new(255, 255, 255);

    internal static (CardOverlayColor Fill, CardOverlayColor Text, CardOverlayColor Border) ColorsFor(
        CardOverlayPreferences prefs, CardOverlayBadge badge)
    {
        var accent = CardOverlayColor.Parse(badge.Accent);
        var tintFill = prefs.Preset is CardOverlayPreset.Classic or CardOverlayPreset.Pill or CardOverlayPreset.Vibrant;
        var tintBorder = prefs.Preset is CardOverlayPreset.Square or CardOverlayPreset.Plate;
        var tintText = prefs.Preset is CardOverlayPreset.Minimal or CardOverlayPreset.Square or CardOverlayPreset.Band;
        var fill = prefs.Preset switch
        {
            CardOverlayPreset.Minimal or CardOverlayPreset.Band => default,
            CardOverlayPreset.Vibrant => accent ?? new(220, 220, 220, 242),
            CardOverlayPreset.Pill => accent is { } pill ? new CardOverlayColor(20, 20, 30, 179).Tint(pill, 0.20) : new(20, 20, 30, 179),
            CardOverlayPreset.Square => new(0, 0, 0, 204),
            CardOverlayPreset.Plate => new(0, 0, 0, 184),
            _ => accent is { } classic ? new CardOverlayColor(0, 0, 0, 153).Tint(classic, 0.28) : new(0, 0, 0, 153),
        };
        var text = tintText && accent is { } type ? type : prefs.Preset == CardOverlayPreset.Vibrant ? fill.ReadableText
            : prefs.Preset == CardOverlayPreset.Minimal ? new(255, 255, 255, 217) : White;
        var outline = tintBorder && accent is { } edge
            ? prefs.Preset == CardOverlayPreset.Plate ? default(CardOverlayColor).Tint(edge, 0.45) : edge
            : new CardOverlayColor(255, 255, 255, prefs.Preset == CardOverlayPreset.Plate ? (byte)26 : (byte)38);

        var customFill = CardOverlayColor.Parse(prefs.Style?.Background);
        var solid = customFill is { A: >= 128 };
        var accentText = accent is { } color && prefs.Preset is CardOverlayPreset.Minimal or CardOverlayPreset.Band
            && (!solid || color.Contrast(customFill!.Value) >= 3);
        if (customFill is { } background)
        {
            fill = accent is { } tint && (tintFill || tintText && !accentText && !tintBorder)
                ? background.Tint(tint, 0.30) : background;
        }
        if (!accentText)
            text = CardOverlayColor.Parse(prefs.Style?.TextColor) ?? (solid ? customFill!.Value.ReadableText
                : tintFill && customFill is not null ? White : text);
        if (!(tintBorder && accent is not null))
            outline = CardOverlayColor.Parse(prefs.Style?.BorderColor) ?? outline;
        return (fill, text, outline);
    }

#if DEBUG_SERVER
    /// <summary>Debug `overlays`: the card-overlays source and the badge metrics at poster and wide card widths.</summary>
    internal static string Describe()
    {
        var prefs = Services.MenuCardOverlays.Current;
        if (prefs is null) return "overlays source=pending\n";
        var output = $"overlays source={prefs.Source} enabled={prefs.Enabled} preset={prefs.Preset.ToString().ToLowerInvariant()}\n"
            + $"document={prefs.SourceDocument ?? "null"}\n";
        var poster = Services.LayoutV2.Tokens.Poster.Width;
        var raster = Windows.UI.Xaml.Window.Current.Content?.XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p;
        return output + Sizes("poster", poster, false) + Sizes("wide", Services.LayoutV2.Tokens.Wide.Width, true);

        string Sizes(string shape, double width, bool wide)
        {
            var m = CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, width, wide, poster, raster);
            return string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{shape} width={width:0.##} scale={m.Scale:0.####} font={m.FontSize:0.##} weight={m.Weight} tracking={m.Tracking / 1000d:0.###} line={m.FontSize:0.##} height={m.Height:0.##} pad={m.PaddingInline:0.##}x{m.PaddingBlock:0.##} border={m.Border:0.##} gap={m.StackGap:0.##} inset={m.EdgeInset:0.##} radius={m.Radius:0.##}\n");
        }
    }
#endif
}
