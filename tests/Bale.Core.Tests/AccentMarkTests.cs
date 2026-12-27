using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class AccentMarkTests
{
    // Expected colors from the approved mock generator, including its 20% accent-tinted surfaces.
    [Theory]
    [InlineData("#123", 0xFF646F7Au)]
    [InlineData("#112233", 0xFF646F7Au)]
    [InlineData("#212121", 0xFF6F6F6Fu)]
    [InlineData("#001050", 0xFF667096u)]
    [InlineData("#8a0011", 0xFFAD4C58u)]
    [InlineData("#fff", 0xFFFFFFFFu)]
    [InlineData("#E3B54B", LayoutColors.Accent)]
    [InlineData(null, LayoutColors.Accent)]
    [InlineData("#12345678", LayoutColors.Accent)]
    [InlineData("#XYZ", LayoutColors.Accent)]
    [InlineData("112233", LayoutColors.Accent)]
    public void DerivesTheFirstPassingAccentMark(string? source, uint expected) =>
        Assert.Equal(expected, AccentMark.FromServerColor(source));

    // Expected colours from accent_set() in docs/ui/ui-layout-gen.py.
    [Theory]
    [InlineData("#123", 0xFF264C73u)]
    [InlineData("#212121", 0xFF737373u)]
    [InlineData("#001050", 0xFF223273u)]
    [InlineData("#8a0011", 0xFF8A2935u)]
    [InlineData("#fff", 0xFF767677u)]
    [InlineData("#000", 0xFF737373u)]
    [InlineData("#F59E0B", 0xFF926E30u)]
    [InlineData("#EF4444", 0xFFCC3D3Du)]
    [InlineData("#64748B", 0xFF64748Bu)]
    [InlineData("#10B981", 0xFF2B8568u)]
    [InlineData("#2BB3E8", 0xFF317E9Du)]
    [InlineData("#E3B54B", 0xFF896E31u)]
    [InlineData(null, 0xFF896E31u)]
    public void DerivesTheAccentBackdrop(string? source, uint expected) =>
        Assert.Equal(expected, AccentMark.BackdropFromServerColor(source));

    [Fact]
    public void AccentTextLightensDarkColorsFurtherThanTheMark()
    {
        Assert.True(AccentMark.TextFromServerColor("#000") > AccentMark.FromServerColor("#000"));
        Assert.Equal(0xFFFFFFFFu, AccentMark.TextFromServerColor("#fff"));
        Assert.Equal(AccentMark.TextFromServerColor(null), AccentMark.TextFromServerColor("invalid"));
    }

    [Fact]
    public void TheGradientCentreIsFortyPercentBackdropOverThePage() =>
        Assert.Equal(0xFF1B3A48u, AccentMark.GradientCentre(0xFF317E9Du));
}
