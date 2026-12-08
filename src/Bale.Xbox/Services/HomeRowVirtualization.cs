using Bale.Core.Browse;
using Bale.Core.Layout;

namespace Bale.Xbox.Services;

/// <summary>
/// Geometry for Home's lazily built rows (docs/ui-memory.md, "Virtualized Home return"): a rebuilt Home builds the
/// rows whose rail shows on screen and its focused row first, the rows one beyond them after the return, and the rest
/// when scrolling reaches them. Placeholder heights keep the page's extent, so the focused row's top and every scroll
/// offset stay exact. No UWP/XAML types, so the estimates and plans are tested on Linux.
/// </summary>
internal static class HomeRowVirtualization
{
    /// <summary>RowsScroller's viewport: the 540 epx canvas below SkylineLandingRowsInset's 270 epx marquee band.</summary>
    internal const double DefaultViewportHeight = 270.0;

    /// <summary>SkylineRowGap: each row's bottom margin, outside its measured height.</summary>
    internal const double RowBottomMargin = 5.0;

    /// <summary>SkylineRowHeaderGap: MediaRail.HeaderGap on Browse rows.</summary>
    internal const double HeaderToRailGap = 10.0;

    /// <summary>SkylineBrowseSlotRailInset top and bottom; RailLayout keeps that net sum around the focus envelope.</summary>
    internal const double RailVerticalInset = 7.0;

    /// <summary>SkylineSectionHeaderStyle's LineHeight (BlockLineHeight), taller than the 16 epx progress icon.</summary>
    internal const double HeaderTitleLineHeight = 22.0;

    /// <summary>SkylineCaptionTitleLineHeight.</summary>
    internal const double CaptionTitleLineHeight = 15.0;

    /// <summary>SkylineCaptionLineGap. StackPanel.Spacing counts a collapsed subtitle too (AGENTS.md), so it is always there.</summary>
    internal const double CaptionLineGap = 2.0;

    /// <summary>SkylineCaptionSubtitleLineHeight.</summary>
    internal const double CaptionSubtitleLineHeight = 13.0;

    internal static RailSlotLayout SlotLayout(CardShape shape) =>
        shape == CardShape.Landscape ? RailSlotLayout.HomeLandscape : RailSlotLayout.HomePoster;

    internal static double CardWidth(CardShape shape) => SlotLayout(shape).CardWidth;

    internal static double CardHeight(MediaRow row)
    {
        if (row.Shape == CardShape.Landscape)
        {
            return RailSlotLayout.HomeLandscape.CardHeight;
        }

        // Audiobook and album covers remain square within the same horizontal slots.
        var poster = RailSlotLayout.HomePoster;
        return row.Cards.Count > 0 ? row.Cards.Max(card => poster.CardWidth / card.PosterAspectRatio) : poster.CardHeight;
    }

    /// <summary>MediaCardKind.HomePoster / HomeLandscape caption spacing (CardView.CaptionSpacing).</summary>
    internal const double PosterCaptionSpacing = 11.0;
    internal const double LandscapeCaptionSpacing = 7.0;

    /// <summary>Where the rail's resting box starts below the row's top; the header is drawn while the row waits.</summary>
    internal static double EstimateRailTop => HeaderTitleLineHeight + HeaderToRailGap;

    /// <summary>
    /// A built row's height without its bottom margin, from Skyline.xaml and MediaCards.xaml (BrowsePage's RowTemplate).
    /// Only for rows never measured: a measured height (BrowseTreeView.RowHeights) always wins.
    /// </summary>
    internal static double EstimateInnerRowHeight(MediaRow row) =>
        RestingHeight(row, CardHeight(row));

    private static double RestingHeight(MediaRow row, double art)
    {
        var captionSpacing = row.Shape == CardShape.Landscape ? LandscapeCaptionSpacing : PosterCaptionSpacing;
        var caption = CaptionTitleLineHeight + CaptionLineGap
            + (row.Cards.Any(card => !string.IsNullOrEmpty(card.Subtitle)) ? CaptionSubtitleLineHeight : 0);
        return EstimateRailTop + 2 * RailVerticalInset + art + captionSpacing + caption;
    }

    internal static HomeRowGeometry Geometry(MediaRow row, LayoutTokens? layout = null)
    {
        if (layout is null)
        {
            var art = CardHeight(row);
            return new(CardWidth(row.Shape), art, RestingHeight(row, art));
        }

        var wide = row.Shape == CardShape.Landscape;
        var slots = wide ? layout.Wide : layout.Poster;
        var height = layout.LandingRowInnerHeight(wide ? layout.Rows.Wide : layout.Rows.Poster);
        return new(slots.Width, slots.Height, height);
    }

    /// <summary>Carry a measurement across a rebuild only while the row has the geometry it was measured with.</summary>
    internal static double[] ResolveInnerRowHeights(IReadOnlyList<MediaRow> rows,
        IReadOnlyDictionary<string, HomeRowHeight>? measured, LayoutTokens? layout = null)
    {
        return rows.Select(row =>
        {
            var geometry = Geometry(row, layout: layout);
            return measured is not null && measured.TryGetValue(row.Id, out var previous) && previous.Geometry == geometry
                ? Math.Max(geometry.InnerHeight, previous.Height) : geometry.InnerHeight;
        }).ToArray();
    }

