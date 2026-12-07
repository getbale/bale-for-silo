namespace Bale.Core.Layout;

/// <summary>
/// One linear ramp of an edge fade along a scrolling viewport's axis, in that viewport's own coordinates: opacity 1 at
/// <see cref="Opaque"/> (a safe line) and 0 at <see cref="Clear"/> (the screen edge it faces).
/// <see cref="BandStart"/>..<see cref="BandEnd"/> is the part of the ramp inside the viewport; the ends may lie outside it
/// when the viewport cuts the margin.
/// </summary>
public readonly record struct EdgeRamp(double Opaque, double Clear, double BandStart, double BandEnd)
{
    public double Length => Math.Abs(Opaque - Clear);
    public double BandLength => BandEnd - BandStart;

    /// <summary>The ramp's opacity at <paramref name="position"/>: linear from 0 at the clear end to 1 at the opaque end.</summary>
    public double Opacity(double position) =>
        Length == 0 ? 1 : Math.Clamp((position - Clear) / (Opaque - Clear), 0, 1);
}

/// <summary>
/// The edge fade of one scrolling row or grid (ui-spec §2.3 rule 4 and §2.2 "Edge fade"): one fixed opacity mask over the
/// viewport, not a per-card effect, so cards move under it and fade continuously. It is opaque inside the safe area (focus
/// rings end on the safe lines and are never dimmed) and falls linearly to 0 across the margin, from each safe line to the
/// screen edge it faces, the same on every edge (owner 12-03): left and right for rows, top and bottom for grids. It never
/// depends on the scroll offset. A viewport that starts or ends inside the safe area has no ramp on that side (a grid under
/// a fixed header: its content should never reach the safe top line). Positions are along the scrolling axis, in the
/// viewport's own coordinates.
/// </summary>
public readonly record struct EdgeFadeMask(bool Vertical, double Extent, EdgeRamp? Start, EdgeRamp? End)
{
    /// <summary>Where the mask's opaque part begins: everything from here to <see cref="OpaqueEnd"/> is drawn unmasked.</summary>
    public double OpaqueStart => Start?.BandEnd ?? 0;

    /// <summary>Where the mask's opaque part ends.</summary>
    public double OpaqueEnd => End?.BandStart ?? Extent;

    /// <summary>The mask's opacity at <paramref name="position"/> along the axis.</summary>
    public double Opacity(double position)
    {
        if (Start is { } start && position < start.BandEnd) return start.Opacity(position);
        if (End is { } end && position > end.BandStart) return end.Opacity(position);
        return 1;
    }

    /// <summary>A horizontal row viewport <paramref name="width"/> wide whose left edge sits at canvas x <paramref name="left"/>.</summary>
    public static EdgeFadeMask ForRow(LayoutTokens tokens, double left, double width)
    {
        ArgumentNullException.ThrowIfNull(tokens);
        return Along(false, left, width, tokens.SafeLeft, tokens.SafeRight, tokens.Platform.Width);
    }

    /// <summary>A vertical grid viewport <paramref name="height"/> tall whose top edge sits at canvas y <paramref name="top"/>.</summary>
    public static EdgeFadeMask ForGrid(LayoutTokens tokens, double top, double height, bool alignedGrid = false)
    {
        ArgumentNullException.ThrowIfNull(tokens);
        if (!alignedGrid) return Along(true, top, height, tokens.SafeTop, tokens.SafeBottom, tokens.Platform.Height);

        return ForGrid(tokens, top, height, tokens.GridTopFade);
    }

    /// <summary>A vertical viewport with a fixed header's top fade and the standard bottom fade.</summary>
    public static EdgeFadeMask ForGrid(LayoutTokens tokens, double top, double height, LayoutBand topFade)
    {
        ArgumentNullException.ThrowIfNull(tokens);
        var extent = Math.Max(0, height);
        return new(true, extent, Ramp(topFade.Bottom, topFade.Top, top, extent),
            Ramp(tokens.SafeBottom, tokens.Platform.Height, top, extent));
    }

    // The two margins lie at opposite ends of the canvas, so their bands never overlap in any viewport.
    private static EdgeFadeMask Along(bool vertical, double origin, double length, double safeStart, double safeEnd, double edge)
    {
        var extent = Math.Max(0, length);
        return new(vertical, extent, Ramp(safeStart, 0, origin, extent), Ramp(safeEnd, edge, origin, extent));
    }

    // The ramp from the canvas position where the mask is opaque to the one where it is clear, in the coordinates of a viewport
    // that starts at canvas `origin` and is `extent` long; null when no part of it lies inside the viewport.
    private static EdgeRamp? Ramp(double opaque, double clear, double origin, double extent)
    {
        var o = opaque - origin;
        var c = clear - origin;
        var start = Math.Max(0, Math.Min(o, c));
        var end = Math.Min(extent, Math.Max(o, c));
        return end > start ? new EdgeRamp(o, c, start, end) : null;
    }
}
