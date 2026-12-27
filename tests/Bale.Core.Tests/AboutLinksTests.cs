using Bale.Core.Settings;

namespace Bale.Core.Tests;

public class AboutLinksTests
{
    [Fact]
    public void RendersTheCodeAsAnSvgSquareGrid()
    {
        var svg = AboutLinks.QrSvg("https://github.com/getbale/bale-for-silo");
        var match = System.Text.RegularExpressions.Regex.Match(svg, "viewBox=\"0 0 (\\d+) \\1\"");
        Assert.True(match.Success);
        // A version-2+ code with its quiet zone: at least 25 + 8 modules a side.
        Assert.True(int.Parse(match.Groups[1].Value) >= 33);
        Assert.Contains("h1v1h-1z", svg);
        Assert.StartsWith("<svg", svg);
    }
}
