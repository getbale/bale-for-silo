using System.Xml.Linq;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Connection;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;

namespace Bale.Core.Tests;

/// <summary>
/// Stage 4's media grid layout (docs/ui-structure-audit.md): MediaGridLayout over RailSlotLayout, the grid card margins,
/// and the grid sources' empty states. Declarative guards plus the real layout math; nothing here renders UWP.
/// </summary>
public sealed class MediaGridTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly string XamlRoot = Path.Combine(AppContext.BaseDirectory, "xbox-xaml");
    private static readonly string SrcRoot = Path.Combine(AppContext.BaseDirectory, "xbox-src");
    private static readonly XDocument Skyline = XDocument.Load(Path.Combine(XamlRoot, "Themes", "Skyline.xaml"));


    [Fact]
    public void PresetsKeepTheirCaptionFamiliesAndGaps()
    {
        Assert.Equal(MediaCardKind.GridPoster, MediaGridSpec.Posters.Kind);
        Assert.Equal(MediaCardKind.GridHomePoster, MediaGridSpec.Catalog.Kind);
        Assert.Equal(MediaCardKind.GridHomePoster, MediaGridSpec.SavedList.Kind);
        Assert.Equal(MediaCardKind.GridPoster, MediaGridSpec.Search.Kind);
        Assert.Equal(20, MediaGridLayout.ColumnGap);
        Assert.Equal(30, MediaGridLayout.RowGap);
    }

    [Theory]
    [InlineData(124, 186)]
    [InlineData(124, 124)]
    [InlineData(88, 132)]
    public void EveryGridCardCarriesTheSameHeadroomAndAThirtyEpxRowGap(double width, double height)
    {
        Assert.Equal(height, MediaGridLayout.CardHeight(width, height == width ? 1 : 2d / 3));
        var headroom = MediaGridLayout.Headroom(height);
        Assert.Equal(CardRailMetrics.GridTopInset, headroom);
        Assert.Equal(13, headroom);
        Assert.True(headroom >= CardRailMetrics.Headroom(height));
        Assert.Equal(17, MediaGridLayout.RowGap - headroom);
    }

    [Theory]
    [InlineData(0)]
    [InlineData(-50)]
    [InlineData(60)]
    public void UnmeasuredGridsKeepTheirColumnsAndAPositiveCard(double available)
    {
        foreach (var spec in new[] { MediaGridSpec.Posters, MediaGridSpec.Catalog, MediaGridSpec.SavedList, MediaGridSpec.Search })
        {
            var layout = MediaGridLayout.Measure(available, spec);
            Assert.Equal(spec.Frame.VisibleSlots, layout.VisibleSlots);
            Assert.True(layout.CardWidth >= 1);
        }
    }

    [Fact]
    public void CardsTakeTheirFamilysCaptionAndTheGridMargins()
    {
        var card = new MediaCard("c", "movie", "Title", null, new Uri("about:blank"), null, null, null, null, null, null, null, null, [], null, null, null);

        var poster = new CardView(card, "", 124, 186, MediaCardKind.GridPoster);
        Assert.Equal(8, poster.CaptionSpacing);
        Assert.Equal(TextAlignment.Center, poster.CaptionAlignment);
        Assert.Equal(new Thickness(0, 13, 0, 17), poster.CardMargin);
        Assert.Equal(124, poster.Image?.Width);

        // MediaCard.swift:566,663,700: Home cards keep their 11 epx gap and left captions in a grid.
        var home = new CardView(card, "", 88, 132, MediaCardKind.GridHomePoster);
        Assert.Equal(11, home.CaptionSpacing);
        Assert.Equal(TextAlignment.Left, home.CaptionAlignment);
        Assert.Equal(88, home.Image?.Width);
        Assert.Equal(new Thickness(0, 13, 0, 17), home.CardMargin);

        // A personal-state write keeps the card's row spacing.
        home.UpdateCard(card with { Title = "Renamed" });
        Assert.Equal(new Thickness(0, 13, 0, 17), home.CardMargin);

        // Rails get their envelope from RailLayout, never the grid margins.
        foreach (var kind in new[] { MediaCardKind.HomePoster, MediaCardKind.HomeLandscape, MediaCardKind.DetailPoster })
        {
            var rail = new CardView(card, "", 110, 165, kind);
            Assert.Equal(new Thickness(0), rail.CardMargin);
        }
    }

    [Fact]
    public void LibraryCollectionsUseTheSharedCatalogWithAnInterShelfLabel()
    {
        var shell = File.ReadAllText(Path.Combine(SrcRoot, "ShellPage.Library.cs"));
        Assert.Contains("new LibraryCollectionsSource(", shell);
        // GridPages.For: RustGridPage draws every grid source.
        Assert.Contains("ShowContent(GridPages.For(source), new CatalogGridEntry(source, client));", shell);
        Assert.Contains("typeof(RustGridPage)", File.ReadAllText(Path.Combine(SrcRoot, "Services", "GridPages.cs")));

        // B.2 item 2 and ui-tokens Eyebrow: one title-line label with the same face as Browse and the cascade.
        var eyebrow = Resource(Skyline, "SkylineEyebrowStyle");
        Assert.Equal("{StaticResource SkylineFont}", Setter(eyebrow, "FontFamily"));
        Assert.Equal("Normal", Setter(eyebrow, "FontWeight"));
        Assert.Equal("260", Setter(eyebrow, "CharacterSpacing"));
        Assert.Equal($"#{LayoutColors.TextQuaternary:X8}", Setter(eyebrow, "Foreground"));
        foreach (var style in new[] { "SkylineLibraryBrowseEyebrowStyle",
            "SkylineLibraryCascadeHeaderStyle", "SkylineSmallEyebrowStyle" })
            Assert.Equal("{StaticResource SkylineEyebrowStyle}", (string?)Resource(Skyline, style).Attribute("BasedOn"));
        Assert.Equal(8, LayoutTokens.Xbox.Poster.Count);
    }

    [Fact]
    public void XboxGridsUseTheSharedRailSlotRule()
    {
        var layout = File.ReadAllText(Path.Combine(SrcRoot, "Services", "MediaGridLayout.cs"));
        Assert.Contains("RailSlotLayout.Measure(", layout);
        foreach (var file in Directory.GetFiles(SrcRoot, "*.cs", SearchOption.AllDirectories))
        {
            Assert.DoesNotContain("CatalogGridLayout.Measure(", File.ReadAllText(file));
        }
    }

    [Fact]
    public void EmptyGridsShowTvosEmptyStates()
    {
        Assert.Equal(MediaGridEmptyIcon.Series, MediaGridEmptyState.Library("series").Icon);
        Assert.Equal(MediaGridEmptyIcon.Audiobooks, MediaGridEmptyState.Library("audiobook").Icon);
        Assert.Equal(MediaGridEmptyIcon.Movies, MediaGridEmptyState.Library(null).Icon);
        Assert.Equal("This library is empty", MediaGridEmptyState.Library("movie").Title);
        Assert.True(MediaGridEmptyState.LibraryNoMatches.ClearFilters);
        Assert.False(MediaGridEmptyState.NoMatches.ClearFilters);
        Assert.Equal("No titles found", MediaGridEmptyState.Filmography.Title);
        Assert.Equal("No collections yet", MediaGridEmptyState.LibraryCollections.Title);
        Assert.Equal("Row unavailable", MediaGridEmptyState.RowUnavailable.Title);
    }

    [Fact]
    public void LibrarySourcesTellAnEmptyLibraryFromHiddenTitles()
    {
        ServerAddress.TryParse("silo.example.com", out var server);
        using var client = new SiloClient(server, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"), new StubHandler());
        var library = new LibraryCatalogSource("Movies", new LibraryBrowseQuery("lib", "movie", new()), client.LibraryBrowse);
        // BrowseEmptyReason.swift:15-25: without a known-empty library the no-match copy and Clear filters show.
        Assert.Equal(MediaGridEmptyState.LibraryNoMatches, library.EmptyState);

        var collection = LibraryCatalogSource.Collection("lib", "movie",
            new LibraryCollection("c", "Collection", null, false), client.LibraryBrowse);
        Assert.Equal(MediaGridEmptyState.Collection, collection.EmptyState);
        collection.SetFilter(collection.Query.Filter.ApplyFacets(new LibraryFacetSelection().Toggle(LibraryFacet.Genre, "Drama")));
        Assert.Equal(MediaGridEmptyState.NoMatches, collection.EmptyState);
    }

    private static XElement Resource(XDocument document, string key) =>
        document.Root!.Elements().Single(element => (string?)element.Attribute(Xaml + "Key") == key);

    private static string? Setter(XElement style, string property) =>
        (string?)style.Elements(Ui + "Setter").SingleOrDefault(setter => (string?)setter.Attribute("Property") == property)?.Attribute("Value");
}
