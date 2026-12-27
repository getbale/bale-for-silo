using System.Globalization;
using Bale.Core.Browse;
using Bale.Core.Layout;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// Original C# implementations of the layout formula helpers before the Rust port (slice 12),
/// kept for differential testing against the Rust-backed wrappers.
/// </summary>
public static class AccentMarkReference
{
    private static readonly uint[] Surfaces = [LayoutColors.PageBackground, LayoutColors.PanelSurface, LayoutColors.DialogSurface];
    private const int Steps = 20;

    public static uint FromServerColor(string? value) => Derive(value, 3, includePills: false);
    public static uint TextFromServerColor(string? value) => Derive(value, 4.5, includePills: true);

    private static uint Derive(string? value, double minimumContrast, bool includePills)
    {
        uint accent = Parse(value) ?? LayoutColors.Accent;
        IEnumerable<uint> surfaces = Surfaces.SelectMany(surface =>
            new[] { surface, Mix(surface, accent, LayoutColors.AccentTintOpacity) });
        if (includePills)
        {
            surfaces = surfaces.Concat(new[] { LayoutColors.PageBackground, LayoutColors.PanelSurface }
                .SelectMany(surface => new[] { Mix(surface, LayoutColors.TextPrimary, 0.10),
                    Mix(surface, LayoutColors.TextPrimary, 0.20) }));
        }
        var grounds = surfaces.Select(Luminance).ToArray();
        for (int step = 0; step <= Steps; step++)
        {
            uint candidate = Mix(accent, LayoutColors.TextPrimary, (double)step / Steps);
            double luminance = Luminance(candidate);
            if (grounds.All(ground => (Math.Max(luminance, ground) + 0.05)
                / (Math.Min(luminance, ground) + 0.05) >= minimumContrast))
                return candidate;
        }
        return LayoutColors.TextPrimary;
    }

    public static uint? Parse(string? value)
    {
        if (value is not { Length: 4 or 7 } || value[0] != '#'
            || !uint.TryParse(value.AsSpan(1), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out uint rgb))
            return null;
        return value.Length == 7 ? 0xFF000000 | rgb
            : 0xFF000000 | ((rgb >> 8) & 0xF) * 0x110000 | ((rgb >> 4) & 0xF) * 0x1100 | (rgb & 0xF) * 0x11;
    }

    private static uint Mix(uint from, uint to, double amount)
    {
        uint Blend(int shift)
        {
            double start = (byte)(from >> shift);
            double end = (byte)(to >> shift);
            return (uint)Math.Round(start + (end - start) * amount) << shift;
        }
        return 0xFF000000 | Blend(16) | Blend(8) | Blend(0);
    }

    public static double Luminance(uint color)
    {
        double Linear(int shift)
        {
            double value = (byte)(color >> shift) / 255.0;
            return value <= 0.04045 ? value / 12.92 : Math.Pow((value + 0.055) / 1.055, 2.4);
        }
        return 0.2126 * Linear(16) + 0.7152 * Linear(8) + 0.0722 * Linear(0);
    }
}

public static class EdgeFadeMaskReference
{
    public static double RampOpacity(double opaque, double clear, double position)
    {
        var length = Math.Abs(opaque - clear);
        return length == 0 ? 1 : Math.Clamp((position - clear) / (opaque - clear), 0, 1);
    }

    public static double MaskOpacity(EdgeFadeMask mask, double position)
    {
        if (mask.Start is { } start && position < start.BandEnd) return RampOpacity(start.Opaque, start.Clear, position);
        if (mask.End is { } end && position > end.BandStart) return RampOpacity(end.Opaque, end.Clear, position);
        return 1;
    }

    public static EdgeFadeMask ForRow(LayoutTokens tokens, double left, double width) =>
        Along(false, left, width, tokens.SafeLeft, tokens.SafeRight, tokens.Platform.Width);

    public static EdgeFadeMask ForGrid(LayoutTokens tokens, double top, double height, bool alignedGrid = false) =>
        alignedGrid
            ? ForGrid(tokens, top, height, tokens.GridTopFade)
            : Along(true, top, height, tokens.SafeTop, tokens.SafeBottom, tokens.Platform.Height);

    public static EdgeFadeMask ForGrid(LayoutTokens tokens, double top, double height, LayoutBand topFade)
    {
        var extent = Math.Max(0, height);
        return new(true, extent, Ramp(topFade.Bottom, topFade.Top, top, extent),
            Ramp(tokens.SafeBottom, tokens.Platform.Height, top, extent));
    }

