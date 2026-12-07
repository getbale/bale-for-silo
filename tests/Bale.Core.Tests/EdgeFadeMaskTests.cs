using Bale.Core.Layout;

namespace Bale.Core.Tests;

/// <summary>The edge fade (ui-spec §2.3 rule 4, §2.2 "Edge fade") for every platform the spec derives.</summary>
public sealed class EdgeFadeMaskTests
{
    public static TheoryData<string> Platforms => new() { "xbox", "tvos", "roku" };

    // docs/ui/ui-layout-gen.py prints these as "edge_fade": [opaque, clear] in canvas units per platform.
    [Fact]
    public void AlignedGridFadesFromTheHeaderToTheFirstArtLine()
    {
        var tokens = LayoutTokens.Xbox;
        Assert.Equal(new LayoutBand(138.5, 162.5), tokens.GridTopFade);
        var mask = EdgeFadeMask.ForGrid(tokens, 138.5, 401.5, alignedGrid: true);

        Assert.Equal(new EdgeRamp(24, 0, 0, 24), mask.Start);
        Assert.Equal(0, mask.Opacity(0));
        Assert.Equal(0.5, mask.Opacity(12));
        Assert.Equal(1, mask.Opacity(24));
        Assert.Equal(new EdgeRamp(374.5, 401.5, 374.5, 401.5), mask.End);
    }

    [Fact]
    public void InfoBoxFadeKeepsTheBackBarClearAndTheRestingLogoOpaque()
    {
        var tokens = LayoutTokens.Xbox;
        var band = tokens.InfoBoxTopFade;
        var mask = EdgeFadeMask.ForGrid(tokens, 0, tokens.Platform.Height, band);

        Assert.Equal(tokens.TopBarBottom, band.Top);
        Assert.Equal(tokens.InfoBox.Logo.Top, band.Bottom);
        Assert.Equal(tokens.GapMedium, band.Height);
        Assert.Equal(0, mask.Opacity(tokens.SafeTop));
        Assert.Equal(0, mask.Opacity(band.Top));
        Assert.Equal(0.5, mask.Opacity(band.Top + band.Height / 2));
        Assert.Equal(1, mask.Opacity(band.Bottom));
        Assert.Equal(EdgeFadeMask.ForGrid(tokens, 0, tokens.Platform.Height).End, mask.End);
    }

    [Theory]
    [InlineData("xbox", 48, 912, 960, 27, 513, 540)]
    [InlineData("tvos", 80, 1840, 1920, 60, 1020, 1080)]
    [InlineData("roku", 96, 1824, 1920, 54, 1026, 1080)]
    public void MasksMatchTheGenerator(string platform, double side, double right, double width, double top, double bottom,
        double height)
    {
        var tokens = Tokens(platform);
        var row = EdgeFadeMask.ForRow(tokens, 0, width);
        Assert.False(row.Vertical);
        Assert.Equal(new EdgeRamp(side, 0, 0, side), row.Start);
        Assert.Equal(new EdgeRamp(right, width, right, width), row.End);
        Assert.Equal(side, row.OpaqueStart);
        Assert.Equal(right, row.OpaqueEnd);

        var grid = EdgeFadeMask.ForGrid(tokens, 0, height);
        Assert.True(grid.Vertical);
        Assert.Equal(new EdgeRamp(top, 0, 0, top), grid.Start);
        Assert.Equal(new EdgeRamp(bottom, height, bottom, height), grid.End);
        Assert.Equal(top, grid.OpaqueStart);
        Assert.Equal(bottom, grid.OpaqueEnd);
    }

