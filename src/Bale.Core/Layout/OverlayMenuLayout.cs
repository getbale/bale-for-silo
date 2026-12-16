using Bale.Core.Native;

namespace Bale.Core.Layout;

/// <summary>
/// Menu position and row capacity in canvas coordinates (UI spec §B.3). Rows are 24u in two lines when they have details and
/// 20u in one line otherwise (<see cref="LayoutTokens.MenuRowHeightFor"/>), so a list mixes heights. A list too tall for its
/// space is capped: it shows whole rows plus, at each end that can still scroll, a hint that is half of the row it cuts.
/// </summary>
public readonly record struct OverlayMenuLayout(
    double Left, double Top, double Width, double Height, double RowsHeight, int WholeRows, bool IsCapped)
{
    public double Bottom => Top + Height;

    /// <summary>The height of each row: two lines when it has details, else one (<paramref name="hasDetails"/> per row).</summary>
    public static double[] RowHeights(LayoutTokens tokens, IEnumerable<bool> hasDetails)
    {
        ArgumentNullException.ThrowIfNull(tokens);
        return hasDetails.Select(tokens.MenuRowHeightFor).ToArray();
    }

    public static OverlayMenuLayout ForDetail(LayoutTokens tokens, double openerBottom, IReadOnlyList<double> rowHeights,
        bool hasHeader, double dividerHeight = 0) =>
        BaleCoreLayout.OverlayForDetail(tokens, openerBottom, rowHeights, hasHeader, dividerHeight);

    /// <summary>
    /// A menu hanging below a header pill (§B.3 item 3): one fit over the band from one S under the pill to the safe
    /// bottom decides both the panel's height and its rows' window. The header counts when there is a title or the list
    /// is capped (its count).
    /// </summary>
    public static OverlayMenuLayout ForCalendarFilter(LayoutTokens tokens, double openerBottom,
        IReadOnlyList<double> rowHeights, bool hasHeader = false) =>
        BaleCoreLayout.OverlayForCalendarFilter(tokens, openerBottom, rowHeights, hasHeader);

    public static OverlayMenuLayout ForCard(LayoutTokens tokens, double cardLeft, double cardTop, double cardWidth,
        IReadOnlyList<double> rowHeights) =>
        BaleCoreLayout.OverlayForCard(tokens, cardLeft, cardTop, cardWidth, rowHeights);

    /// <summary>
    /// The rows that show while <paramref name="focusedRow"/> has focus, moving row by row from the window that started at
    /// <paramref name="previousFirst"/>: whole rows between hints that are half of each row cut. A window shorter than
    /// <see cref="RowsHeight"/> (rows of mixed heights) is centred in it.
    /// </summary>
    public OverlayMenuViewport Viewport(LayoutTokens tokens, IReadOnlyList<double> rowHeights, int previousFirst, int focusedRow) =>
        BaleCoreLayout.OverlayViewport(IsCapped, RowsHeight, tokens, rowHeights, previousFirst, focusedRow);
}

/// <summary>A capped list's window: its first whole row, scroll offset, height and the hint heights at each end (0 = none).</summary>
public readonly record struct OverlayMenuViewport(int FirstRow, double Offset, double Height, double HintAbove, double HintBelow)
{
    public bool ShowAbove => HintAbove > 0;
    public bool ShowBelow => HintBelow > 0;
}