    /// <summary>From one row's top to the next one's.</summary>
    internal static double RowPitch(double innerHeight, double rowBottomMargin = RowBottomMargin) =>
        Math.Max(0, innerHeight) + rowBottomMargin;

    /// <summary>
    /// The top of row <paramref name="rowIndex"/> in the Rows stack. The compact preview (docs/design-review.md, "Detail
    /// first screen") tops the stack with the first row's lead gap (<paramref name="topPadding"/>, Rows.Padding) and
    /// spaces rows by its own SkylineRowGap (<paramref name="rowBottomMargin"/>).
    /// </summary>
    internal static double EstimateRowTop(IReadOnlyList<double> innerHeights, int rowIndex,
        double rowBottomMargin = RowBottomMargin, double topPadding = 0)
    {
        double top = topPadding;
        for (var i = 0; i < Math.Clamp(rowIndex, 0, innerHeights.Count); i++) top += RowPitch(innerHeights[i], rowBottomMargin);
        return top;
    }

    /// <summary>
    /// The page offset a rebuilt Home opens at: its focused row pinned under the marquee (PinRow), at that row's top in the
    /// rebuilt stack. Rows above it are placeholders of exactly these heights, so this is where layout puts the row even
    /// when a refresh moved it; Home was left with that row pinned, so unchanged rows give the saved offset back. The
    /// re-entry "rail" ablation keeps the saved offset as it was. In the compact preview a pinned row sits its own lead gap
    /// (<paramref name="focusedLeadGap"/>) below the viewport top, its heading on the landing line.
    /// </summary>
    internal static double ReturnVerticalOffset(IReadOnlyList<double> innerHeights, int? focusedRow, double savedOffset,
        bool keepSavedOffset = false, double rowBottomMargin = RowBottomMargin, double topPadding = 0, double focusedLeadGap = 0)
    {
        if (keepSavedOffset) return Math.Max(0, savedOffset);
        if (focusedRow is not { } row || row <= 0 || innerHeights.Count == 0) return 0;
        var top = EstimateRowTop(innerHeights, Math.Min(row, innerHeights.Count - 1), rowBottomMargin, topPadding);
        return Math.Max(0, top - focusedLeadGap);
    }

    /// <summary>
    /// The rows whose rail (art and captions) intersects the viewport. A row whose header alone peeks in at the bottom
    /// is not among them: its placeholder already draws that header.
    /// </summary>
    internal static RowRealizationWindow VisibleRails(IReadOnlyList<double> innerHeights, IReadOnlyList<double> railTops,
        double verticalOffset, double viewportHeight, double rowBottomMargin = RowBottomMargin, double topPadding = 0)
    {
        var top = Math.Max(0, verticalOffset);
        var bottom = top + (viewportHeight > 0 ? viewportHeight : DefaultViewportHeight);
        int first = -1, last = -1;
        double y = topPadding;
        for (var i = 0; i < innerHeights.Count && y < bottom; i++)
        {
            var railTop = y + (i < railTops.Count ? railTops[i] : 0);
            if (railTop < bottom && y + innerHeights[i] > top)
            {
                if (first < 0) first = i;
                last = i;
            }
            y += RowPitch(innerHeights[i], rowBottomMargin);
        }
        return first < 0 ? RowRealizationWindow.Empty : new(first, last);
    }

    /// <summary>
    /// What to build, nearest first: with <paramref name="buffer"/> 0 the visible rails and the focused row (needed now),
    /// with 1 also one row beyond both on either side (built ahead). Nearest to the focused row (else the first visible
    /// one) first, the row below before the one above.
    /// </summary>
    internal static IReadOnlyList<int> RowsToBuild(IReadOnlyList<double> innerHeights, IReadOnlyList<double> railTops,
        double verticalOffset, double viewportHeight, int? focusedRow, int buffer,
        double rowBottomMargin = RowBottomMargin, double topPadding = 0)
    {
        var count = innerHeights.Count;
        var rows = new HashSet<int>();
        void Around(int from, int to)
        {
            for (var i = Math.Max(0, from - buffer); i <= Math.Min(count - 1, to + buffer); i++) rows.Add(i);
        }

        var visible = VisibleRails(innerHeights, railTops, verticalOffset, viewportHeight, rowBottomMargin, topPadding);
        if (!visible.IsEmpty) Around(visible.Start, visible.End);
        if (focusedRow is { } focused && focused >= 0 && focused < count) Around(focused, focused);
        var anchor = focusedRow is { } f && f >= 0 && f < count ? f : visible.IsEmpty ? 0 : visible.Start;
        return rows.OrderBy(i => Math.Abs(i - anchor)).ThenBy(i => i < anchor).ToList();
    }
}

internal readonly record struct HomeRowGeometry(double CardWidth, double CardHeight, double InnerHeight);
internal readonly record struct HomeRowHeight(HomeRowGeometry Geometry, double Height);

/// <summary>An inclusive range of row indices; <see cref="Empty"/> when End &lt; Start.</summary>
internal readonly record struct RowRealizationWindow(int Start, int End)
{
    internal static readonly RowRealizationWindow Empty = new(0, -1);

    internal bool IsEmpty => End < Start;

    internal int Count => IsEmpty ? 0 : End - Start + 1;

    internal bool Contains(int index) => !IsEmpty && index >= Start && index <= End;
}