    [Theory]
    [MemberData(nameof(Platforms))]
    public void EveryEdgeIsTheSameLinearRampFromItsSafeLineToTheScreenEdge(string platform)
    {
        var tokens = Tokens(platform);
        var width = tokens.Platform.Width;
        var height = tokens.Platform.Height;
        var row = EdgeFadeMask.ForRow(tokens, 0, width);
        var grid = EdgeFadeMask.ForGrid(tokens, 0, height);
        foreach (var (mask, safeStart, safeEnd, edge) in new[]
        {
            (row, tokens.SafeLeft, tokens.SafeRight, width), (grid, tokens.SafeTop, tokens.SafeBottom, height),
        })
        {
            var margin = safeStart;
            Assert.Equal(edge - safeEnd, margin);
            Assert.Equal(0, mask.Opacity(0));
            Assert.Equal(0.25, mask.Opacity(margin / 4), 9);
            Assert.Equal(0.5, mask.Opacity(margin / 2), 9);
            Assert.Equal(1, mask.Opacity(safeStart));
            Assert.Equal(1, mask.Opacity(edge / 2));
            Assert.Equal(1, mask.Opacity(safeEnd));
            Assert.Equal(0.25, mask.Opacity(edge - margin / 4), 9);
            Assert.Equal(0.5, mask.Opacity(edge - margin / 2), 9);
            Assert.Equal(0, mask.Opacity(edge));
        }
    }

    [Theory]
    [MemberData(nameof(Platforms))]
    public void FocusRingsThatEndOnTheSafeLinesAreNeverDimmed(string platform)
    {
        var tokens = Tokens(platform);
        var row = EdgeFadeMask.ForRow(tokens, 0, tokens.Platform.Width);
        foreach (var cards in new[] { tokens.Poster, tokens.Wide, tokens.Cast, tokens.CalendarWide })
        {
            var ringStart = cards.LeftPositions[0] - tokens.FocusReach;
            var ringEnd = cards.LeftPositions[^1] + cards.Width + tokens.FocusReach;
            Assert.InRange(ringStart, row.OpaqueStart, row.OpaqueEnd);
            Assert.InRange(ringEnd, row.OpaqueStart, row.OpaqueEnd);
            for (var x = ringStart; x <= ringEnd; x += tokens.Platform.Step) Assert.Equal(1, row.Opacity(x));
        }
    }

    [Theory]
    [MemberData(nameof(Platforms))]
    public void ACardScrolledPastTheLeftEdgeFadesLikeTheNextCardOnTheRight(string platform)
    {
        var tokens = Tokens(platform);
        var row = EdgeFadeMask.ForRow(tokens, 0, tokens.Platform.Width);
        // Rule 6: an odd leftover step goes on the trailing side, so the two sides may differ by one step.
        var tolerance = tokens.Platform.Step / tokens.SafeLeft + 1e-9;
        foreach (var cards in new[] { tokens.Poster, tokens.Wide, tokens.Cast, tokens.CalendarWide })
        {
            // Scrolled whole pitches: the card before the first slot and the one after the last sit in mirrored slots.
            var previousRight = cards.LeftPositions[0] - cards.Pitch + cards.Width;
            var nextLeft = cards.LeftPositions[^1] + cards.Pitch;
            Assert.InRange(row.Opacity(previousRight), 0.01, 0.99);
            for (var inset = 0.0; inset <= cards.Width; inset += tokens.Platform.Step)
            {
                Assert.InRange(row.Opacity(previousRight - inset) - row.Opacity(nextLeft + inset), -tolerance, tolerance);
            }
        }
    }

    [Theory]
    [MemberData(nameof(Platforms))]
    public void TheMaskHasNoStepAnywhere(string platform)
    {
        var tokens = Tokens(platform);
        var step = tokens.Platform.Step / 4;
        // The steepest slope is one ramp across the shorter (top and bottom) margin: anything faster would show as a line.
        var steepest = step / Math.Min(tokens.SafeTop, tokens.SafeLeft) + 1e-9;
        var row = EdgeFadeMask.ForRow(tokens, 0, tokens.Platform.Width);
        for (var x = 0.0; x + step <= tokens.Platform.Width; x += step)
            Assert.InRange(Math.Abs(row.Opacity(x + step) - row.Opacity(x)), 0, steepest);
        var grid = EdgeFadeMask.ForGrid(tokens, 0, tokens.Platform.Height);
        for (var y = 0.0; y + step <= tokens.Platform.Height; y += step)
            Assert.InRange(Math.Abs(grid.Opacity(y + step) - grid.Opacity(y)), 0, steepest);
    }

