namespace Bale.Core.Tests;

/// <summary>Landing feeds on the shared rail model.</summary>
public class ForYouRailTests
{
    [Fact]
    public void EveryBrowseRowDrawsFromTheRailModel()
    {
        var page = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "BrowsePage.xaml.cs"));
        Assert.Contains("shelf.UseModelView(LayoutV2.LandingSlots(row.Row.Shape));", page);
    }
}
