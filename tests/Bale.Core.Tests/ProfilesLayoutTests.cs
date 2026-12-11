using Bale.Core.Layout;

namespace Bale.Core.Tests;

/// <summary>The Xbox numbers ui-layout-profiles.py draws with (ui-pages.md B.2 item 10).</summary>
public sealed class ProfilesLayoutTests
{
    private static readonly ProfilesLayout Layout = ProfilesLayout.Xbox;
    private static readonly LayoutTokens Tokens = LayoutTokens.Xbox;

    [Fact]
    public void WhosWatchingIsCentredBetweenTheBarAndTheButtons()
    {
        Assert.Equal(126, Layout.PickerTop, 3);
        Assert.Equal(226, Layout.PickerTop + Layout.PickerTilesTop, 3);
        Assert.Equal(112, Layout.PictureSize);
        Assert.Equal(136, Layout.TileWidth);
        Assert.Equal(354, Layout.PickerTop + Layout.PickerTilesTop + Layout.PictureSize + Tokens.GapMedium, 3);
        Assert.Equal(11, Layout.LockSize);
        Assert.Equal(5, Layout.LockGap);
        Assert.Equal(30, Layout.BadgeSize);
        // Six tiles fit the content span.
        Assert.True(ProfilesLayout.PickerColumns * Layout.TileWidth - Tokens.GapLarge <= Tokens.ContentWidth);
    }

    [Fact]
    public void TheEditorsColumnIsAsTallAsItsCardAndClearsTheDescription()
    {
        Assert.Equal(SignInLayout.Xbox.CardHeight, Layout.EditorColumnHeight);
        Assert.Equal(140, Layout.EditorPictureSize);
        Assert.Equal(478, Layout.DescriptionWidth, 3);
        var bottom = (Tokens.TopBarBottom + Tokens.SafeBottom + Layout.EditorColumnHeight) / 2;
        Assert.True(bottom <= Tokens.SafeBottom - 2 * Tokens.Caption.LineHeight);
    }

    [Fact]
    public void ThePictureGridEndsOnTheSafeBottom()
    {
        Assert.Equal(123, Layout.PicturePillsTop, 3);
        Assert.Equal(171, Layout.PictureGridTop, 3);
        Assert.Equal(124.75, Layout.PictureGridPitch, 3);
        Assert.Equal(Tokens.SafeBottom, Layout.PictureGridTop + 2 * Layout.PictureGridPitch + Layout.GridPictureSize, 3);
        Assert.Equal(689, Layout.PictureGridRight, 3);
        Assert.Equal(705, Layout.PreviewLeft, 3);
        Assert.Equal(160, Layout.PreviewSize);
        Assert.Equal(24, Layout.PictureCheckSize);
    }

    [Fact]
    public void ChangeAccountUsesTheSettingsColumns()
    {
        Assert.Equal(131, Layout.AccountsTop, 3);
        Assert.Equal(291, Layout.AccountsLeft, 3);
        Assert.Equal(615, Tokens.ContentRight - Layout.AccountsLeft, 3);
        Assert.Equal(52, Layout.AccountRowHeight, 3);
        Assert.Equal(12, Layout.AccountRowPaddingLeft);
        Assert.Equal(20, Layout.AccountRowPaddingRight);
        Assert.Equal(12, Layout.AccountRowGap);
    }

    [Fact]
    public void ThePinPanelFitsTheSafeArea()
    {
        Assert.Equal(240, Layout.PinPanelWidth);
        Assert.Equal(12, Layout.PinKeyGap);
        Assert.Equal(56, Layout.PinPictureSize);
        Assert.Equal(14, Layout.PinDotGap);
        Assert.Equal(1.5, Layout.PinDotStroke);
    }
}
