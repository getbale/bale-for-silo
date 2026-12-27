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
    // The buttons' widths and the menus' places are tested in native/bale-core/src/layout_helpers/menu_tests.rs.
    [Theory]
    [InlineData("xbox", 378, 438)]
    [InlineData("tvos", 772, 864)]
    [InlineData("roku", 759, 876)]
    public void DialogTextFitsThePaddedSafeFrame(string platform, double innerWidth, double innerHeight)
    {
        var tokens = Tokens(platform);
        Assert.Equal(innerWidth, tokens.DialogInnerWidth);
        Assert.Equal(innerHeight, tokens.DialogInnerMaxHeight);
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

    // ui-layout-overlays.py o-audio.
    [Theory]
    [InlineData("xbox", 240, 4, 8)]
    [InlineData("tvos", 480, 8, 16)]
    [InlineData("roku", 480, 7.5, 15)]
    public void MenuPanelUsesSharedTokens(string platform, double innerWidth, double headerTopInset, double padding)
    {
        var tokens = Tokens(platform);
        Assert.Equal(innerWidth, tokens.MenuPanelInnerWidth);
        Assert.Equal(headerTopInset, tokens.MenuHeaderTopInset);
        Assert.Equal(padding, tokens.MenuPanelPadding);
        Assert.Equal(1, LayoutTokens.MenuDividerLine);
        Assert.Equal(0.40, LayoutTokens.MenuScrimOpacity);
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
        Assert.Equal(twoLines, tokens.MenuDetailRowHeight);
        // The two lines (body over caption) fit the row with at least an S gap above and below (exactly, where nothing snaps).
        Assert.InRange(twoLines - tokens.Body.LineHeight - tokens.Caption.LineHeight, 2 * tokens.GapSmall, 2 * tokens.GapMedium);
        // A focused row is a pill, and a capped list's hint is half of the row it cuts.
        Assert.Equal(oneLineHalf, tokens.MenuRowRadius(oneLine));
        Assert.Equal(twoLinesHalf, tokens.MenuRowRadius(twoLines));
        Assert.Equal(oneLineHalf, tokens.MenuHint(oneLine));
        Assert.Equal(twoLinesHalf, tokens.MenuHint(twoLines));
    }

    private static LayoutTokens Tokens(string platform) => new(platform switch
    {
        "xbox" => LayoutPlatform.Xbox,
        "tvos" => LayoutPlatform.TvOs,
        "roku" => LayoutPlatform.Roku,
        _ => throw new ArgumentOutOfRangeException(nameof(platform)),
    });
}
