using Bale.Core.Native;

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
    public double Opacity(double position) => BaleCoreLayout.EdgeRampOpacity(Opaque, Clear, position);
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
    public double Opacity(double position) => BaleCoreLayout.EdgeFadeOpacity(this, position);

    /// <summary>A horizontal row viewport <paramref name="width"/> wide whose left edge sits at canvas x <paramref name="left"/>.</summary>
    public static EdgeFadeMask ForRow(LayoutTokens tokens, double left, double width) =>
        BaleCoreLayout.EdgeFadeForRow(tokens, left, width);

    /// <summary>A vertical grid viewport <paramref name="height"/> tall whose top edge sits at canvas y <paramref name="top"/>.</summary>
    public static EdgeFadeMask ForGrid(LayoutTokens tokens, double top, double height, bool alignedGrid = false) =>
        BaleCoreLayout.EdgeFadeForGrid(tokens, top, height, alignedGrid);

    /// <summary>A vertical viewport with a fixed header's top fade and the standard bottom fade.</summary>
    public static EdgeFadeMask ForGrid(LayoutTokens tokens, double top, double height, LayoutBand topFade) =>
        BaleCoreLayout.EdgeFadeForGrid(tokens, top, height, topFade);
}
