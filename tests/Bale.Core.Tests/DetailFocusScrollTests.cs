using Bale.Core.Detail;

namespace Bale.Core.Tests;

public class DetailFocusScrollTests
{
    private const double Rest = 314.5;
    private const double SafeTop = 27;
    private const double SafeBottom = 513;

    [Theory]
    [InlineData(150)]
    [InlineData(196)]
    [InlineData(198.5)] // Fills the rest line to the safe bottom exactly.
    public void SectionsRestTheirHeadingOnTheFirstRowLine(double height)
    {
        const double top = 1000;
        var target = DetailFocusScroll.Target(top, height, Rest, SafeTop, SafeBottom, 2000);
        Assert.Equal(Rest, top - target);
    }

    [Fact]
    public void TallSectionsRestTheirBottomOnTheSafeBottom()
    {
        const double top = 1000;
        const double height = 304;
        var target = DetailFocusScroll.Target(top, height, Rest, SafeTop, SafeBottom, 2000);
        Assert.Equal(SafeBottom, top + height - target);
        Assert.True(top - target >= SafeTop);
    }

    [Theory]
    [InlineData(486)]
    [InlineData(800)]
    public void VeryTallSectionsNeverLiftTheirHeadingAboveTheTopSafeLine(double height)
    {
        const double top = 1000;
        Assert.Equal(top - SafeTop, DetailFocusScroll.Target(top, height, Rest, SafeTop, SafeBottom, 2000));
    }

    [Fact]
    public void TheLastSectionReachesTheLineWithTheBottomRoom()
    {
        const double viewport = 540;
        const double top = 1200;
        const double height = 150;
        var room = DetailFocusScroll.BottomRoom(viewport, Rest, 51);
        var maximum = top + height + room - viewport;
        var target = DetailFocusScroll.Target(top, height, Rest, SafeTop, SafeBottom, maximum);
        Assert.Equal(Rest, top - target);
        Assert.Equal(51, DetailFocusScroll.BottomRoom(viewport, 500, 51));
    }

    [Fact]
    public void UnmeasuredSectionsUseTheLineAndTargetsStayOnThePage()
    {
        Assert.Equal(1000 - Rest, DetailFocusScroll.Target(1000, 0, Rest, SafeTop, SafeBottom, 2000));
        Assert.Equal(0, DetailFocusScroll.Target(200, 150, Rest, SafeTop, SafeBottom, 2000));
        Assert.Equal(0, DetailFocusScroll.Target(1000, 150, Rest, SafeTop, SafeBottom, -10));
        Assert.Equal(2000, DetailFocusScroll.Target(3000, 150, Rest, SafeTop, SafeBottom, 2000));
    }
}