    [Theory]
    [MemberData(nameof(Platforms))]
    public void AGridUnderAFixedHeaderKeepsTheSameRampsAndHasNoTopBand(string platform)
    {
        var tokens = Tokens(platform);
        // No special case: the top ramp stays on the safe top line, above this viewport, so its top is a plain edge.
        var top = tokens.TopBarBottom + tokens.GapLarge + tokens.PageTitle.LineHeight;
        var height = tokens.Platform.Height - top;
        var grid = EdgeFadeMask.ForGrid(tokens, top, height);
        Assert.Null(grid.Start);
        Assert.Equal(0, grid.OpaqueStart);
        Assert.Equal(new EdgeRamp(tokens.SafeBottom - top, height, tokens.SafeBottom - top, height), grid.End);
        for (var y = 0.0; y <= tokens.SafeBottom - top; y += tokens.Platform.Step) Assert.Equal(1, grid.Opacity(y));

        // The safe top line itself leaves no margin above the viewport either.
        Assert.Null(EdgeFadeMask.ForGrid(tokens, tokens.SafeTop, 300).Start);
    }

    [Fact]
    public void ViewportsThatMissTheMarginsHaveNoBandsAndOnesThatCutThemKeepTheirRamp()
    {
        var tokens = LayoutTokens.Xbox;
        var inside = EdgeFadeMask.ForRow(tokens, tokens.ContentLeft, tokens.ContentWidth);
        Assert.Null(inside.Start);
        Assert.Null(inside.End);
        Assert.Equal(0, inside.OpaqueStart);
        Assert.Equal(tokens.ContentWidth, inside.OpaqueEnd);
        Assert.Null(EdgeFadeMask.ForGrid(tokens, 100, 300).End);

        // A grid starting 10 epx below the screen top cuts the 27 epx margin: the ramp keeps its slope, clear above the viewport.
        var cut = EdgeFadeMask.ForGrid(tokens, 10, 530);
        Assert.Equal(new EdgeRamp(17, -10, 0, 17), cut.Start);
        Assert.Equal(10 / 27.0, cut.Opacity(0), 9);
        Assert.Equal(new EdgeRamp(503, 530, 503, 530), cut.End);

        // A row hanging past the left screen edge.
        var wide = EdgeFadeMask.ForRow(tokens, -100, 1060);
        Assert.Equal(new EdgeRamp(148, 100, 100, 148), wide.Start);
        Assert.Equal(new EdgeRamp(1012, 1060, 1012, 1060), wide.End);
    }

    [Fact]
    public void BandsNeverOverlapSoNoContentIsDrawnTwice()
    {
        var tokens = LayoutTokens.Xbox;
        for (var origin = -100.0; origin <= 600; origin += 12.5)
        {
            for (var length = 0.0; length <= 1100; length += 25)
            {
                foreach (var mask in new[] { EdgeFadeMask.ForRow(tokens, origin, length), EdgeFadeMask.ForGrid(tokens, origin, length) })
                {
                    Assert.InRange(mask.OpaqueStart, 0, mask.OpaqueEnd);
                    Assert.InRange(mask.OpaqueEnd, mask.OpaqueStart, mask.Extent);
                }
            }
        }
    }

    [Fact]
    public void RokuMaskStopsAreWholePixelsAt720p()
    {
        var tokens = new LayoutTokens(LayoutPlatform.Roku);
        foreach (var mask in new[]
        {
            EdgeFadeMask.ForRow(tokens, 0, tokens.Platform.Width), EdgeFadeMask.ForGrid(tokens, 0, tokens.Platform.Height),
        })
        {
            foreach (var ramp in new[] { mask.Start!.Value, mask.End!.Value })
            {
                Assert.All(new[] { ramp.Opaque, ramp.Clear, ramp.BandStart, ramp.BandEnd }, value => Assert.Equal(0, value % 3));
            }
        }
    }

    private static LayoutTokens Tokens(string platform) => new(platform switch
    {
        "xbox" => LayoutPlatform.Xbox,
        "tvos" => LayoutPlatform.TvOs,
        "roku" => LayoutPlatform.Roku,
        _ => throw new ArgumentOutOfRangeException(nameof(platform)),
    });
}
