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
            state.Descendants(presentation + "Setter").Any(setter =>
                (string?)setter.Attribute("Target") == "LoadingRing.Visibility" &&
                (string?)setter.Attribute("Value") == "Visible"));
        var content = Assert.Single(loadState.Elements(presentation + "VisualState"), state => !state.HasElements);

        Assert.Contains($"VisualStateManager.GoToState(this, \"{(string?)content.Attribute(x + "Name")}\", false);", library);
        Assert.Contains($"VisualStateManager.GoToState(this, \"{(string?)loading.Attribute(x + "Name")}\", false);", library);
    }
}
