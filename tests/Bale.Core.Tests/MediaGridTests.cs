using System.Xml.Linq;
using Bale.Core.Layout;

namespace Bale.Core.Tests;

/// <summary>Stage 4's media grid (docs/ui-structure-audit.md): a declarative guard; nothing here renders UWP.</summary>
public sealed class MediaGridTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly string XamlRoot = Path.Combine(AppContext.BaseDirectory, "xbox-xaml");
    private static readonly XDocument Skyline = XDocument.Load(Path.Combine(XamlRoot, "Themes", "Skyline.xaml"));

    [Fact]
    public void EyebrowsShareOneStyle()
    {
        // B.2 item 2 and ui-tokens Eyebrow: one title-line label with the same face as Browse and the cascade.
        var eyebrow = Resource(Skyline, "SkylineEyebrowStyle");
        Assert.Equal("{StaticResource SkylineFont}", Setter(eyebrow, "FontFamily"));
        Assert.Equal("Normal", Setter(eyebrow, "FontWeight"));
        Assert.Equal("260", Setter(eyebrow, "CharacterSpacing"));
        Assert.Equal($"#{LayoutColors.TextQuaternary:X8}", Setter(eyebrow, "Foreground"));
        foreach (var style in new[] {
            "SkylineLibraryCascadeHeaderStyle", "SkylineSmallEyebrowStyle" })
            Assert.Equal("{StaticResource SkylineEyebrowStyle}", (string?)Resource(Skyline, style).Attribute("BasedOn"));
        Assert.Equal(8, LayoutTokens.Xbox.Poster.Count);
    }

    private static XElement Resource(XDocument document, string key) =>
        document.Root!.Elements().Single(element => (string?)element.Attribute(Xaml + "Key") == key);

    private static string? Setter(XElement style, string property) =>
        (string?)style.Elements(Ui + "Setter").SingleOrDefault(setter => (string?)setter.Attribute("Property") == property)?.Attribute("Value");
}
