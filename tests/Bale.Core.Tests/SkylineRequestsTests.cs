using System.Xml.Linq;

namespace Bale.Core.Tests;

/// <summary>Declarative Requests parity guards; these do not compile or render UWP.</summary>
public class SkylineRequestsTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XDocument Theme = XDocument.Load(Path.Combine(AppContext.BaseDirectory, "Skyline.xaml"));

    [Fact]
    public void RequestTypographyAppliesTheTvFontScale()
    {
        // The MediaCard caption styles (Stage 3; D10 tvOS sizes) and the request eyebrow the shared rail header uses.
        Assert.Equal("12", Resource("SkylineCaptionTitleSize").Value);
        Assert.Equal("15", Resource("SkylineCaptionTitleLineHeight").Value);
        Assert.Equal("10", Resource("SkylineCaptionSubtitleSize").Value);
        Assert.Equal("13", Resource("SkylineCaptionSubtitleLineHeight").Value);
        Assert.Equal("Medium", Value("SkylineMediaCardTitleStyle", "FontWeight"));
        Assert.Equal("8.5", Resource("SkylineRequestEyebrowSize").Value);
        Assert.Equal("12.04", Value("SkylineRequestSecondaryStyle", "FontSize"));
        Assert.Equal("15.48", Value("SkylineRequestSecondaryStyle", "LineHeight"));
        Assert.Equal("0.45", Value("SkylineMediaCardTitleStyle", "Opacity"));
    }

    private static XElement Resource(string key) => Theme.Root!.Elements()
        .Single(element => (string?)element.Attribute(Xaml + "Key") == key);

    private static string Value(string key, string property) => (string)Resource(key).Elements(Ui + "Setter")
        .Single(setter => (string?)setter.Attribute("Property") == property).Attribute("Value")!;
}
