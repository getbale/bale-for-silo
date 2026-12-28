using Bale.Xbox.Services;
using Windows.UI.Xaml;

namespace Bale.Core.Tests;

public class FocusRetryTests
{
    [Fact]
    public void ImmediateFocusNeedsNoLayout()
    {
        var page = new FrameworkElement();
        var calls = 0;
        FocusRetry.Until(page, () => ++calls == 1);

        page.Layout();
        Assert.Equal(1, calls);
    }

    [Fact]
    public void FocusMovesOnTheFirstLayoutThatCanTakeItAndOnlyOnce()
    {
        var page = new FrameworkElement();
        var ready = false;
        var calls = 0;
        FocusRetry.Until(page, () => { calls++; return ready; });

        page.Layout();
        Assert.Equal(2, calls);
        ready = true;
        page.Layout();
        page.Layout();
        Assert.Equal(3, calls);
    }

    [Fact]
    public void ExhaustedRetriesStop()
    {
        var page = new FrameworkElement();
        var calls = 0;
        FocusRetry.Until(page, () => { calls++; return false; }, attempts: 2);

        page.Layout();
        page.Layout();
        page.Layout();
        Assert.Equal(3, calls);
    }

    [Fact]
    public void UnloadingStopsRetriesInsteadOfStealingFocusFromTheNextPage()
    {
        var page = new FrameworkElement();
        var calls = 0;
        FocusRetry.Until(page, () => { calls++; return false; });

        page.Unload();
        page.Layout();
        Assert.Equal(1, calls);
    }
}
