using Bale.Core.Layout;
using Xunit;

namespace Bale.Core.Tests;

public sealed class VerticalListFadeTests
{
    [Theory]
    [InlineData(0, 320, false, true)]
    [InlineData(160, 320, true, true)]
    [InlineData(320, 320, true, false)]
    [InlineData(0, 0, false, false)]
    [InlineData(160, 0, false, false)]
    public void FadesOnlyWhereRowsExtendPastTheViewport(double offset, double scrollableHeight, bool top, bool bottom)
    {
        var tokens = LayoutTokens.Xbox;
        var fade = VerticalListFade.Measure(tokens.ButtonHeight + tokens.GapSmall, 336, offset, scrollableHeight);
        Assert.Equal(new VerticalListFade(36, top, bottom), fade);
    }

    [Fact]
    public void ShortViewportsKeepTheirGradientStopsOrdered()
    {
        var fade = VerticalListFade.Measure(48, 40, 50, 100);
        Assert.Equal(20, fade.Depth);
    }

    [Theory]
    [InlineData(0, 2, 54, 0)]
    [InlineData(16, 50, 102, 14)]
    [InlineData(80, 222, 274, 110)]
    [InlineData(320, 446, 498, 320)]
    [InlineData(313, 446, 498, 320)]
    [InlineData(160, 215, 267, 160)]
    public void FocusScrollKeepsTheWholeRingInTheOpaqueArea(double preferred, double ringTop, double ringBottom, double expected)
    {
        const double viewport = 200;
        const double scrollableHeight = 320;
        var fade = VerticalListFade.Measure(48, viewport, preferred, scrollableHeight);
        var offset = fade.FocusOffset(preferred, ringTop, ringBottom, viewport, scrollableHeight);
        var settled = VerticalListFade.Measure(48, viewport, offset, scrollableHeight);

        Assert.Equal(expected, offset);
        Assert.True(ringTop - offset >= (settled.Top ? settled.Depth : 0));
        Assert.True(offset + viewport - ringBottom >= (settled.Bottom ? settled.Depth : 0));
    }
}