    private static EdgeFadeMask Along(bool vertical, double origin, double length, double safeStart, double safeEnd, double edge)
    {
        var extent = Math.Max(0, length);
        return new(vertical, extent, Ramp(safeStart, 0, origin, extent), Ramp(safeEnd, edge, origin, extent));
    }

    private static EdgeRamp? Ramp(double opaque, double clear, double origin, double extent)
    {
        var o = opaque - origin;
        var c = clear - origin;
        var start = Math.Max(0, Math.Min(o, c));
        var end = Math.Min(extent, Math.Max(o, c));
        return end > start ? new EdgeRamp(o, c, start, end) : null;
    }
}

public static class AzColumnLayoutReference
{
    public static AzColumnRow[] Rows(LayoutTokens tokens, int highlight)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(highlight);
        ArgumentOutOfRangeException.ThrowIfGreaterThanOrEqual(highlight, AzColumnLayout.EntryCount);
        var rows = new AzColumnRow[AzColumnLayout.EntryCount];
        double height = 0;
        for (int index = 0; index < rows.Length; index++)
        {
            var text = Math.Abs(index - highlight) switch
            {
                0 => tokens.AzHighlightText,
                1 => tokens.AzAdjacentText,
                2 => tokens.AzNearText,
                _ => tokens.AzRestText,
            };
            rows[index] = new(height, text);
            height += text.LineHeight;
        }

        var band = tokens.AzColumnBand;
        double top = tokens.Snap(band.Top + (band.Height - height) / 2);
        for (int index = 0; index < rows.Length; index++)
            rows[index] = rows[index] with { Top = rows[index].Top + top };
        return rows;
    }
}

public static class TopBarLayoutReference
{
    public static TopBarTabState ResolveState(TopBarTab tab, TopBarTab? current, TopBarTab? focused, bool barFocused)
    {
        bool selected = tab == current;
        double fill = (selected, barFocused) switch
        {
            (true, true) => LayoutColors.TopBarCurrentPillFocusedOpacity,
            (true, false) => LayoutColors.TopBarCurrentPillRestOpacity,
            (false, true) => LayoutColors.TopBarPillFocusedOpacity,
            _ => LayoutColors.TopBarPillRestOpacity,
        };
        double icon = selected || barFocused
            ? LayoutColors.TopBarOtherLabelFocusedOpacity
            : LayoutColors.TopBarOtherLabelRestOpacity;
        return new(selected, tab == focused, fill, icon);
    }

    public static TopBarTab Destination(string? page, LibraryTabType? library) => (page, library) switch
    {
        ("search", _) => TopBarTab.Search,
        ("foryou", _) => TopBarTab.ForYou,
        ("calendar", _) => TopBarTab.Calendar,
        (_, LibraryTabType.Movies) => TopBarTab.Movies,
        (_, LibraryTabType.Series) => TopBarTab.Series,
        (_, LibraryTabType.Music) => TopBarTab.Music,
        (_, LibraryTabType.Audiobooks) => TopBarTab.Audiobooks,
        (_, null) => TopBarTab.Home,
        _ => TopBarTab.Mixed,
    };

    public static double IconInset(LayoutTokens tokens) => (tokens.TopBarHeight - tokens.TopBarIconSize) / 2;
    public static double LabelLeft(LayoutTokens tokens) => IconInset(tokens) + tokens.TopBarIconSize + tokens.TopBarLabelGap;
    public static double Width(LayoutTokens tokens, bool expanded, double labelWidth) => expanded
        ? LabelLeft(tokens) + labelWidth + tokens.TopBarLabelEndPadding
        : tokens.TopBarHeight;

    public static TopBarMark Mark(LayoutTokens tokens, bool expanded, double labelWidth)
    {
        double iconUnit = tokens.TopBarIconSize / 24; // The icons' own grid.
        double height = tokens.TopBarMarkHeight;
        double inkBottom = expanded
            ? (tokens.TopBarHeight + tokens.Body.Size * (LayoutTokens.InterAscentUnits - LayoutTokens.InterDescentUnits)
                / LayoutTokens.InterUnitsPerEm) / 2
            : IconInset(tokens) + 22 * iconUnit;
        return new(expanded ? LabelLeft(tokens) : IconInset(tokens) + 4 * iconUnit,
            (inkBottom + tokens.TopBarHeight - height) / 2, expanded ? labelWidth : 16 * iconUnit, height);
    }
}
