using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class OverlayLayoutTests
{
    [Fact]
    public void DialogUsesSharedTokens()
    {
        var tokens = LayoutTokens.Xbox;
        Assert.Equal(426, tokens.DialogWidth);
        Assert.Equal(24, tokens.DialogPadding);
        Assert.Equal(16, tokens.DialogRadius);
        Assert.Equal(new LayoutText(20, 24), tokens.DialogTitle);
        Assert.Equal(0.62, LayoutTokens.DialogScrimOpacity);
        Assert.Equal(855, new LayoutTokens(LayoutPlatform.Roku).DialogWidth);
    }

    // Dialog inner width from the resolved generator tokens. The height uses the same padding
    // and keeps title, facts and buttons inside the safe area when the synopsis must scroll.
    [Theory]
    [InlineData("xbox", 378, 438, 189, 181)]
    [InlineData("tvos", 772, 864, 386, 370)]
    [InlineData("roku", 759, 876, 378, 363)]
    public void DialogTextAndButtonsFitThePaddedSafeFrame(string platform, double innerWidth, double innerHeight,
        double oneButton, double twoButtons)
    {
        var tokens = Tokens(platform);
        Assert.Equal(innerWidth, tokens.DialogInnerWidth);
        Assert.Equal(innerHeight, tokens.DialogInnerMaxHeight);
        Assert.Equal(oneButton, tokens.DialogButtonWidth(1));
        Assert.Equal(twoButtons, tokens.DialogButtonWidth(2));
    }

    [Theory]
    [InlineData(false, 12, 40)]
    [InlineData(true, 24, 78)]
    public void FloatingSurfaceShadowUsesSharedTokens(bool roku, double offset, double blur)
    {
        var tokens = roku ? new LayoutTokens(LayoutPlatform.Roku) : LayoutTokens.Xbox;
        Assert.Equal(offset, tokens.FloatingSurfaceShadowOffsetY);
        Assert.Equal(blur, tokens.FloatingSurfaceShadowBlur);
        Assert.Equal(0xFF000000u, LayoutColors.FloatingSurfaceShadow);
        Assert.Equal(0.50, LayoutColors.FloatingSurfaceShadowOpacity);
    }

    [Theory]
    [InlineData(1, 189)]
    [InlineData(2, 181)]
    [InlineData(3, 115)]
    public void ButtonsShareTheSpaceInsideTheCard(int count, double width) =>
        Assert.Equal(width, LayoutTokens.Xbox.DialogButtonWidth(count));

    [Fact]
    public void DetailMenuAnchorsToContentRightAndOpenerBottom()
    {
        var tokens = LayoutTokens.Xbox;
        var layout = OverlayMenuLayout.ForDetail(tokens, tokens.MenuPanelBottom, OneLine(tokens, 5), hasHeader: true,
            dividerHeight: tokens.GapSmall);

        Assert.Equal(650, layout.Left);
        Assert.Equal(256, layout.Width);
        Assert.Equal(40, tokens.MenuRowHeight);
        Assert.Equal(0.40, LayoutTokens.MenuScrimOpacity);
        Assert.Equal(30.5, layout.Top);
        Assert.Equal(290.5, layout.Bottom);
        Assert.Equal(208, layout.RowsHeight);
        Assert.Equal(5, layout.WholeRows);
        Assert.False(layout.IsCapped);
    }

    // ui-layout-overlays.py o-audio: four rows with details and one action after the separator.
    [Theory]
    [InlineData("xbox", 650, 70.5, 256, 220, 168, 3, 240, 4, 8)]
    [InlineData("tvos", 1316, 129, 512, 440, 336, 3, 480, 8, 16)]
    [InlineData("roku", 1305, 63, 510, 522, 423, 4, 480, 7.5, 15)]
    public void AudioMenuMatchesTheGeneratedPanel(string platform, double left, double top, double width, double height,
        double rowsHeight, int wholeRows, double innerWidth, double headerTopInset, double padding)
    {
        var tokens = Tokens(platform);
        var rows = OverlayMenuLayout.RowHeights(tokens, [true, true, true, true, false]);
        var layout = OverlayMenuLayout.ForDetail(tokens, tokens.MenuPanelBottom, rows, hasHeader: true,
            dividerHeight: tokens.GapSmall);
        Assert.Equal(new OverlayMenuLayout(left, top, width, height, rowsHeight, wholeRows, true), layout);
        Assert.Equal(innerWidth, tokens.MenuPanelInnerWidth);
        Assert.Equal(headerTopInset, tokens.MenuHeaderTopInset);
        Assert.Equal(padding, tokens.MenuPanelPadding);
        Assert.Equal(1, LayoutTokens.MenuDividerLine);
    }

    [Fact]
    public void DirectSelectorAnchorsToItsOwnOpener()
    {
        var tokens = LayoutTokens.Xbox;
        var layout = OverlayMenuLayout.ForDetail(tokens, 310, OneLine(tokens, 2), hasHeader: true);
        Assert.Equal(new OverlayMenuLayout(650, 178, 256, 132, 80, 2, false), layout);
        Assert.Equal(310, layout.Bottom);
    }

    [Theory]
    [InlineData(54, 100, 93, 163, 100)]
    [InlineData(813, 100, 93, 541, 100)]
    [InlineData(54, 470, 93, 163, 297)]
    [InlineData(54, 5, 93, 163, 27)]
    public void CardMenuUsesAvailableSideAndStaysInsideSafeHeight(double x, double y, double width, double left, double top)
    {
        var tokens = LayoutTokens.Xbox;
        var layout = OverlayMenuLayout.ForCard(tokens, x, y, width, OneLine(tokens, 5));

        Assert.Equal(left, layout.Left);
        Assert.Equal(top, layout.Top);
        Assert.Equal(216, layout.Height);
        Assert.Equal(5, layout.WholeRows);
    }

    [Fact]
    public void LongCardMenuAddsTheCountHeaderAndCapsToSafeHeight()
    {
        var tokens = LayoutTokens.Xbox;
        var layout = OverlayMenuLayout.ForCard(tokens, 813, 350, 93, OneLine(tokens, 20));

        Assert.True(layout.IsCapped);
        Assert.Equal(10, layout.WholeRows);
        Assert.Equal(420, layout.RowsHeight);
        Assert.Equal(41, layout.Top);
        Assert.Equal(tokens.SafeBottom, layout.Bottom);
    }

    [Fact]
    public void LongDetailListMovesTheWindowWithFocusAndKeepsHintsOnCutEdges()
    {
        var tokens = LayoutTokens.Xbox;
        var rows = OneLine(tokens, 14);
        var layout = OverlayMenuLayout.ForDetail(tokens, tokens.MenuPanelBottom, rows, hasHeader: true);

        Assert.True(layout.IsCapped);
        Assert.Equal(4, layout.WholeRows);
        Assert.Equal(58.5, layout.Top);
        Assert.Equal(290.5, layout.Bottom);
        Assert.Equal(180, layout.RowsHeight);
        Assert.Equal(new OverlayMenuViewport(0, 0, 180, 0, 20), layout.Viewport(tokens, rows, 0, 0));
        Assert.Equal(new OverlayMenuViewport(2, 60, 160, 20, 20), layout.Viewport(tokens, rows, 0, 4));
        Assert.Equal(new OverlayMenuViewport(3, 100, 160, 20, 20), layout.Viewport(tokens, rows, 2, 5));
        Assert.Equal(new OverlayMenuViewport(8, 300, 160, 20, 20), layout.Viewport(tokens, rows, 3, 10));
        Assert.Equal(new OverlayMenuViewport(10, 380, 180, 20, 0), layout.Viewport(tokens, rows, 8, 13));
        Assert.Equal(new OverlayMenuViewport(9, 340, 160, 20, 20), layout.Viewport(tokens, rows, 10, 9));
    }

    [Theory]
    [InlineData("xbox", 40, 48, 20, 24)]
    [InlineData("tvos", 80, 96, 40, 48)]
    [InlineData("roku", 78, 96, 39, 48)]
    public void RowsWithDetailsTakeTwoLinesAt24uAndOthersOneLineAt20u(string platform, double oneLine, double twoLines,
        double oneLineHalf, double twoLinesHalf)
    {
        var tokens = Tokens(platform);
        Assert.Equal(oneLine, tokens.MenuRowHeight);
        Assert.Equal(oneLine, tokens.MenuRowHeightFor(hasDetails: false));
        Assert.Equal(twoLines, tokens.MenuDetailRowHeight);
        Assert.Equal(twoLines, tokens.MenuRowHeightFor(hasDetails: true));
        Assert.Equal([twoLines, oneLine], OverlayMenuLayout.RowHeights(tokens, [true, false]));
        // The two lines (body over caption) fit the row with at least an S gap above and below (exactly, where nothing snaps).
        Assert.InRange(twoLines - tokens.Body.LineHeight - tokens.Caption.LineHeight, 2 * tokens.GapSmall, 2 * tokens.GapMedium);
        // A focused row is a pill, and a capped list's hint is half of the row it cuts.
        Assert.Equal(oneLineHalf, tokens.MenuRowRadius(oneLine));
        Assert.Equal(twoLinesHalf, tokens.MenuRowRadius(twoLines));
        Assert.Equal(oneLineHalf, tokens.MenuHint(oneLine));
        Assert.Equal(twoLinesHalf, tokens.MenuHint(twoLines));
    }

    // Generator numbers: docs/ui/ui-layout-overlays.py, "o-subs-long-top" and "o-subs-long-mid" (Off plus 13 tracks with details).
    [Fact]
    public void AMixedLongListCapsOnItsOpeningWindowAndHintsWithHalfOfEachRowItCuts()
    {
        var tokens = LayoutTokens.Xbox;
        var rows = OverlayMenuLayout.RowHeights(tokens, [false, .. Enumerable.Repeat(true, 13)]);
        var layout = OverlayMenuLayout.ForDetail(tokens, tokens.MenuPanelBottom, rows, hasHeader: true);

        Assert.True(layout.IsCapped);
        Assert.Equal(4, layout.WholeRows); // Off and three tracks, then half of the fourth track
        Assert.Equal(208, layout.RowsHeight);
        Assert.Equal(30.5, layout.Top);
        Assert.Equal(260, layout.Height);
        Assert.Equal(tokens.MenuPanelBottom, layout.Bottom);
        Assert.InRange(layout.Top, tokens.SafeTop, layout.Bottom);

        Assert.Equal(new OverlayMenuViewport(0, 0, 208, 0, 24), layout.Viewport(tokens, rows, 0, 0));
        Assert.Equal(new OverlayMenuViewport(5, 208, 192, 24, 24), layout.Viewport(tokens, rows, 5, 7));
        // The one-line Off row cut above leaves a 20 epx hint, a two-line track 24.
        Assert.Equal(new OverlayMenuViewport(1, 20, 188, 20, 24), layout.Viewport(tokens, rows, 1, 1));
        Assert.Equal(new OverlayMenuViewport(2, 64, 192, 24, 24), layout.Viewport(tokens, rows, 0, 4));
        // The end: the last track sits at the bottom with no hint below, and Up comes back to the top row by row.
        Assert.Equal(new OverlayMenuViewport(11, 496, 168, 24, 0), layout.Viewport(tokens, rows, 5, 13));
        Assert.Equal(new OverlayMenuViewport(10, 448, 192, 24, 24), layout.Viewport(tokens, rows, 11, 10));
        Assert.Equal(new OverlayMenuViewport(0, 0, 208, 0, 24), layout.Viewport(tokens, rows, 11, 0));
        foreach (var (first, focused) in new[] { (0, 0), (0, 4), (5, 7), (5, 13), (11, 10), (1, 1) })
        {
            var window = layout.Viewport(tokens, rows, first, focused);
            Assert.InRange(window.Height, 0, layout.RowsHeight);
            Assert.InRange(focused, window.FirstRow, rows.Length - 1);
        }
    }

    // Generator numbers: docs/ui/ui-layout-overlays.py, "o-more" (three playback rows with values, a separator, two actions).
    [Fact]
    public void DetailMoreWithValuesCapsOnceItsTwoLineRowsPassTheSafeTop()
    {
        var tokens = LayoutTokens.Xbox;
        var rows = OverlayMenuLayout.RowHeights(tokens, [true, true, true, false, false]);
        var layout = OverlayMenuLayout.ForDetail(tokens, tokens.MenuPanelBottom, rows, hasHeader: true,
            dividerHeight: tokens.GapSmall);

        Assert.True(layout.IsCapped);
        Assert.Equal(4, layout.WholeRows);
        Assert.Equal(204, layout.RowsHeight);
        Assert.Equal(34.5, layout.Top);
        Assert.Equal(new OverlayMenuViewport(0, 0, 204, 0, 20), layout.Viewport(tokens, rows, 0, 0));
        Assert.Equal(new OverlayMenuViewport(1, 24, 200, 24, 0), layout.Viewport(tokens, rows, 0, 4));

        // With two playback rows it still fits whole, separator included, as before.
        var fits = OverlayMenuLayout.ForDetail(tokens, tokens.MenuPanelBottom,
            OverlayMenuLayout.RowHeights(tokens, [true, true, false, false]), hasHeader: true, dividerHeight: tokens.GapSmall);
        Assert.False(fits.IsCapped);
        Assert.Equal(2 * 48 + 2 * 40 + tokens.GapSmall, fits.RowsHeight);
        Assert.Equal(new OverlayMenuViewport(0, 0, fits.RowsHeight, 0, 0), fits.Viewport(tokens, [48, 48, 40, 40], 0, 3));
    }

    [Fact]
    public void RokuMenuRowsAndHintsStayOnWholePixelsAt720p()
    {
        var tokens = Tokens("roku");
        var rows = OverlayMenuLayout.RowHeights(tokens, [false, .. Enumerable.Repeat(true, 13)]);
        var layout = OverlayMenuLayout.ForDetail(tokens, tokens.MenuPanelBottom, rows, hasHeader: true);
        Assert.All(new[] { layout.Top, layout.Height, layout.RowsHeight }, value => Assert.Equal(0, value % 3));
        for (var focused = 0; focused < rows.Length; focused++)
        {
            var window = layout.Viewport(tokens, rows, 0, focused);
            Assert.All(new[] { window.Offset, window.Height, window.HintAbove, window.HintBelow }, value => Assert.Equal(0, value % 3));
        }
    }

    private static double[] OneLine(LayoutTokens tokens, int count) => Enumerable.Repeat(tokens.MenuRowHeight, count).ToArray();

    private static LayoutTokens Tokens(string platform) => new(platform switch
    {
        "xbox" => LayoutPlatform.Xbox,
        "tvos" => LayoutPlatform.TvOs,
        "roku" => LayoutPlatform.Roku,
        _ => throw new ArgumentOutOfRangeException(nameof(platform)),
    });
}
