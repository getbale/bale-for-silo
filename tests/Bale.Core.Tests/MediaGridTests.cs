using System.Xml.Linq;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Connection;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;

namespace Bale.Core.Tests;

/// <summary>
/// Stage 4's media grid (docs/ui-structure-audit.md): the Library Collections source and styles and the grid sources'
/// empty states. Declarative guards; nothing here renders UWP.
/// </summary>
public sealed class MediaGridTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly string XamlRoot = Path.Combine(AppContext.BaseDirectory, "xbox-xaml");
    private static readonly string SrcRoot = Path.Combine(AppContext.BaseDirectory, "xbox-src");
    private static readonly XDocument Skyline = XDocument.Load(Path.Combine(XamlRoot, "Themes", "Skyline.xaml"));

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
        foreach (var style in new[] {
            "SkylineLibraryCascadeHeaderStyle", "SkylineSmallEyebrowStyle" })
            Assert.Equal("{StaticResource SkylineEyebrowStyle}", (string?)Resource(Skyline, style).Attribute("BasedOn"));
        Assert.Equal(8, LayoutTokens.Xbox.Poster.Count);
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
