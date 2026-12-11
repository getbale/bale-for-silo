using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class SignInLayoutTests
{
    private static readonly SignInLayout Layout = SignInLayout.Xbox;

    [Fact]
    public void ColumnAndCardFollowThePosterSlots()
    {
        Assert.Equal(418, Layout.ColumnWidth, 3);
        Assert.Equal(309.5, Layout.CardWidth, 3);
        Assert.Equal(LayoutTokens.Xbox.ContentRight, Layout.CardLeft + Layout.CardWidth, 3);
        Assert.Equal(LayoutTokens.Xbox.Poster.LeftPositions[5], Layout.CardLeft, 3);
    }

    [Fact]
    public void SizesMatchTheSpecOnXbox()
    {
        Assert.Equal(348, Layout.CardHeight);
        Assert.Equal(156, Layout.QrSize);
        Assert.Equal(14, Layout.QrPadding);
        Assert.Equal(12, Layout.QrRadius);
        Assert.Equal(3, Layout.CodeTracking);
        Assert.Equal(14, Layout.IconSize);
        Assert.Equal(Layout.ColumnWidth, Layout.PasswordWidth + LayoutTokens.Xbox.GapSmall + LayoutTokens.Xbox.ButtonHeight);
    }
}
