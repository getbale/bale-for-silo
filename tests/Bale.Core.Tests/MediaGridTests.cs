using System.Globalization;
using System.Text.RegularExpressions;
using System.Xml.Linq;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;

namespace Bale.Core.Tests;

/// <summary>
/// Stage 4's shared MediaGrid (docs/ui-structure-audit.md): one grid definition (Themes/MediaCards.xaml), one layout
/// (MediaGridLayout over RailSlotLayout) and one helper (Services/MediaGrid) behind every media grid page. Declarative
/// guards over the XAML and code plus the real layout math; nothing here renders UWP.
/// </summary>
public sealed class MediaGridTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static readonly string XamlRoot = Path.Combine(AppContext.BaseDirectory, "xbox-xaml");
    private static readonly string SrcRoot = Path.Combine(AppContext.BaseDirectory, "xbox-src");
    private static readonly XDocument Skyline = XDocument.Load(Path.Combine(XamlRoot, "Themes", "Skyline.xaml"));
    private static readonly XDocument Cards = XDocument.Load(Path.Combine(XamlRoot, "Themes", "MediaCards.xaml"));

    // Each page's grid and its padding token, with the preset it attaches.
    public static TheoryData<string, string, string, string> GridPages => new()
    {
        { "CatalogGridPage", "Cards", "SkylineCatalogPagePadding", "Posters" },
        { "PersonPage", "Works", "SkylinePersonPagePadding", "Posters" },
        { "SearchPage", "Results", "SkylineSearchResultsPadding", "Search" },
    };

    [Theory]
    [InlineData("SkylineLibraryBrowseGridPadding", "Posters", 6, 144, 124, 186)]
    [InlineData("SkylinePersonPagePadding", "Posters", 6, 144, 124, 186)]
    [InlineData("SkylineLibraryCollectionsInset", "Posters", 6, 144, 124, 186)]
    [InlineData("SkylineCatalogPagePadding", "Catalog", 8, 108, 88, 132)]
    [InlineData("SkylinePersonalGridPadding", "Catalog", 8, 108, 88, 132)]
    [InlineData("SkylinePersonalInlineGridPadding", "SavedList", 8, 108, 88, 132)]
    [InlineData("SkylinePersonalGridPadding", "SavedList", 8, 108, 88, 132)]
    [InlineData("SkylineSearchResultsPadding", "Search", 6, 144, 124, 186)]
    public void EveryGridSharesTheRailFrameAndFitsItsFocus(string paddingKey, string preset,
        int columns, double pitch, double width, double height)
    {
        var padding = Thickness(paddingKey);
        var layout = MediaGridLayout.Measure(960 - padding.Left - padding.Right, Spec(preset));

        Assert.Equal(58, padding.Left);
        Assert.Equal(38, padding.Right);
        Assert.Equal(columns, layout.VisibleSlots);
        Assert.Equal(pitch, layout.Pitch);
        Assert.Equal(width, layout.CardWidth);
        Assert.Equal(height, layout.CardHeight);
        Assert.Equal(20, layout.Gap);
        Assert.Equal(10, layout.MinBreathing);
        Assert.Equal(902, padding.Left + columns * layout.Pitch - layout.Gap);
        Assert.Equal(960 - padding.Right, padding.Left + columns * layout.Pitch);
        Assert.Equal(58, layout.FrameStart);
        Assert.Equal(902, layout.FrameEnd);
        Assert.True(layout.FitsWithinSafeLines(CardRailMetrics.ArtScale, CardRailMetrics.GlowOutset));
        Assert.Equal(columns == 6 ? RailSlotLayout.Calendar : RailSlotLayout.HomePoster, layout);
    }

    [Fact]
    public void PresetsKeepTheirCaptionFamiliesAndGaps()
    {
        Assert.Equal(MediaCardKind.GridPoster, MediaGridSpec.Posters.Kind);
        Assert.Equal(MediaCardKind.GridHomePoster, MediaGridSpec.Catalog.Kind);
        Assert.Equal(MediaCardKind.GridHomePoster, MediaGridSpec.SavedList.Kind);
        Assert.Equal(MediaCardKind.GridPoster, MediaGridSpec.Search.Kind);
        Assert.Equal(20, MediaGridLayout.ColumnGap);
        Assert.Equal(30, MediaGridLayout.RowGap);
        Assert.Equal(MediaGridLayout.ColumnGap, Double("SkylineCardGap"));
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
    public void TheSharedGridStyleCarriesTheCardTemplateGapsAndWrapPanel()
    {
        var grid = Resource(Cards, "SkylineMediaGridStyle");
        Assert.Equal("GridView", (string?)grid.Attribute("TargetType"));
        Assert.Equal("{StaticResource SkylineMediaCardTemplate}", Setter(grid, "ItemTemplate"));
        Assert.Equal("views:CardView", (string?)Resource(Cards, "SkylineMediaCardTemplate").Attribute(Xaml + "DataType"));
        Assert.Equal("{StaticResource SkylineMediaGridItemStyle}", Setter(grid, "ItemContainerStyle"));
        Assert.Equal("False", Setter(grid, "IsTabStop"));
        Assert.Equal("None", Setter(grid, "SelectionMode"));
        Assert.Equal("True", Setter(grid, "IsItemClickEnabled"));
        Assert.Equal("Disabled", Setter(grid, "ScrollViewer.HorizontalScrollMode"));
        var panel = grid.Elements(Ui + "Setter").Single(setter => (string?)setter.Attribute("Property") == "ItemsPanel")
            .Descendants(Ui + "ItemsWrapGrid").Single();
        Assert.Equal("Horizontal", (string?)panel.Attribute("Orientation"));
        // MediaGrid sets the column count from the page's preset.
        Assert.Null(panel.Attribute("MaximumRowsOrColumns"));

        var item = Resource(Cards, "SkylineMediaGridItemStyle");
        Assert.Equal("{StaticResource SkylineGridItemStyle}", (string?)item.Attribute("BasedOn"));
        Assert.Equal("{StaticResource SkylineMediaGridItemMargin}", Setter(item, "Margin"));
        Assert.Equal((0d, 0d, MediaGridLayout.ColumnGap, 0d), Thickness("SkylineMediaGridItemMargin"));
        // TVCatalogGrid.swift:110: rows align their cards at the top.
        Assert.Equal("Top", Setter(item, "VerticalContentAlignment"));

        var row = Resource(Cards, "SkylineMediaGridRowStyle");
        Assert.Equal("{StaticResource SkylineMediaGridStyle}", (string?)row.Attribute("BasedOn"));
        Assert.Equal("Disabled", Setter(row, "ScrollViewer.VerticalScrollMode"));
        Assert.Equal("0", Setter(row, "Padding"));
    }

    [Theory]
    [MemberData(nameof(GridPages))]
    public void EachGridPageUsesTheSharedGridAndOnlySetsItsPadding(string page, string grid, string padding, string preset)
    {
        var xaml = XDocument.Load(Path.Combine(XamlRoot, page + ".xaml"));
        var element = Named(xaml, grid);
        Assert.Equal("GridView", element.Name.LocalName);
        Assert.Equal("{StaticResource SkylineMediaGridStyle}", (string?)element.Attribute("Style"));
        Assert.Equal($"{{StaticResource {padding}}}", (string?)element.Attribute("Padding"));
        foreach (var local in new[] { "ItemTemplate", "ItemContainerStyle", "ItemsPanel", "SelectionMode", "GotFocus", "LostFocus", "PreviewKeyDown" })
        {
            Assert.Null(element.Attribute(local));
            Assert.Null(element.Element(Ui + $"GridView.{local}"));
        }

        // Visual states may move the grid's padding, never its container style.
        Assert.DoesNotContain(xaml.Descendants(Ui + "Setter"), setter =>
            (string?)setter.Attribute("Target") is { } target && target.StartsWith(grid + ".Item", StringComparison.Ordinal));

        var code = string.Concat(Directory.GetFiles(SrcRoot, page + "*.cs").Select(File.ReadAllText));
        Assert.Contains("private readonly ObservableCollection<CardView> _cards = [];", code);
        // Every media grid page, Search included, takes its directions from the shared focus router.
        Assert.Contains($"MediaGrid.Attach({grid}, _cards, MediaGridSpec.{preset}, routed: true);", code);
        Assert.DoesNotMatch($@"\b{grid}\.(ItemsSource|ItemTemplate|ItemContainerStyle|ItemsPanel)\s*=", code);
        Assert.DoesNotContain("new CardView(", code);
    }

    [Fact]
    public void CatalogSourcesPickTheirTvosGrid()
    {
        var code = File.ReadAllText(Path.Combine(SrcRoot, "CatalogGridPage.xaml.cs"));
        var spec = Regex.Match(code, @"private MediaGridSpec GridSpec => _entry\.Source switch\s*\{(?<arms>.*?)\};", RegexOptions.Singleline)
            .Groups["arms"].Value;
        Assert.Matches(@"LibraryCatalogSource \{ IsPersonal: true \} => MediaGridSpec\.SavedList", spec);
        Assert.Matches(@"HistoryCatalogSource or SectionBrowseSource or LibraryCatalogSource \{ IsCollection: true \} => MediaGridSpec\.Catalog", spec);
        Assert.Matches(@"_ => MediaGridSpec\.Posters", spec);
        Assert.Contains("_grid.Spec = GridSpec;", code);
    }

    [Fact]
    public void SectionWarmsOnlyItsVisibleCardsBeforeTheFade()
    {
        var frame = File.ReadAllText(Path.Combine(SrcRoot, "Services", "PageFrame.xaml.cs"));
        var read = frame.IndexOf("await section.WaitForSectionReadAsync(", StringComparison.Ordinal);
        var settle = frame.IndexOf("await FocusRetry.WhenSettledAsync(page, cancellation);", StringComparison.Ordinal);
        var warm = frame.IndexOf("await artworkGrid.PrepareSectionArtworkAsync(", StringComparison.Ordinal);
        var fade = frame.IndexOf("if (generation == _generation) StartFade();", StringComparison.Ordinal);
        Assert.True(read >= 0 && read < settle && settle < warm && warm < fade);

        var art = File.ReadAllText(Path.Combine(SrcRoot, "CatalogGridPage.Artwork.cs"));
        Assert.Contains("_grid.VisibleCards()", art);
        Assert.Contains("await Task.WhenAll(LoadSectionArtwork(diskOnly: true))", art);
    }

    [Fact]
    public void LibraryCollectionsRowsAreSharedGridRowsUnderMonoEyebrows()
    {
        var xaml = XDocument.Load(Path.Combine(XamlRoot, "LibraryCollectionsPage.xaml"));
        var rows = xaml.Descendants(Ui + "DataTemplate").Single(template => (string?)template.Attribute(Xaml + "Key") == "CollectionCardsTemplate");
        var grid = rows.Elements(Ui + "GridView").Single();
        Assert.Equal("{StaticResource SkylineMediaGridRowStyle}", (string?)grid.Attribute("Style"));
        Assert.Null(grid.Attribute("ItemTemplate"));
        Assert.Null(grid.Attribute("ItemContainerStyle"));
        Assert.Null(grid.Element(Ui + "GridView.ItemsPanel"));
        var header = xaml.Descendants(Ui + "DataTemplate").Single(template => (string?)template.Attribute(Xaml + "Key") == "CollectionHeaderTemplate")
            .Elements(Ui + "TextBlock").Single();
        Assert.Equal("{x:Bind Eyebrow}", (string?)header.Attribute("Text"));
        Assert.Null(header.Element(Ui + "TextBlock.RenderTransform"));

        // D9, TVLibraryCollectionsView.swift:81-91: uppercase monospaced, tracked 0.26 em, siloOnSurface at 38%.
        var eyebrow = Resource(Skyline, "SkylineCollectionsGroupHeaderStyle");
        Assert.Equal("{StaticResource SkylineMono}", Setter(eyebrow, "FontFamily"));
        Assert.Equal("260", Setter(eyebrow, "CharacterSpacing"));
        Assert.Equal("#61EDEDED", Setter(eyebrow, "Foreground"));
        Assert.Equal("1", Setter(eyebrow, "MaxLines"));
        Assert.Equal("{StaticResource SkylineCollectionsEyebrowSize}", Setter(eyebrow, "FontSize"));
        Assert.Contains("public string Eyebrow => Header.ToUpperInvariant();",
            File.ReadAllText(Path.Combine(SrcRoot, "Views", "LibraryCollectionViews.cs")));

        // TVLibraryCollectionsView.swift:33-35,77-79: 130 epx to the first group, groups 22 apart, header 10 above its grid.
        var margin = ThicknessValue(Setter(eyebrow, "Margin")!);
        var headroom = MediaGridLayout.Headroom(MediaGridSpec.Posters.Frame.CardHeight);
        Assert.Equal(130, Thickness("SkylineLibraryCollectionsInset").Top + margin.Top);
        Assert.Equal(22, (MediaGridLayout.RowGap - headroom) + margin.Top);
        Assert.Equal(10, margin.Bottom + headroom);

        var code = File.ReadAllText(Path.Combine(SrcRoot, "LibraryCollectionsPage.xaml.cs"));
        Assert.Contains("MediaGridLayout.Measure(", code);
        Assert.Contains("MediaGridSpec.Posters", code);
        Assert.Equal(LibraryCollectionsGrid.Columns, MediaGridSpec.Posters.Frame.VisibleSlots);
        Assert.Null(Named(xaml, "Rows").Attribute("PreviewKeyDown"));
        var routing = File.ReadAllText(Path.Combine(SrcRoot, "LibraryCollectionsPage.FocusRouter.cs"));
        Assert.Contains("GridRowStarts = _grid.FocusRowStarts", routing);
        Assert.Contains("FocusMap.Grid(", routing);
    }

    [Fact]
    public void HeadersSitAtTvosDistancesAboveTheirGrids()
    {
        var headroom = CardRailMetrics.GridTopInset;
        // PersonDetailView.swift:403,408,493: portrait block → filmography 24, title → filters 10, filters → grid 14.
        Assert.Equal(24, Double("SkylinePersonHeaderGap"));
        Assert.Equal(10, Double("SkylinePersonFilmographyGap"));
        Assert.Equal(14, Thickness("SkylinePersonHeaderMargin").Bottom + headroom);
        // TVLibraryGridView.swift:166: Library Browse's controls 16 above the grid.
        Assert.Equal(16, Thickness("SkylineLibraryBrowseControlsMargin").Bottom + headroom);
        // SiloTheme.padding 48 pt: a pushed page's title or controls 24 above its grid, History and secondary lists too.
        Assert.Equal(24, Thickness("SkylineCatalogHeaderMargin").Bottom + headroom);
        Assert.Equal(24, Thickness("SkylinePersonalGridPadding").Top + headroom);
        // WatchlistView.swift:193 / FavoritesView.swift:533: the saved lists' VStack spacing 40 pt.
        Assert.Equal(20, Thickness("SkylinePersonalControlsMargin").Bottom + headroom);
        // FavoritesView.swift:568: the media kinds 14 pt apart.
        Assert.Equal(7, Double("SkylinePersonalMediaKindGap"));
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
        // EmptyStateView.swift:26-47: one Path per icon, shown by state; Library Browse's Clear filters.
        var view = XDocument.Load(Path.Combine(XamlRoot, "Controls", "EmptyStateView.xaml"));
        var code = File.ReadAllText(Path.Combine(SrcRoot, "Controls", "EmptyStateView.xaml.cs"));
        foreach (var icon in Enum.GetNames<MediaGridEmptyIcon>())
        {
            var path = Named(view, icon + "Icon");
            Assert.Equal("Path", path.Name.LocalName);
            Assert.Equal("Collapsed", (string?)path.Attribute("Visibility"));
            Assert.Contains($"(MediaGridEmptyIcon.{icon}, {icon}Icon)", code);
        }
        Assert.Equal("{StaticResource SkylineGridEmptyClearStyle}", (string?)Named(view, "ClearFiltersButton").Attribute("Style"));
        Assert.Equal("Clear filters", (string?)Named(view, "ClearFiltersButton").Attribute("Content"));

        foreach (var (page, name) in new[] { ("CatalogGridPage", "EmptyState"), ("PersonPage", "EmptyWorks"), ("LibraryCollectionsPage", "EmptyState") })
        {
            Assert.Equal("EmptyStateView", Named(XDocument.Load(Path.Combine(XamlRoot, page + ".xaml")), name).Name.LocalName);
        }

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

    private static MediaGridSpec Spec(string name) => name switch
    {
        "Posters" => MediaGridSpec.Posters,
        "Catalog" => MediaGridSpec.Catalog,
        "SavedList" => MediaGridSpec.SavedList,
        "Search" => MediaGridSpec.Search,
        _ => throw new ArgumentOutOfRangeException(nameof(name)),
    };

    private static XElement Named(XDocument document, string name) =>
        document.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == name);

    private static XElement Resource(XDocument document, string key) =>
        document.Root!.Elements().Single(element => (string?)element.Attribute(Xaml + "Key") == key);

    private static string? Setter(XElement style, string property) =>
        (string?)style.Elements(Ui + "Setter").SingleOrDefault(setter => (string?)setter.Attribute("Property") == property)?.Attribute("Value");

    private static double Double(string key) => double.Parse(Resource(Skyline, key).Value, CultureInfo.InvariantCulture);

    private static (double Left, double Top, double Right, double Bottom) Thickness(string key) => ThicknessValue(Resource(Skyline, key).Value);

    private static (double Left, double Top, double Right, double Bottom) ThicknessValue(string value)
    {
        var parts = value.Split(',').Select(part => double.Parse(part, CultureInfo.InvariantCulture)).ToArray();
        return parts.Length == 1 ? (parts[0], parts[0], parts[0], parts[0]) : (parts[0], parts[1], parts[2], parts[3]);
    }
}
