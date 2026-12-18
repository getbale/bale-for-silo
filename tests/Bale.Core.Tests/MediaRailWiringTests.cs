using System.Xml.Linq;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public sealed class MediaRailWiringTests
{
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XName RailControl = XName.Get("MediaRail", "using:Bale.Xbox.Controls");

    [Fact]
    public void SharedControlDeclaresItsList()
    {
        var list = Document("Controls/MediaRail.xaml").Descendants(Ui + "ListView").Single();
        Assert.Equal(Resource("SkylineCardRailStyle"), (string?)list.Attribute("Style"));
    }

    [Fact]
    public void LayoutV2RowsAndGridsShareOneEdgeFade()
    {
        // ui-spec §2.3 rule 4: one fixed mask per scrolling row and grid, from the one EdgeFade service.
        // A row on the rail model fades its rail view, the others their ListView.
        Assert.Contains("EdgeFade.Attach(_view is null ? Cards : _view, vertical: false);", Source("Controls/MediaRail.xaml.cs"));
        Assert.Contains("EdgeFade.Attach(view, vertical: true);", Source("Services/MediaGrid.cs"));
        Assert.Contains("EdgeFade.Attach(_view, vertical: true, topFade: _calendarRows ? null : fade);",
            Source("Services/MediaGrid.cs"));
        // The row's list sits directly in the control: no per-card or per-row peek layer is left over.
        var rail = Document("Controls/MediaRail.xaml");
        Assert.DoesNotContain(rail.Descendants(), element => (string?)element.Attribute(Xaml + "Name") is "CardPeek" or "CardViewport");
        Assert.DoesNotContain("RowEndFade", Source("Controls/MediaRail.xaml.cs"));
    }

    [Fact]
    public void MediaRailKeepsItsOwnNavigation() =>
        Assert.Contains("if (_navigation is { } navigation) return navigation;", Source("Controls/MediaRail.xaml.cs"));

    private static string Resource(string name) => $"{{StaticResource {name}}}";
    [Fact]
    public void SlotRowsUseTheRailViewOnTheRailModel()
    {
        // ui-spec §2.3 rule 7, phase 3: Home and landing slot rows always draw from the Rust rail model (no ListView switch).
        Assert.False(File.Exists(Path.Combine(AppContext.BaseDirectory, "xbox-src", "Services/RailViewMode.cs")));
        // The stock-ListView slot machinery is gone, Rail.cs's slot hold included (phase 7).
        Assert.DoesNotContain("MeasuredItemsPanel", Source("Controls/MediaRail.xaml.cs"));
        Assert.DoesNotContain("MeasuredItemsPanel", Source("Services/Rail.cs"));
        Assert.DoesNotContain("FocusMemoryEnabled", Source("Services/Rail.cs"));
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

    private static XDocument Document(string path) => XDocument.Load(Path.Combine(AppContext.BaseDirectory, "xbox-xaml", path));
    private static string Source(string path) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", path));
}
