using System.Buffers.Binary;
using System.Text;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Layout;

namespace Bale.Core.Tests;

public sealed class LayoutTokensTests
{
    // Expected values from docs/ui/ui-layout-gen.py with the settled defaults.
    [Fact]
    public void XboxMatchesGenerator()
    {
        var layout = new LayoutTokens(LayoutPlatform.Xbox);

        AssertFrame(layout, 2, 54, 906, 314.5, new(198.5, 173, 181, 168),
            new(new(72.5, 138.5), new(154.5, 170.5), new(178.5, 210.5), new(218.5, 234.5),
                new(250.5, 290.5), 426));
        AssertSlots(layout.Poster, 92.5, 138.5, [54, 162.5, 271, 379.5, 488, 596.5, 705, 813.5]);
        AssertSlots(layout.Wide, 201, 113, [54, 271, 488, 705]);
        AssertSlots(layout.Cast, 92.5, 92, [54, 162.5, 271, 379.5, 488, 596.5, 705, 813.5]);
        AssertSlots(layout.CalendarWide, 157.5, 88.5, [54, 227.5, 401, 574.5, 748]);

        Assert.Equal(new LayoutText(10, 16), layout.Caption);
        Assert.Equal(new LayoutText(12, 16), layout.Body);
        Assert.Equal(new LayoutText(16, 20), layout.Heading);
        Assert.Equal(new LayoutText(24, 28), layout.PageTitle);
        Assert.Equal(new LayoutText(20, 24), layout.DialogTitle);
        Assert.Equal(256, layout.MenuPanelWidth);
        Assert.Equal(650, layout.MenuPanelLeft);
        Assert.Equal(290.5, layout.MenuPanelBottom);
        Assert.Equal(12, layout.ButtonIconSize);
        Assert.Equal(new BackdropLayout(378.5, 267, 480, 693, 218.5, 314.5), layout.Backdrop);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void XboxLandingStartsTheNextRowAtTheCanvasEdge(bool wide)
    {
        var layout = LayoutTokens.Xbox;
        var restingHeight = wide ? layout.Rows.Wide : layout.Rows.Poster;
        double innerHeight = layout.LandingRowInnerHeight(restingHeight);
        Assert.Equal(540, layout.FirstRowLine + innerHeight + layout.GapMedium);
        Assert.Equal(innerHeight, layout.LandingRowInnerHeight(0)); // A deferred row keeps the same pitch.
        Assert.Equal(innerHeight + 1, layout.LandingRowInnerHeight(innerHeight + 1));
    }

    [Theory]
    [InlineData("cast", 168)]
    [InlineData("trailers", 173)]
    [InlineData("poster fallback", 198.5)]
    [InlineData("series episodes", 181)]
    public void XboxDetailStartsTheNextSectionAtTheCanvasEdge(string firstRow, double restingHeight)
    {
        var layout = LayoutTokens.Xbox;
        var rows = layout.Rows;
        Assert.Equal(restingHeight, firstRow switch
        {
            "cast" => rows.Cast,
            "trailers" => rows.Wide,
            "poster fallback" => rows.Poster,
            "series episodes" => layout.TabHeight + layout.SeasonRailGap + layout.EpisodeRailHeight,
            _ => throw new ArgumentOutOfRangeException(nameof(firstRow)),
        });

        // The first rail (or the series episode band) is pinned to the rest of the first screen, so its minimum height
        // places the next section; these rows are shorter than that minimum in all four cases.
        var firstSectionTop = layout.InfoBox.Buttons.Bottom + layout.DetailLeadGap;
        var firstSectionHeight = Math.Max(restingHeight, layout.PinnedRowMinimumHeight);
        var nextSectionTop = firstSectionTop + firstSectionHeight + layout.GapMedium;
        Assert.Equal(314.5, firstSectionTop);
        Assert.Equal(layout.PinnedRowMinimumHeight, firstSectionHeight);
        Assert.Equal(540, nextSectionTop);
    }

    [Fact]
    public void TvOsMatchesGenerator()
    {
        var layout = new LayoutTokens(LayoutPlatform.TvOs);

        AssertFrame(layout, 4, 92, 1828, 617, new(403, 350, 366, 340),
            new(new(149, 265), new(297, 329), new(345, 409), new(425, 457), new(489, 569), 868));
        AssertSlots(layout.Poster, 189, 283, [92, 313, 534, 755, 976, 1197, 1418, 1639]);
        AssertSlots(layout.Wide, 410, 230, [92, 534, 976, 1418]);
        AssertSlots(layout.Cast, 189, 188, [92, 313, 534, 755, 976, 1197, 1418, 1639]);
        AssertSlots(layout.CalendarWide, 321, 180, [93, 446, 799, 1152, 1505]);
    }

    [Fact]
    public void RokuMatchesGenerator()
    {
        var layout = new LayoutTokens(LayoutPlatform.Roku);

        AssertFrame(layout, 4, 105, 1815, 633, new(393, 339, 354, 327),
            new(new(141, 297), new(327, 357), new(372, 432), new(447, 477), new(507, 585), 855));
        AssertSlots(layout.Poster, 186, 279, [111, 327, 543, 759, 975, 1191, 1407, 1623]);
        AssertSlots(layout.Wide, 405, 225, [105, 540, 975, 1410]);
        AssertSlots(layout.Cast, 186, 183, [111, 327, 543, 759, 975, 1191, 1407, 1623]);
        AssertSlots(layout.CalendarWide, 318, 177, [105, 453, 801, 1149, 1497]);
    }

    // G1 and the empty message from docs/ui/ui-layout-pages.py.
    [Theory]
    [InlineData("xbox", 110.5, 138.5, 162.5, 350.5, 25.5, 538.5, 248, 480, 270)]
    [InlineData("tvos", 209, 265, 313, 689, 45, 1065, 496, 960, 540)]
    [InlineData("roku", 243, 297, 345, 702, 33, 1059, 498, 960, 540)]
    public void GridAndEmptyStateMatchGenerator(string platform, double headerTop, double headerBottom,
        double rowOne, double rowTwo, double gap, double rowThree, double messageTop, double centreX, double centreY)
    {
        var tokens = new LayoutTokens(platform switch
        {
            "xbox" => LayoutPlatform.Xbox,
            "tvos" => LayoutPlatform.TvOs,
            _ => LayoutPlatform.Roku,
        });

        Assert.Equal(new LayoutBand(headerTop, headerBottom), tokens.GridTitleLine);
        Assert.Equal(rowOne, tokens.GridFirstArtTop);
        Assert.Equal(rowTwo, tokens.GridSecondArtTop);
        Assert.Equal(gap, tokens.GridRowGap);
        Assert.Equal(rowThree, rowTwo + tokens.GridRowPitch);
        Assert.InRange(rowThree, tokens.SafeBottom, tokens.Platform.Height);
        Assert.Equal(messageTop, tokens.EmptyCentreY - tokens.EmptyMessageHeight / 2);
        Assert.Equal(centreX, tokens.EmptyCentreX);
        Assert.Equal(centreY, tokens.EmptyCentreY);
    }

    [Theory]
    [InlineData("xbox", 267, 693, 378.5)]
    [InlineData("tvos", 526, 1394, 745)]
    [InlineData("roku", 531, 1389, 753)]
    public void BackdropStartsAtTheFirstScrimStopAndReachesTheScreenEdge(
        string platform, double left, double width, double height)
    {
        var layout = new LayoutTokens(platform switch
        {
            "xbox" => LayoutPlatform.Xbox,
            "tvos" => LayoutPlatform.TvOs,
            "roku" => LayoutPlatform.Roku,
            _ => throw new ArgumentOutOfRangeException(nameof(platform)),
        });
        Assert.Equal(left, layout.BackdropLeft);
        Assert.Equal(width, layout.BackdropWidth);
        Assert.Equal(height, layout.Backdrop.Height);
        Assert.Equal(layout.Backdrop.OpaqueThroughX, layout.BackdropLeft);
        Assert.Equal(layout.Platform.Width, layout.BackdropLeft + layout.BackdropWidth);
    }

    [Fact]
    public void RokuGeometryScalesToWholePixelsAt720p()
    {
        var t = new LayoutTokens(LayoutPlatform.Roku);
        double[] positionsAndSizes =
        [
            t.SafeLeft, t.SafeRight, t.SafeTop, t.SafeBottom, t.ContentLeft, t.ContentRight,
            t.TopBarBottom, t.FirstRowLine, t.MenuPanelLeft, t.MenuPanelBottom,
            t.GapSmall, t.GapMedium, t.GapLarge, t.ButtonHeight, t.TabHeight, t.TopBarHeight, t.LogoSlotMaxHeight,
            t.MenuPanelWidth, t.FocusLine, t.FocusOffset, t.FocusReach,
            t.CardRadius, t.PosterRadius, t.DialogRadius, t.PanelRadius, t.PillRadius, t.ButtonRadius,
            t.RingRadius, t.PosterRingRadius, t.InfoBox.SynopsisWidth,
            t.BackdropLeft, t.BackdropWidth, t.Backdrop.Height, t.Backdrop.OpaqueThroughX, t.Backdrop.MiddleScrimX, t.Backdrop.ClearFromX,
            t.Backdrop.ClearThroughY, t.Backdrop.RowScrimY,
        ];
        Assert.All(positionsAndSizes, AssertRokuStep);
        foreach (LayoutText text in new[] { t.Caption, t.Body, t.Heading, t.PageTitle, t.DialogTitle })
        {
            AssertRokuStep(text.Size);
            AssertRokuStep(text.LineHeight);
        }

        foreach (LayoutBand band in new[] { t.InfoBox.Logo, t.InfoBox.Metadata, t.InfoBox.Synopsis, t.InfoBox.Details, t.InfoBox.Buttons })
        {
            AssertRokuStep(band.Top);
            AssertRokuStep(band.Bottom);
        }

        foreach (CardSlots slots in new[] { t.Poster, t.Wide, t.Cast, t.CalendarWide })
        {
            Assert.All(slots.LeftPositions, AssertRokuStep);
            Assert.All(new[] { slots.MinimumWidth, slots.Width, slots.Height, slots.Pitch, slots.ArtworkWidth,
                slots.ArtworkLeftOffset }, AssertRokuStep);
            double leftSpace = slots.LeftPositions[0] - t.ContentLeft;
            double rightSpace = t.ContentRight - (slots.LeftPositions[^1] + slots.Width);
            Assert.InRange(rightSpace - leftSpace, 0, t.Platform.Step);
        }
    }

    [Fact]
    public void AndroidTvSuppliesSameCanvasInputsAsXbox()
    {
        Assert.Equal(LayoutPlatform.Xbox, LayoutPlatform.AndroidTv);
    }

    [Fact]
    public void XboxSlotScrollAndFocusUseTheRenderGrid()
    {
        var tokens = LayoutTokens.Xbox;
        foreach (var cards in new[] { tokens.Poster, tokens.Wide, tokens.Cast })
        {
            var rail = RailSlotLayout.FromTokens(tokens, cards);
            Assert.Equal(cards.Pitch, rail.Pitch);
            Assert.Equal(54, rail.FrameStart);
            Assert.Equal(906, rail.FrameEnd);
            Assert.Equal(48, rail.FocusedStart(1, tokens.FocusReach));
            Assert.Equal(912, rail.FocusedEnd(1, tokens.FocusReach));
            // The hint card is just the next card in its slot, past the right safe line.
            Assert.InRange(rail.FrameStart + rail.VisibleSlots * rail.Pitch, tokens.SafeRight, tokens.Platform.Width);
            var count = rail.VisibleSlots + 3;
            Assert.Equal(rail.Pitch, rail.ScrollOffset(rail.VisibleSlots, count, 0));
            Assert.Equal(3 * rail.Pitch, rail.ScrollOffset(count - 1, count, 0));
            Assert.Equal(rail.MaxOffset(count), rail.ExtentWidth(count) - tokens.Platform.Width);
        }
    }

    [Fact]
    public void XboxPageSpacingReachesTheSameInfoAndFirstRowBands()
    {
        var tokens = LayoutTokens.Xbox;
        Assert.Equal(40, tokens.ButtonHeight);
        Assert.Equal(24, tokens.DetailLeadGap);
        Assert.Equal(tokens.GapLarge, tokens.DetailLeadGap);
        Assert.Equal(314.5, tokens.InfoBox.Buttons.Top + tokens.ButtonHeight + tokens.DetailLeadGap);
        Assert.Equal(350.5, tokens.FirstRowLine + tokens.HeadingRailTop + tokens.FocusReach);
        Assert.Equal(358.5, tokens.FirstRowLine + tokens.TabHeight + tokens.SeasonRailGap + tokens.FocusReach);
        Assert.Equal(tokens.Rows.Episodes, tokens.TabHeight + tokens.SeasonRailGap + tokens.EpisodeRailHeight);
        Assert.Equal(340.5, tokens.LogoMaxWidth);
    }

    [Fact]
    public void InterConstantsMatchTheBundledFontTables()
    {
        var font = ReadInterTables(Path.Combine(AppContext.BaseDirectory, "InterVariable.ttf"));
        Assert.Equal(LayoutTokens.InterUnitsPerEm, font.UnitsPerEm);
        Assert.Equal(LayoutTokens.InterCapHeightUnits, font.CapHeight); // OS/2 sCapHeight: 0.728 em
        Assert.Equal(LayoutTokens.InterXHeightUnits, font.XHeight); // OS/2 sxHeight: 0.546 em
        // hhea, typo and win agree, so the label box is the same whichever table the text system reads.
        Assert.Equal(LayoutTokens.InterAscentUnits, font.HheaAscender);
        Assert.Equal(-LayoutTokens.InterDescentUnits, font.HheaDescender);
        Assert.Equal(LayoutTokens.InterAscentUnits, font.TypoAscender);
        Assert.Equal(-LayoutTokens.InterDescentUnits, font.TypoDescender);
        Assert.Equal(LayoutTokens.InterAscentUnits, font.WinAscender);
        Assert.Equal(LayoutTokens.InterDescentUnits, font.WinDescender);
    }

    [Fact]
    public void JakartaConstantsMatchTheBundledBadgeFont()
    {
        var font = ReadInterTables(Path.Combine(AppContext.BaseDirectory, "PlusJakartaSans.ttf"));
        Assert.Equal(CardOverlayMetrics.JakartaUnitsPerEm, font.UnitsPerEm);
        Assert.Equal(CardOverlayMetrics.JakartaCapHeightUnits, font.CapHeight);
        Assert.Equal(CardOverlayMetrics.JakartaAscentUnits, font.HheaAscender);
        Assert.Equal(-CardOverlayMetrics.JakartaDescentUnits, font.HheaDescender);
        Assert.Equal(CardOverlayMetrics.JakartaAscentUnits, font.TypoAscender);
        Assert.Equal(-CardOverlayMetrics.JakartaDescentUnits, font.TypoDescender);
    }

    [Theory]
    [InlineData(5)]
    [InlineData(10)]
    public void BadgeCapsAreCentredInTheirTextBox(double fontSize)
    {
        var m = new CardOverlayMetrics(1, fontSize, 0, 0, 0, 0, 0, 0, 0, 600, 25, true, false, false);
        const double em = 1.0 / CardOverlayMetrics.JakartaUnitsPerEm;
        double lineBox = (CardOverlayMetrics.JakartaAscentUnits + CardOverlayMetrics.JakartaDescentUnits) * em * fontSize;
        // The margins shrink the line box to exactly the FontSize-tall text box ...
        Assert.Equal(fontSize, lineBox + m.TextMarginTop + m.TextMarginBottom, 9);
        // ... and put the capitals' middle on its middle.
        double baseline = m.TextMarginTop + CardOverlayMetrics.JakartaAscentUnits * em * fontSize;
        double capsMiddle = baseline - CardOverlayMetrics.JakartaCapHeightUnits * em * fontSize / 2;
        Assert.Equal(fontSize / 2, capsMiddle, 9);
    }

    [Fact]
    public void TwelveEpxInterLabelOpticalCentreIsLiftedToTheButtonCentreLine()
    {
        var layout = LayoutTokens.Xbox;
        Assert.Equal(12, layout.Body.Size);
        Assert.Equal(3.8203125, layout.LabelOpticalCentreAboveBaseline); // (1490 + 1118) / 4 / 2048 em at 12 epx
        Assert.Equal(0.544921875, layout.LabelBoxLift); // (1984 - 494) / 2 / 2048 - (1490 + 1118) / 4 / 2048, at 12 epx
        Assert.Equal(1, layout.ButtonLabelMarginBottom); // twice the lift is 1.09 epx, snapped down to the 0.5 step
    }

    [Fact]
    public void LabelBoxPlacementPutsTheOpticalCentreOnTheButtonCentreLine()
    {
        var layout = LayoutTokens.Xbox;
        const double emSize = 1.0 / LayoutTokens.InterUnitsPerEm;
        double ascent = LayoutTokens.InterAscentUnits * emSize * 12;
        double descent = LayoutTokens.InterDescentUnits * emSize * 12;
        double centre = layout.ButtonHeight / 2;
        double opticalAboveBaseline = layout.LabelOpticalCentreAboveBaseline;

        // The exact lift: a centred box with twice the lift as its bottom margin has its optical centre on the centre line.
        Assert.Equal(centre, OpticalCentreY(centre, 2 * layout.LabelBoxLift, ascent, descent, opticalAboveBaseline), 9);
        // The snapped margin the code uses lands 0.045 epx below the centre line, within half a step.
        double snapped = OpticalCentreY(centre, layout.ButtonLabelMarginBottom, ascent, descent, opticalAboveBaseline);
        Assert.InRange(snapped - centre, 0, layout.Platform.Step / 2);
    }

    // Y of the optical centre for a label whose normal line box (ascent + descent) is centred on the given centre line with
    // a bottom margin: a centred margin box puts the box marginBottom / 2 above the centre, and the baseline is one ascent
    // below the box top.
    private static double OpticalCentreY(double centre, double marginBottom, double ascent, double descent, double opticalAboveBaseline)
    {
        double top = centre - (ascent + descent + marginBottom) / 2;
        return top + ascent - opticalAboveBaseline;
    }

    private sealed record InterTables(int UnitsPerEm, int CapHeight, int XHeight, int HheaAscender, int HheaDescender,
        int TypoAscender, int TypoDescender, int WinAscender, int WinDescender);

    // Reads the sfnt table directory and the few head, hhea and OS/2 fields the layout constants come from (big-endian).
    private static InterTables ReadInterTables(string path)
    {
        var data = File.ReadAllBytes(path);
        var tables = new Dictionary<string, int>();
        var count = BinaryPrimitives.ReadUInt16BigEndian(data.AsSpan(4));
        for (var i = 0; i < count; i++)
        {
            var record = data.AsSpan(12 + 16 * i, 16);
            tables[Encoding.ASCII.GetString(record[..4])] = BinaryPrimitives.ReadInt32BigEndian(record[8..]);
        }

        var head = tables["head"];
        var hhea = tables["hhea"];
        var os2 = tables["OS/2"];
        Assert.True(BinaryPrimitives.ReadUInt16BigEndian(data.AsSpan(os2)) >= 2); // sxHeight and sCapHeight start at version 2
        return new InterTables(
            BinaryPrimitives.ReadUInt16BigEndian(data.AsSpan(head + 18)),
            BinaryPrimitives.ReadInt16BigEndian(data.AsSpan(os2 + 88)),
            BinaryPrimitives.ReadInt16BigEndian(data.AsSpan(os2 + 86)),
            BinaryPrimitives.ReadInt16BigEndian(data.AsSpan(hhea + 4)),
            BinaryPrimitives.ReadInt16BigEndian(data.AsSpan(hhea + 6)),
            BinaryPrimitives.ReadInt16BigEndian(data.AsSpan(os2 + 68)),
            BinaryPrimitives.ReadInt16BigEndian(data.AsSpan(os2 + 70)),
            BinaryPrimitives.ReadUInt16BigEndian(data.AsSpan(os2 + 74)),
            BinaryPrimitives.ReadUInt16BigEndian(data.AsSpan(os2 + 76)));
    }

    private static void AssertFrame(LayoutTokens layout, double unit, double left, double right, double line,
        FirstRowHeights rows, InfoBoxLayout infoBox)
    {
        Assert.Equal(unit, layout.Unit);
        Assert.Equal(left, layout.ContentLeft);
        Assert.Equal(right, layout.ContentRight);
        Assert.Equal(line, layout.FirstRowLine);
        Assert.Equal(rows, layout.Rows);
        Assert.Equal(infoBox, layout.InfoBox);
    }

    private static void AssertSlots(CardSlots slots, double width, double height, double[] positions)
    {
        Assert.Equal(positions.Length, slots.Count);
        Assert.Equal(width, slots.Width);
        Assert.Equal(height, slots.Height);
        Assert.Equal(positions, slots.LeftPositions);
    }

    private static void AssertRokuStep(double value) => Assert.Equal(0, value % 3);

    [Theory]
    [InlineData("xbox")]
    [InlineData("tvos")]
    [InlineData("roku")]
    public void TabPillIsACapsuleWithACentredLabel(string platform)
    {
        var t = new LayoutTokens(platform switch
        {
            "xbox" => LayoutPlatform.Xbox,
            "tvos" => LayoutPlatform.TvOs,
            _ => LayoutPlatform.Roku,
        });
        Assert.Equal(t.TabHeight, 2 * t.TabRadius);
        Assert.Equal(t.TopBarHeight, t.TabHeight);
        Assert.Equal(t.Snap(2 * t.LabelBoxLift), t.ButtonLabelMarginBottom);
        Assert.InRange(t.ButtonLabelMarginBottom, 0, t.TabHeight / 2);
    }
}
