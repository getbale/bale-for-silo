using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class HomeSectionsLayoutTests
{
    private static readonly HomeSectionsLayout Layout = HomeSectionsLayout.Xbox;

    [Fact]
    public void XboxSizesMatchTheRenders()
    {
        Assert.Equal(162.5, Layout.ListTop);
        Assert.Equal(481, Layout.ListBottom);
        Assert.Equal(240, Layout.OptionsWidth);
        Assert.Equal(852, Layout.Tokens.ContentWidth);
    }

    [Theory]
    [InlineData(0)]
    [InlineData(300)]
    [InlineData(1000)]
    public void TheOptionsStayBesideTheirRowInsideTheList(double rowTop)
    {
        var panel = Layout.Panel(rowTop, Layout.OptionsWidth, [40, 40, 40]);
        Assert.Equal((Layout.Tokens.ContentRight, Layout.OptionsWidth), (panel.Left + panel.Width, panel.Width));
        Assert.InRange(panel.Top, Layout.ListTop, Layout.ListBottom - panel.Height);
        if (rowTop == 300) Assert.Equal(300, panel.Top);
    }
}
