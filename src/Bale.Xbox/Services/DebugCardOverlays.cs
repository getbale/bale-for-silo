#if DEBUG_SERVER
using System.Globalization;
using Bale.Core.Browse;

namespace Bale.Xbox.Services;

internal static class DebugCardOverlays
{
    /// <summary>Debug `overlays`: where the card overlays come from, and the badge metrics at poster and wide card widths.</summary>
    internal static async Task<string> DescribeAsync()
    {
        var prefs = Session.Client is { } client ? await client.ShownCardOverlaysAsync() : null;
        if (prefs is null) return "overlays source=pending\n";
        return $"overlays source={prefs.Source} enabled={prefs.Enabled} preset={prefs.Preset.ToString().ToLowerInvariant()}\n"
            + $"document={prefs.SourceDocument ?? "null"}\n"
            + await DebugServer.OnUiAsync(() => Sizes(prefs, "poster", LayoutV2.Tokens.Poster.Width, false)
                + Sizes(prefs, "wide", LayoutV2.Tokens.Wide.Width, true));
    }

    /// <summary>What the canvas has at 1080p, for when the page can't say.</summary>
    private const double PixelScaleAt1080p = 2;

    private static string Sizes(CardOverlayPreferences prefs, string shape, double width, bool wide)
    {
        var raster = Windows.UI.Xaml.Window.Current.Content?.XamlRoot?.RasterizationScale ?? PixelScaleAt1080p;
        var m = CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, width, wide, LayoutV2.Tokens.Poster.Width, raster);
        return string.Create(CultureInfo.InvariantCulture, $"{shape} width={width:0.##} scale={m.Scale:0.####} font={m.FontSize:0.##} weight={m.Weight} tracking={m.Tracking / 1000d:0.###} line={m.FontSize:0.##} height={m.Height:0.##} pad={m.PaddingInline:0.##}x{m.PaddingBlock:0.##} border={m.Border:0.##} gap={m.StackGap:0.##} inset={m.EdgeInset:0.##} radius={m.Radius:0.##}\n");
    }
}
#endif
