using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class SettingsAccentTests
{
    [Theory]
    [InlineData("#abc", "#010203", "#AABBCC")]
    [InlineData(null, "#010203", "#010203")]
    [InlineData("invalid", "#abc", "#AABBCC")]
    [InlineData(null, "invalid", "#E3B54B")]
    public void OverridePrecedesTheServerAndBaleDefault(string? profile, string? server, string result) =>
        Assert.Equal(result, SettingsAccent.Resolve(profile, server));

    // PM-Settings-6 and B.2.8: only the effective Server, preset or Custom swatch is checked.
    // PM-Settings-6 and B.2.8: the grid gives the current swatch focus and stops at each edge.
}
