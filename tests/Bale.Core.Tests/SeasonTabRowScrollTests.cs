using Bale.Core.Detail;
using Xunit;

namespace Bale.Core.Tests;

public class SeasonTabRowScrollTests
{
    private const double Viewport = 960;
    private const double ContentLeft = 48;
    private const double ContentRightInset = 48;
    private const double Spacing = 8;

    [Fact]
    public void FitsInsideContentEdges_DoesNotScroll()
    {
        var tabs = new SeasonTabWidths[]
        {
            new(80, 150),
            new(80, 150),
            new(80, 150),
        };

        var target = SeasonTabRowScroll.Target(tabs, focusedIndex: 1, currentOffset: 0,
            Viewport, ContentLeft, ContentRightInset, Spacing);

        Assert.Equal(0, target);
    }

    [Fact]
    public void FocusedTabOverflowsRightAtExpandedWidth_ScrollsToFinalExpandedEdge()
    {
        // 8 collapsed tabs of 100 + 7 gaps of 8 = 856.
        // At index 7: left = 48 + 7 * 108 = 804; collapsed right = 904 (<= 912),
        // expanded right = 804 + 170 = 974 (> 912). Must scroll to 974 - 912 = 62.
        var tabs = Enumerable.Repeat(new SeasonTabWidths(100, 170), 10).ToArray();

        var target = SeasonTabRowScroll.Target(tabs, focusedIndex: 7, currentOffset: 0,
            Viewport, ContentLeft, ContentRightInset, Spacing);

        Assert.Equal(62, target);
    }

    [Fact]
    public void PreviousNeighbourCollapsedWidthIsUsedForFocusedPosition()
    {
        // Moving from tab 7 to tab 8: tab 7 must be counted at its collapsed width (100),
        // not its previous expanded width (170), while tab 8 uses its expanded width (180).
        // Tab 8 left = 48 + 8 * 108 = 912; expanded right = 1092; target = 1092 - 912 = 180.
        var tabs = Enumerable.Repeat(new SeasonTabWidths(100, 170), 10).ToArray();
        tabs[8] = new(100, 180);

        var target = SeasonTabRowScroll.Target(tabs, focusedIndex: 8, currentOffset: 62,
            Viewport, ContentLeft, ContentRightInset, Spacing);

        Assert.Equal(180, target);
    }

    [Fact]
    public void MovingLeftPastContentLeft_ScrollsBackToContentLeft()
    {
        var tabs = Enumerable.Repeat(new SeasonTabWidths(100, 170), 10).ToArray();
        // Tab 2 left = 48 + 2 * 108 = 264. At currentOffset 300, visibleLeft = -36 < 48.
        // Target aligns tab 2 left to ContentLeft: 264 - 48 = 216.
        var target = SeasonTabRowScroll.Target(tabs, focusedIndex: 2, currentOffset: 300,
            Viewport, ContentLeft, ContentRightInset, Spacing);

        Assert.Equal(216, target);
    }

    [Fact]
    public void MovingFromWideLastTabToNarrowerTab_ClampsToNewScrollableWidth()
    {
        var tabs = Enumerable.Repeat(new SeasonTabWidths(100, 140), 10).ToArray();
        tabs[9] = new(100, 220);
        // When tab 9 is focused: extent = 48 + 9*108 + 220 + 48 = 1288, scrollable = 328.
        // When tab 8 is focused: extent = 48 + 9*108 + 140 + 48 = 1208, scrollable = 248.
        // Tab 8 left = 48 + 8*108 = 912; at offset 328, visibleLeft = 584, visibleRight = 724 (inside [48, 912]).
        // Clamping to the new scrollable width pulls offset back to 248.
        var target = SeasonTabRowScroll.Target(tabs, focusedIndex: 8, currentOffset: 328,
            Viewport, ContentLeft, ContentRightInset, Spacing);

        Assert.Equal(248, target);
    }
}
