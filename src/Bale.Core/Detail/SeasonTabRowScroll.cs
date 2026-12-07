namespace Bale.Core.Detail;

/// <summary>Final collapsed and expanded widths of one layout-v2 season tab.</summary>
public readonly record struct SeasonTabWidths(double Collapsed, double Expanded);

/// <summary>Computes the final scroll offset for the layout-v2 season tab row from resting and expanded tab widths.</summary>
public static class SeasonTabRowScroll
{
    public static double Target(
        IReadOnlyList<SeasonTabWidths> tabs,
        int focusedIndex,
        double currentOffset,
        double viewportWidth,
        double contentLeft,
        double contentRightInset,
        double spacing)
    {
        if (tabs.Count == 0 || focusedIndex < 0 || focusedIndex >= tabs.Count)
            return Math.Max(0, currentOffset);

        double x = contentLeft;
        double focusedLeft = contentLeft;
        double focusedRight = contentLeft;
        for (int i = 0; i < tabs.Count; i++)
        {
            if (i > 0) x += spacing;
            var width = i == focusedIndex ? tabs[i].Expanded : tabs[i].Collapsed;
            if (i == focusedIndex)
            {
                focusedLeft = x;
                focusedRight = x + width;
            }
            x += width;
        }

        double extentWidth = x + contentRightInset;
        double scrollableWidth = Math.Max(0, extentWidth - viewportWidth);
        double end = viewportWidth - contentRightInset;
        double visibleLeft = focusedLeft - currentOffset;
        double visibleRight = focusedRight - currentOffset;
        double delta = visibleLeft < contentLeft ? visibleLeft - contentLeft
            : Math.Max(0, visibleRight - end);
        return Math.Clamp(currentOffset + delta, 0, scrollableWidth);
    }
}
