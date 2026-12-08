using System.Xml.Linq;

namespace Bale.Core.Tests;

public class LibraryLandingWiringTests
{
    [Fact]
    public void LoadingAndSuccessfulReadsUseTheSharedBrowseStates()
    {
        var xaml = XDocument.Load(Path.Combine(AppContext.BaseDirectory, "xbox-xaml", "BrowsePage.xaml"));
        var library = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "BrowsePage.Library.cs"));
        XNamespace presentation = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
        XNamespace x = "http://schemas.microsoft.com/winfx/2006/xaml";

        var loadState = Assert.Single(xaml.Descendants(presentation + "VisualStateGroup"),
            group => (string?)group.Attribute(x + "Name") == "LoadState");
        var loading = Assert.Single(loadState.Elements(presentation + "VisualState"), state =>
            (string?)state.Attribute(x + "Name") == "LoadingState");
        Assert.Contains(loading.Descendants(presentation + "Setter"), setter =>
            (string?)setter.Attribute("Target") == "RowsScroller.Visibility" &&
            (string?)setter.Attribute("Value") == "Collapsed");
        var content = Assert.Single(loadState.Elements(presentation + "VisualState"), state => !state.HasElements);
        var browse = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "BrowsePage.xaml.cs"));

        Assert.Contains($"SetLoadState(\"{(string?)content.Attribute(x + "Name")}\");", library);
        Assert.Contains($"SetLoadState(\"{(string?)loading.Attribute(x + "Name")}\");", library);
        Assert.Contains("LoadingSkeleton.Show(LoadingTiles, state == \"LoadingState\"", browse);
    }
}
