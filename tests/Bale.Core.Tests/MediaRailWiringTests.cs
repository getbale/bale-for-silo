using System.Xml.Linq;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public sealed class MediaRailWiringTests
{
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XName RailControl = XName.Get("MediaRail", "using:Bale.Xbox.Controls");

    [Theory]
    [InlineData("BrowsePage", "SkylineBrowseRailStyle", "ItemTemplateSelector", "SkylineBrowseTileTemplates")]
    [InlineData("DetailPage", "SkylineDetailEpisodeRailStyle", "ItemTemplate", "SkylineEpisodeCardTemplate")]
    [InlineData("DetailPage", "SkylineDetailCastRailStyle", "ItemTemplate", "CastTemplate")]
    [InlineData("DetailPage", "SkylineDetailExtraRailStyle", "ItemTemplate", "TrailerTemplate")]
    [InlineData("DetailPage", "SkylineDetailRelatedRailStyle", "ItemTemplateSelector", "SkylineBrowseTileTemplates")]
    [InlineData("DetailPage", "SkylineDetailRelatedRailStyle", "ItemTemplate", "SkylineMediaCardTemplate")]
    [InlineData("SearchPage", "SkylineSearchPeopleRailStyle", "ItemTemplate", "PersonTemplate")]
    [InlineData("RequestsPage", "SkylineRequestRailStyle", "ItemTemplate", "SkylineRequestCardTemplate")]
    [InlineData("RequestDetailPage", "SkylineRequestDetailRailStyle", "ItemTemplate", "SkylineRequestCardTemplate")]
    public void CardsUseTheSharedRailWithTheCorrectTemplate(string page, string style, string property, string template)
    {
        var document = Document(page + ".xaml");
        Assert.Contains(document.Descendants(RailControl), rail =>
            (string?)rail.Attribute("ListStyle") == Resource(style) &&
            (string?)rail.Attribute(property) == Resource(template));
        Assert.Empty(document.Descendants(Ui + "ListView"));
    }

    [Fact]
    public void SharedControlDeclaresItsListAndRequestsUseTheTypedCardTemplate()
    {
        var list = Document("Controls/MediaRail.xaml").Descendants(Ui + "ListView").Single();
        Assert.Equal(Resource("SkylineCardRailStyle"), (string?)list.Attribute("Style"));
        var request = Token(Document("Themes/MediaCards.xaml"), "SkylineRequestCardTemplate");
        Assert.Equal("views:RequestCardView", (string?)request.Attribute(Xaml + "DataType"));
        var poster = request.Elements().Single();
        Assert.Equal("{x:Bind Width}", (string?)poster.Attribute("CardWidth"));
        Assert.Equal("{x:Bind Height}", (string?)poster.Attribute("CardHeight"));
    }

    [Fact]
    public void LayoutV2RowsAndGridsShareOneEdgeFade()
    {
        // ui-spec §2.3 rule 4: one fixed mask per scrolling row and grid, from the one EdgeFade service.
        // A row on the rail model fades its rail view, the others their ListView.
        Assert.Contains("EdgeFade.Attach(_view is null ? Cards : _view, vertical: false);", Source("Controls/MediaRail.xaml.cs"));
        Assert.Contains("EdgeFade.Attach(view, vertical: true);", Source("Services/MediaGrid.cs"));
        Assert.Contains("EdgeFade.Attach(Scroller, vertical: true);",
            Source("LibraryCollectionsPage.xaml.cs"));
        // The row's list sits directly in the control: no per-card or per-row peek layer is left over.
        var rail = Document("Controls/MediaRail.xaml");
        Assert.DoesNotContain(rail.Descendants(), element => (string?)element.Attribute(Xaml + "Name") is "CardPeek" or "CardViewport");
        Assert.DoesNotContain("RowEndFade", Source("Controls/MediaRail.xaml.cs"));
    }

    [Fact]
    public void HomeKeepsTheWaitingRowAndRoutesBothAttachmentPathsThroughTheSameRail()
    {
        var home = Document("BrowsePage.xaml").Descendants(RailControl).Single();
        Assert.Equal("{x:Bind MinimumHeight, Mode=OneWay}", (string?)home.Attribute("MinHeight"));
        Assert.Equal("{x:Bind RailVisibility, Mode=OneWay}", (string?)home.Attribute("CardsVisibility"));
        Assert.Equal(Resource("SkylineRowHeaderGap"), (string?)home.Attribute("HeaderGap"));
        Assert.Equal(Resource("SkylineBrowseSlotRailStyle"), (string?)home.Attribute("SlotListStyle"));
        var theme = Document("Themes/Skyline.xaml");
        Assert.Equal(HomeRowVirtualization.HeaderToRailGap.ToString(System.Globalization.CultureInfo.InvariantCulture),
            Token(theme, "SkylineRowHeaderGap").Value);
        Assert.Equal(HomeRowVirtualization.HeaderTitleLineHeight.ToString(System.Globalization.CultureInfo.InvariantCulture),
            Token(theme, "SkylineSectionHeaderLineHeight").Value);
        Assert.Equal($"0,0,0,{HomeRowVirtualization.RowBottomMargin}", Token(theme, "SkylineRowGap").Value);

        Assert.Contains("AttachRail(shelf, row);", Source("BrowsePage.xaml.cs"));
        Assert.Contains("AttachRail(shelf, row);", Source("BrowsePage.Tree.cs"));
        // Every Browse row is a rail view (phase 6): no ListView Rail is attached on Browse any more.
        Assert.Contains("if (shelf.AttachModel() is { } modelView) AttachModelRail(shelf, modelView, row);", Source("BrowsePage.xaml.cs"));
        Assert.DoesNotContain("rail.SlotLayout = row.SlotLayout;", Source("BrowsePage.xaml.cs"));
        Assert.DoesNotContain("shelf.Attach()", Source("BrowsePage.xaml.cs"));
        Assert.DoesNotContain("FinishRailSetup(", Source("BrowsePage.Tree.cs"));
        Assert.DoesNotContain("TryRestoreRailOffset(", Source("BrowsePage.Tree.cs"));
        Assert.Contains("if (_navigation is { } navigation) return navigation;", Source("Controls/MediaRail.xaml.cs"));
    }

    [Fact]
    public void MovieOrderMatchesTheVisualTreeAndNavigation()
    {
        var sections = Document("DetailPage.xaml").Descendants(Ui + "StackPanel")
            .Single(panel => (string?)panel.Attribute(Xaml + "Name") == "SupportingSections");
        Assert.Equal(["CastSection", "TrailersSection", "CollectionsSection", "SimilarSection"],
            sections.Elements(RailControl).Select(section => (string?)section.Attribute(Xaml + "Name")));
        var code = Source("DetailPage.Sections.cs");
        var trailers = code.IndexOf("stops.Add((_trailersRail,", StringComparison.Ordinal);
        var movieCollections = code.IndexOf("if (_collectionsShown && !series)", StringComparison.Ordinal);
        var similar = code.IndexOf("stops.Add((_similarRail,", StringComparison.Ordinal);
        Assert.True(trailers >= 0 && trailers < movieCollections && movieCollections < similar);
    }

    private static string Resource(string name) => $"{{StaticResource {name}}}";
    [Fact]
    public void SlotRowsUseTheRailViewOnTheRailModel()
    {
        // ui-spec §2.3 rule 7, phase 3: Home and landing slot rows always draw from the Rust rail model (no ListView switch).
        Assert.False(File.Exists(Path.Combine(AppContext.BaseDirectory, "xbox-src", "Services/RailViewMode.cs")));
        var browse = Source("BrowsePage.xaml.cs");
        // Phase 6: every Browse row, For You's v1 feed included, on its slot layout.
        Assert.Contains("shelf.UseModelView(LayoutV2.Enabled ? LayoutV2.LandingSlots(row.Row.Shape) : row.SlotLayout);", browse);
        // The stock-ListView slot machinery is gone, Rail.cs's slot hold included (phase 7).
        Assert.DoesNotContain("MeasuredItemsPanel", Source("Controls/MediaRail.xaml.cs"));
        Assert.DoesNotContain("MeasuredItemsPanel", Source("Services/Rail.cs"));
        Assert.DoesNotContain("FocusMemoryEnabled", Source("Services/Rail.cs"));
        Assert.DoesNotContain("MeasuredHomeRail", File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-xaml", "BrowsePage.xaml")));
        foreach (var file in new[] { "BrowsePage.xaml.cs", "BrowsePage.Tree.cs", "BrowsePage.FocusMemory.cs" })
        {
            var source = Source(file);
            Assert.DoesNotContain("SlotSettled(", source);
            Assert.DoesNotContain("TryRestoreSlotOffset(", source);
            Assert.DoesNotContain("ReleaseSlotHold(", source);
            Assert.DoesNotContain("PlaceStoredOffset(", source);
            Assert.DoesNotContain("ShowCardFocusAfterLayout(", source);
            Assert.DoesNotContain(".Depart()", source);
        }
        var view = Source("Controls/RailView.cs");
        // The card to focus is bound before focus moves to it, and the row moves after focus.
        var move = view[view.IndexOf("private bool Move(", StringComparison.Ordinal)..];
        var realize = move.IndexOf("Realize(from, _offset, index, keep);", StringComparison.Ordinal);
        var focus = move.IndexOf("view.Focus(state)", StringComparison.Ordinal);
        var animate = move.IndexOf("AnimateTo(_offset);", StringComparison.Ordinal);
        Assert.True(realize >= 0 && realize < focus && focus < animate);
        // Left/Right are the model's steps with the stock rail's held-key pacing; positions come from the model only.
        Assert.Contains("var result = _model.Step(step);", view);
        Assert.Contains("if (_scroll.ShouldDrop(step, wasKeyDown, now)) return false;", view);
        Assert.DoesNotContain("ActualWidth", view);
        Assert.DoesNotContain("TransformToVisual", view);
        Assert.DoesNotContain(".ChangeView(", view);
        // scroll-row parks a rail view's strip, never its model (the next step slides from the parked spot).
        Assert.Contains("return ScrollRowTarget.Model(modelRail.Title ?? modelRail.Name, view);", Source("Services/DebugServer.ScrollRow.cs"));
        var park = view[view.IndexOf("internal void DebugPark(", StringComparison.Ordinal)..];
        park = park[..park.IndexOf("\n    }\n", StringComparison.Ordinal)];
        Assert.Contains("_translate.X = -offset;", park);
        Assert.DoesNotContain("_model.", park);
        Assert.DoesNotContain("_offset =", park);
    }

    private static XElement Token(XDocument document, string key) =>
        document.Root!.Elements().Single(element => (string?)element.Attribute(Xaml + "Key") == key);
    private static XDocument Document(string path) => XDocument.Load(Path.Combine(AppContext.BaseDirectory, "xbox-xaml", path));
    private static string Source(string path) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", path));
}
