using Bale.Core.Settings;

namespace Bale.Core.Tests;

public class AboutLinksTests
{
    [Fact]
    public void PointAtTheOfficialRepository()
    {
        Assert.Equal("https://github.com/getbale/bale-for-silo/blob/main/PRIVACY.md", AboutLinks.PrivacyPolicyUrl);
        Assert.Equal("https://github.com/getbale/bale-for-silo", AboutLinks.SourceUrl);
    }

    [Fact]
    public void RendersTheQrCodeAsAPng()
    {
        var png = AboutLinks.QrPng(AboutLinks.SourceUrl);
        Assert.Equal(new byte[] { 137, 80, 78, 71, 13, 10, 26, 10 }, png[..8]);
        Assert.True(png.Length > 100);
    }

    [Fact]
    public void RendersTheSameCodeAsAnSvgSquareGrid()
    {
        var svg = AboutLinks.QrSvg(AboutLinks.SourceUrl);
        var match = System.Text.RegularExpressions.Regex.Match(svg, "viewBox=\"0 0 (\\d+) \\1\"");
        Assert.True(match.Success);
        // A version-2+ code with its quiet zone: at least 25 + 8 modules a side.
        Assert.True(int.Parse(match.Groups[1].Value) >= 33);
        Assert.Contains("h1v1h-1z", svg);
        Assert.StartsWith("<svg", svg);
    }
}
