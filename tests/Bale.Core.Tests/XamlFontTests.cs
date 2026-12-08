using System.Text.RegularExpressions;
using System.Xml.Linq;

namespace Bale.Core.Tests;

public sealed class XamlFontTests
{
    private static readonly XNamespace Presentation = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly string XboxXamlRoot = Path.Combine(AppContext.BaseDirectory, "xbox-xaml");

    private static readonly Regex SystemFont = new(
        @"\b(?:Arial|Calibri|Cambria|Candara|Comic Sans|Consolas|Constantia|Corbel|Courier|Georgia|Helvetica|Lucida|MS Gothic|Segoe|Tahoma|Times New Roman|Trebuchet MS|Verdana|XamlAutoFontFamily)\b",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

    [Fact]
    public void XboxSourcesKeepSystemFontNamesInTheSubtitleFontMapping()
    {
        // The subtitle picker and preview use SubtitleAppearanceOptions and SubtitleTextStyle from
        // Bale.Core. Keep those viewer-selected font names there so this scan can cover all Xbox UI.
        var inputs = new[]
        {
            (Root: XboxXamlRoot, Pattern: "*.xaml"),
            (Root: Path.Combine(AppContext.BaseDirectory, "xbox-src"), Pattern: "*.cs"),
        };

        var errors = new List<string>();
        foreach (var (root, pattern) in inputs)
        {
            var files = Directory.GetFiles(root, pattern, SearchOption.AllDirectories);
            Assert.NotEmpty(files);
            foreach (var file in files.Order(StringComparer.Ordinal))
            {
                var lineNumber = 0;
                foreach (var line in File.ReadLines(file))
                {
                    lineNumber++;
                    foreach (Match match in SystemFont.Matches(line))
                        errors.Add($"{Path.GetRelativePath(root, file)}:{lineNumber} names {match.Value}.");
                }
            }
        }

        Assert.True(errors.Count == 0, string.Join(Environment.NewLine, errors));
    }

    [Fact]
    public void DefaultControlFontResolvesToBundledInter()
    {
        var app = XDocument.Load(Path.Combine(XboxXamlRoot, "App.xaml")).Root!;
        var resources = app.Element(Presentation + "Application.Resources")!
            .Element(Presentation + "ResourceDictionary")!;
        var dictionaries = resources.Element(Presentation + "ResourceDictionary.MergedDictionaries")!;
        Assert.Contains(dictionaries.Elements(Presentation + "ResourceDictionary"),
            dictionary => (string?)dictionary.Attribute("Source") == "ms-appx:///Themes/Skyline.xaml");

        var skyline = XDocument.Load(Path.Combine(XboxXamlRoot, "Themes", "Skyline.xaml")).Root!;
        var controlFont = Assert.Single(skyline.Elements(),
            entry => (string?)entry.Attribute(Xaml + "Key") == "ContentControlThemeFontFamily");
        Assert.Equal(Presentation + "StaticResource", controlFont.Name);
        var resourceKey = (string?)controlFont.Attribute("ResourceKey");
        Assert.Equal("SkylineFont", resourceKey);
        var font = Assert.Single(skyline.Elements(Presentation + "FontFamily"),
            entry => (string?)entry.Attribute(Xaml + "Key") == resourceKey);
        Assert.Equal("ms-appx:///Assets/Fonts/InterVariable.ttf#Inter Variable", font.Value.Trim());
    }
}
