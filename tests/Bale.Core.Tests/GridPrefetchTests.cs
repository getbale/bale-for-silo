using Bale.Core.Browse;
using Xunit;

namespace Bale.Core.Tests;

public class GridPrefetchTests
{
    [Fact]
    public void RestingFocusRequestsWithinMinimumRows()
    {
        var prefetch = new GridPrefetch();
        // 100 cards, 8 columns: rows 0..12. Minimum depth 4 rows → row 8 asks, row 7 does not.
        Assert.False(prefetch.ShouldRequest(7 * 8, -1, 100, 8, 100, hasMore: true, loading: false));
        Assert.True(prefetch.ShouldRequest(8 * 8, -1, 100, 8, 100, hasMore: true, loading: false));
    }

    [Fact]
    public void LastVisibleCountsWhenAheadOfFocus()
    {
        var prefetch = new GridPrefetch();
        Assert.True(prefetch.ShouldRequest(0, 9 * 8, 100, 8, 100, hasMore: true, loading: false));
    }

    [Fact]
    public void NeverRequestsTwiceOrPastTheEnd()
    {
        var prefetch = new GridPrefetch();
        Assert.False(prefetch.ShouldRequest(99, 99, 100, 8, 100, hasMore: true, loading: true));
        Assert.False(prefetch.ShouldRequest(99, 99, 100, 8, 100, hasMore: false, loading: false));
        Assert.False(prefetch.ShouldRequest(-1, -1, 100, 8, 100, hasMore: true, loading: false));
    }

    [Fact]
    public void FastDownRunDeepensPrefetch()
    {
        var prefetch = new GridPrefetch();
        long now = 0;
        for (var row = 0; row < 6; row++, now += 160) prefetch.Focus(row, now);
        // ~6.25 rows/s × 1.5 s → 10 rows.
        Assert.Equal(10, prefetch.DepthRows(100, 8));
        Assert.True(prefetch.ShouldRequest(2 * 8, -1, 100, 8, 100, hasMore: true, loading: false));
    }

    [Fact]
    public void DepthIsCappedAtOnePage()
    {
        var prefetch = new GridPrefetch();
        long now = 0;
        for (var row = 0; row < 10; row++, now += 50) prefetch.Focus(row, now);
        Assert.Equal(5, prefetch.DepthRows(40, 8));
        Assert.Equal(13, prefetch.DepthRows(100, 8));
    }

    [Fact]
    public void PauseOrUpResetsSpeed()
    {
        var prefetch = new GridPrefetch();
        prefetch.Focus(0, 0);
        prefetch.Focus(1, 100);
        Assert.True(prefetch.RowsPerSecond > 0);
        prefetch.Focus(2, 2000);
        Assert.Equal(0, prefetch.RowsPerSecond);
        prefetch.Focus(3, 2100);
        prefetch.Focus(2, 2200);
        Assert.Equal(0, prefetch.RowsPerSecond);
        Assert.Equal(GridPrefetch.MinimumRows, prefetch.DepthRows(100, 8));
    }

    [Theory]
    [InlineData(95, 100, false)]
    [InlineData(96, 100, true)]
    [InlineData(91, 100, false)]
    [InlineData(-1, 100, false)]
    public void LoadingMarkOnlyAtLoadedEnd(int focus, int count, bool expected) =>
        Assert.Equal(expected, GridPrefetch.FocusAtLoadedEnd(focus, count, 8));
}
