using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class SettingsAccentTests
{
    [Theory]
    [InlineData("#abc", "#010203", "#AABBCC")]
    [InlineData(null, "#010203", "#010203")]
    [InlineData("invalid", "#abc", "#AABBCC")]
    [InlineData(null, "invalid", "#2BB3E8")]
    public void OverridePrecedesTheServerAndBaleDefault(string? profile, string? server, string result) =>
        Assert.Equal(result, SettingsAccent.Resolve(profile, server));

    // PM-Settings-6 and B.2.8: only the effective Server, preset or Custom swatch is checked.
    [Theory]
    [InlineData(null, 0)]
    [InlineData("#4f46e5", 1)]
    [InlineData("#14b8a6", 9)]
    public void ResolvesExactlyOneSelectedSwatch(string? value, int expected) =>
        Assert.Equal(expected, SettingsAccent.SelectedSwatch(value));

    // PM-Settings-6 and B.2.8: the grid gives the current swatch focus and stops at each edge.
    [Fact]
    public void KeepsHueAndShadeMovementIndependent()
    {
        Assert.Equal(1, SettingsAccent.CustomFocus(null));
        Assert.Equal(19, SettingsAccent.CustomFocus("#14B8A6"));
        Assert.Equal(2, SettingsAccent.MoveCustom(2, 0, 1));
        Assert.Equal(3, SettingsAccent.MoveCustom(3, 0, -1));
        Assert.Equal(22, SettingsAccent.MoveCustom(19, 1, 0));
        Assert.Equal(35, SettingsAccent.MoveCustom(35, 1, 0));
    }
}
