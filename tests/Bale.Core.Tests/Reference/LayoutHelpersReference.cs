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

public static class OverlayMenuLayoutReference
{
    public static OverlayMenuLayout ForDetail(LayoutTokens tokens, double openerBottom, IReadOnlyList<double> rowHeights,
        bool hasHeader, double dividerHeight = 0)
    {
        var bottom = Math.Clamp(tokens.Snap(openerBottom), tokens.SafeTop, tokens.SafeBottom);
        var size = Fit(tokens, bottom - tokens.SafeTop, rowHeights, hasHeader, dividerHeight);
        return size with { Left = tokens.MenuPanelLeft, Top = bottom - size.Height };
    }

    public static OverlayMenuLayout ForCalendarFilter(LayoutTokens tokens, double openerBottom,
        IReadOnlyList<double> rowHeights, bool hasHeader = false)
    {
        var top = tokens.Snap(openerBottom + tokens.GapSmall);
        var size = Fit(tokens, tokens.SafeBottom - top, rowHeights, hasHeader, dividerHeight: 0);
        // A capped list shows its count: the header's height counts in the one fit.
        if (size.IsCapped && !hasHeader) size = Fit(tokens, tokens.SafeBottom - top, rowHeights, hasHeader: true, dividerHeight: 0);
        return size with { Left = tokens.MenuPanelLeft, Top = top };
    }

    public static OverlayMenuLayout ForCard(LayoutTokens tokens, double cardLeft, double cardTop, double cardWidth,
        IReadOnlyList<double> rowHeights)
    {
        var available = tokens.SafeBottom - tokens.SafeTop;
        var size = Fit(tokens, available, rowHeights, hasHeader: false, dividerHeight: 0);
        if (size.IsCapped) size = Fit(tokens, available, rowHeights, hasHeader: true, dividerHeight: 0);
        var rightOfCard = tokens.Snap(cardLeft + cardWidth + tokens.GapMedium);
        var leftOfCard = tokens.Snap(cardLeft - tokens.GapMedium - size.Width);
        var lastLeft = tokens.ContentRight - size.Width;
        var left = rightOfCard <= lastLeft ? rightOfCard : leftOfCard;
        return size with
        {
            Left = Math.Clamp(left, tokens.ContentLeft, lastLeft),
            Top = Math.Clamp(tokens.Snap(cardTop), tokens.SafeTop, tokens.SafeBottom - size.Height),
        };
    }

    private static OverlayMenuLayout Fit(LayoutTokens tokens, double available, IReadOnlyList<double> rows, bool hasHeader,
        double dividerHeight)
    {
        var chrome = (hasHeader ? tokens.MenuHeaderHeight : 0) + 2 * tokens.MenuPanelPadding;
        var fullHeight = rows.Sum() + dividerHeight;
        var rowSpace = Math.Max(0, available - chrome);
        if (fullHeight <= rowSpace)
            return new(0, 0, tokens.MenuPanelWidth, chrome + fullHeight, fullHeight, rows.Count, false);

        var whole = 0;
        var used = 0.0;
        while (whole + 1 < rows.Count && used + rows[whole] + tokens.MenuHint(rows[whole + 1]) <= rowSpace)
            used += rows[whole++];
        var height = Math.Min(rowSpace, used + tokens.MenuHint(rows[whole]));
        return new(0, 0, tokens.MenuPanelWidth, Math.Min(available, chrome + height), height, whole, true);
    }

    public static OverlayMenuViewport Viewport(OverlayMenuLayout layout, LayoutTokens tokens, IReadOnlyList<double> rowHeights,
        int previousFirst, int focusedRow)
    {
        if (!layout.IsCapped || rowHeights.Count == 0) return new(0, 0, layout.RowsHeight, 0, 0);

        var count = rowHeights.Count;
        var frame = layout.RowsHeight;
        double Above(int first) => first > 0 ? tokens.MenuHint(rowHeights[first - 1]) : 0;
        double Below(int last) => last < count - 1 ? tokens.MenuHint(rowHeights[last + 1]) : 0;
        double Rows(int first, int last)
        {
            var sum = 0.0;
            for (var i = first; i <= last; i++) sum += rowHeights[i];
            return sum;
        }
        double Extent(int first, int last) => Above(first) + Rows(first, last) + Below(last);
        int LastFrom(int first)
        {
            var last = first;
            while (last + 1 < count && Extent(first, last + 1) <= frame) last++;
            return last;
        }
        int FirstTo(int last)
        {
            var first = last;
            while (first > 0 && Extent(first - 1, last) <= frame) first--;
            return first;
        }

        var lastFirst = FirstTo(count - 1);
        var focused = Math.Clamp(focusedRow, 0, count - 1);
        var start = Math.Clamp(previousFirst, 0, lastFirst);
        if (focused < start) start = focused;
        else if (focused > LastFrom(start)) start = FirstTo(focused);
        start = Math.Clamp(start, 0, lastFirst);
        var end = LastFrom(start);
        var above = Above(start);
        return new(start, Rows(0, start - 1) - above, Extent(start, end), above, Below(end));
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
