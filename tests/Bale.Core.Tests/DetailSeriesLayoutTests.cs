using System.Globalization;
using System.Text.RegularExpressions;
using System.Xml.Linq;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>
/// The series Detail page's pinned first screen against Xbox's bottom title-safe line (docs/design-review.md item 4).
/// Arithmetic over the XAML's fixed sizes, not a UWP render check: the console screenshot confirms it.
/// </summary>
public class DetailSeriesLayoutTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XDocument Page = XDocument.Load(Path.Combine(AppContext.BaseDirectory, "DetailPage.xaml"));
    private static readonly XDocument Theme = XDocument.Load(Path.Combine(AppContext.BaseDirectory, "Skyline.xaml"));

    [Fact]
    public void CastHasBothDetailSideInsetsWhileEpisodesBleedAtTheEnd()
    {
        Assert.Equal((48d, 6d, 48d, 6d), Thickness(StyleSetter("SkylineDetailCastRailStyle", "services:RailLayout.ContentInset")));
        Assert.Equal((48d, 6d, 0d, 6d), Thickness(StyleSetter("SkylineDetailEpisodeRailStyle", "services:RailLayout.ContentInset")));
    }

    [Fact]
    public void ThePrimaryViewportStaysPinnedWhileSupportingSectionsCentre()
    {
        // TVSeriesDetailView enterPrimary and TvItemDetailScreen.kt's fixed first viewport: the hero, season tabs and
        // episodes never move the page; supporting sections rest on the first-row line (PM-Detail-Scroll).
        var code = Source("DetailPage.xaml.cs");
        Assert.Contains("_seasonsRail.Entered += () => ScrollTo(0);", code);
        Assert.Contains("_episodesRail = AttachDetailRail(EpisodeShelf, FocusMap.Episodes", code);
        Assert.Contains("PlayEpisodeAsync(episode); }, () => ScrollTo(0));", code);
        Assert.Contains("if (enter is null) AnchorSection(section);", Source("DetailPage.Memory.cs"));
        Assert.Contains("ScrollTo(DetailFocusScroll.Target(", code);
        Assert.Contains("DetailFocusScroll.Target(top, RecommendationsSection.ActualHeight", Source("RequestDetailPage.xaml.cs"));
    }

    [Fact]
    public void CompactDetailOpensOnCastThenTrailersAndPostersComeAfter()
    {
        // Owner, 2026-12-02: a leaf page's first row is cast if present, else trailers; Collections and More Like This (posters)
        // follow them, and the Details facts come last. A series page opens on its episodes (CompactHeadingLines...).
        var sections = Page.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == "SupportingSections").Elements().Select(element => (string?)element.Attribute(Xaml + "Name")).ToList();
        Assert.Equal(["CastSection", "TrailersSection", "CollectionsSection", "SimilarSection", "DetailsSection"], sections);
        // Collections joins only once it has a row: on a movie just before More Like This, after the trailers.
        Assert.Contains("var target = afterCast ? children.IndexOf(CastSection) + 1 : children.IndexOf(SimilarSection);",
            Source("DetailPage.Collections.cs"));
        Assert.Contains("var afterCast = _detail?.IsSeries == true;", Source("DetailPage.Collections.cs"));
        var gaps = Source("DetailPage.LayoutV2.cs");
        Assert.Contains("var episodesFirst = _detail?.PlaysEpisodes == true;", gaps);
        Assert.Contains("rail.MinHeight = visible && first && !episodesFirst ? tokens.PinnedRowMinimumHeight : 0;", gaps);
    }

    private static string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));

    private static XElement Resource(string key) =>
        Theme.Root!.Elements().Single(element => (string?)element.Attribute(Xaml + "Key") == key);

    private static string StyleSetter(string key, string property) => StyleSetterOrNull(key, property)
        ?? throw new InvalidOperationException($"{key} sets no {property}");

    private static string? StyleSetterOrNull(string key, string property)
    {
        var style = Resource(key);
        var setter = style.Elements(Ui + "Setter").SingleOrDefault(element => (string?)element.Attribute("Property") == property);
        if (setter is not null) return Attribute(setter, "Value");
        return style.Attribute("BasedOn") is { } basedOn ? StyleSetterOrNull(Key((string)basedOn), property) : null;
    }

    private static string Key(string reference) => Regex.Match(reference, @"^\{StaticResource (\w+)\}$").Groups[1].Value;

    private static string Attribute(XElement element, string name) => (string?)element.Attribute(name)
        ?? throw new InvalidOperationException($"{element.Name.LocalName} has no {name}");

    private static (double Left, double Top, double Right, double Bottom) Thickness(string value)
    {
        if (value.StartsWith('{')) value = Resource(Key(value)).Value;
        var parts = value.Split(',').Select(part => double.Parse(part, CultureInfo.InvariantCulture)).ToArray();
        return (parts[0], parts[1], parts[2], parts[3]);
    }

    private static (double Left, double Top, double Right, double Bottom) Thickness(XElement resource) =>
        Thickness(resource.Value);
}
