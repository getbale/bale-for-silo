using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class CardRailMetricsTests
{
    [Theory]
    [InlineData(88, 132, RailFocusVisual.Card, 10, 11)]
    [InlineData(180, 100, RailFocusVisual.Card, 12, 10)]
    [InlineData(100, 100, RailFocusVisual.Card, 10, 10)]
    [InlineData(130, 195, RailFocusVisual.Card, 11, 13)]
    [InlineData(138, 207, RailFocusVisual.Card, 11, 13)]
    [InlineData(180, 101, RailFocusVisual.Episode, 6, 4)]
    [InlineData(235, 180, RailFocusVisual.Trailer, 1, 1)]
    [InlineData(88, 88, RailFocusVisual.Card, 10, 10)]
    [InlineData(276, 414, RailFocusVisual.Card, 15, 18)]
    public void EveryCardShapeHasEnoughRoomForItsExistingFocusVisual(double width, double height,
        RailFocusVisual visual, double horizontal, double vertical)
    {
        var (padding, margin) = CardRailMetrics.Layout(width, height, new RailInsets(0, 0, 0, 0), visual);

        Assert.Equal(new RailInsets(horizontal, vertical, horizontal, vertical), padding);
        Assert.Equal(new RailInsets(0, -vertical, 0, -vertical), margin);
    }

    [Fact]
    public void RelatedPostersGainHeadroomWithoutMovingTheHeaderArtOrNextSection()
    {
        var inset = new RailInsets(50, 0, 50, 24);
        var (padding, margin) = CardRailMetrics.Layout(130, 195, inset);

        Assert.Equal(new RailInsets(50, 13, 50, 24), padding);
        Assert.Equal(new RailInsets(0, -13, 0, 0), margin);
        Assert.Equal(inset.Top, margin.Top + padding.Top);
        Assert.Equal(inset.Bottom, padding.Bottom + margin.Bottom);
    }

    [Theory]
    [InlineData(88, 132, RailFocusVisual.Card)]
    [InlineData(88, 88, RailFocusVisual.Card)]
    [InlineData(180, 101.25, RailFocusVisual.Card)]
    public void HomeKeepsItsRestingRowHeightButAddsSpaceInsideBothViewportEdges(double width, double height, RailFocusVisual visual)
    {
        // TvSkylineSectionFeed.kt's 44/40 safe areas and 7dp card padding, not page-local headroom.
        var inset = new RailInsets(44, 7, 40, 7);
        var (padding, margin) = CardRailMetrics.Layout(width, height, inset, visual);

        Assert.Equal(44, padding.Left);
        Assert.Equal(40, padding.Right);
        Assert.Equal(inset.Top, padding.Top + margin.Top);
        Assert.Equal(inset.Bottom, padding.Bottom + margin.Bottom);
        // TvMediaRow.kt's 12dp header gap and the feed's 14dp next-row gap survive the focus envelope.
        Assert.Equal(12 + 7, 12 + padding.Top + margin.Top);
        Assert.Equal(7 + 14, padding.Bottom + margin.Bottom + 14);
        Assert.True(padding.Right >= CardRailMetrics.Headroom(width, visual));
        Assert.Equal(0, margin.Right); // Negative right margins would lose the last card to the page clip.
    }

    [Fact]
    public void ExistingLargerInsetsAreNotReduced()
    {
        var inset = new RailInsets(50, 12, 50, 12);
        var (padding, margin) = CardRailMetrics.Layout(100, 100, inset);

        Assert.Equal(inset, padding);
        Assert.Equal(new RailInsets(0, 0, 0, 0), margin);
    }

    [Theory]
    [InlineData(132)]
    [InlineData(195)]
    [InlineData(207)]
    [InlineData(400)]
    public void HeadroomContainsTheScaledGlowNotJustTheUnscaledRing(double height)
    {
        var focusedTop = height * (CardRailMetrics.ArtScale - 1) / 2
            + CardRailMetrics.GlowOutset * CardRailMetrics.ArtScale;
        var headroom = CardRailMetrics.Headroom(height);

        Assert.True(headroom >= focusedTop + CardRailMetrics.SafetyMargin);
        Assert.True(headroom < focusedTop + CardRailMetrics.SafetyMargin + 1);
    }

    [Theory]
    [InlineData(132, 1.05f, 11, 0)]
    [InlineData(101.25, 1.05f, 7, 0)]
    [InlineData(195, 1.05f, 8, 0.875)]
    [InlineData(198, 1.05f, 8, 0.95)]
    [InlineData(165, 1.05f, 8, 0.125)]
    [InlineData(132, 1.0f, 7, 0)]
    public void FocusedCaptionDropsOnlyWhenScaledArtworkEntersClearance(double height, float scale, double spacing, double expected)
    {
        Assert.Equal(expected, CardRailMetrics.CaptionFocusDrop(height, scale, spacing), precision: 3);
    }
}
