using System.Text;
using System.Text.Json;
using Bale.Core.Text;

namespace Bale.Core.Browse;

/// <summary>A filled glyph on a header pill (bale_ui.dll's grid header).</summary>
public enum RustGridGlyph { None, Sort, Filter, Clear }

/// <summary>What a header pill does when chosen.</summary>
public enum RustGridControlKind { Movies, TvShows, Sort, Filter, Clear, Jump }

/// <summary>One pill on the grid's title line, as CatalogGridPage's toolbar and media kinds show it.</summary>
public sealed record RustGridControl(RustGridControlKind Kind, string Label, string? Detail, RustGridGlyph Glyph, string? Badge,
    bool Active, string Name);

/// <summary>
/// The grid pages bale_ui.dll draws under the debug switch rust-grid, and what CatalogGridPage shows on each of them:
/// title line, count, controls, empty and error texts. RustGridPage asks; the XAML page keeps its own code.
/// </summary>
public static class RustGridPages
{
    /// <summary>
    /// History, Watchlist, Favorites, Explore all, a Collection, a library's Collections list and a library's Browse.
    /// </summary>
    public static bool Supports(ICatalogGridSource source) => source is HistoryCatalogSource or SectionBrowseSource
        or LibraryCollectionsSource or LibraryCatalogSource;

    /// <summary>A library's Browse (Movies, TV Shows, ...): neither a saved list nor a Collection.</summary>
    public static bool IsLibraryBrowse(ICatalogGridSource source) =>
        source is LibraryCatalogSource { IsPersonal: false, IsCollection: false };

    /// <summary>The A–Z column's entries (ui-pages.md B.2 item 3): All, #, A–Z.</summary>
    public static IReadOnlyList<string> Letters { get; } =
        ["All", "#", .. Enumerable.Range('A', 26).Select(letter => ((char)letter).ToString())];

    /// <summary>The entry a filter's name prefix is: All without one, # for digits.</summary>
    public static int LetterOf(LibraryBrowseFilter filter) => filter.NamePrefix switch
    {
        null => 0,
        "0-9" => 1,
        [var letter] when letter is >= 'A' and <= 'Z' => 2 + (letter - 'A'),
        _ => 0,
    };

    /// <summary>The empty page's one action (B.2 item 4): Clear filters where filters hid every title.</summary>
    public static string? EmptyAction(ICatalogGridSource source, CatalogGridResults results) =>
        !results.Unavailable && EmptyState(source, results).ClearFilters ? "Clear filters" : null;

    /// <summary>The error's second action under Retry: Clear filters on a filtered library Browse.</summary>
    public static string? ErrorAction(ICatalogGridSource source) =>
        source is LibraryCatalogSource { CanClearErrorFilters: true } ? "Clear filters" : null;

    /// <summary>Pages reloaded on every visit, so that a change made on Detail shows (CatalogGridPage.IsPersonalGrid).</summary>
    public static bool RefreshesOnReturn(ICatalogGridSource source) =>
        source is HistoryCatalogSource or LibraryCatalogSource { IsPersonal: true };

    /// <summary>Explore all shares Home's artwork widths (and its disk keys); the other grids take the grid's.</summary>
    public static ArtworkWidths Artwork(ICatalogGridSource source) =>
        source is SectionBrowseSource ? ArtworkWidths.Tv1080 : ArtworkWidths.Tv1080 with { Poster = 276 };

    /// <summary>The error a failed first page shows, as CatalogGridPage's ErrorMessage.</summary>
    public static string ErrorText(ICatalogGridSource source, CatalogGridResults results) => source switch
    {
        HistoryCatalogSource => "Couldn't load watch history.",
        LibraryCatalogSource { Query.PersonalList: "watchlist" } => "Couldn't load your watchlist.",
        LibraryCatalogSource { IsPersonal: true } => "Couldn't load your favorites.",
        LibraryCatalogSource { IsCollection: true } => "Failed to load collection",
        LibraryCatalogSource => results.Error ?? "Failed to load library",
        _ => results.Error ?? "Couldn't load this row.",
    };

    /// <summary>The message a failed first page of <paramref name="source"/> keeps (CatalogGridPage.LoadAsync).</summary>
    public static string? FailureMessage(ICatalogGridSource source, Exception error) => source switch
    {
        LibraryCollectionsSource => string.IsNullOrWhiteSpace(error.Message) ? "Failed to load collections" : error.Message,
        // TvLibraryDetailViewModel.kt loadBrowse: the server's feedback, or a prefixed network failure.
        _ when IsLibraryBrowse(source) => LibraryBrowseFeed.ErrorMessage(error),
        _ => null,
    };

    /// <summary>Whether a 404 means the row is gone (Explore all only), as CatalogGridPage.LoadAsync decides.</summary>
    public static bool NotFoundIsUnavailable(ICatalogGridSource source) => source is SectionBrowseSource;

    /// <summary>
    /// Whether the page shows its failure as the error state: a first page that failed, or any page of a Collection
    /// (its paging failures replace the grid with Retry too).
    /// </summary>
    public static bool ShowsError(ICatalogGridSource source, CatalogGridResults results) =>
        !results.Unavailable && (results.Error is not null
            || (source is LibraryCatalogSource { IsCollection: true } && results.LoadMoreError is not null));

    /// <summary>
    /// Whether the title line shows with the error: the saved lists keep their controls reachable; the other pages
    /// show the message alone (CatalogGridPage hides its header with the grid).
    /// </summary>
    public static bool HeaderWithError(ICatalogGridSource source) =>
        source is LibraryCatalogSource { IsPersonal: true } or LibraryCollectionsSource;

    public static MediaGridEmptyState EmptyState(ICatalogGridSource source, CatalogGridResults results) =>
        results.Unavailable ? MediaGridEmptyState.RowUnavailable : source switch
        {
            LibraryCatalogSource library => library.EmptyState,
            HistoryCatalogSource history => history.EmptyState,
            LibraryCollectionsSource => MediaGridEmptyState.LibraryCollections,
            _ => MediaGridEmptyState.Row,
        };

    /// <summary>The count after the title: a saved list's total, a Collection's cards once all are in, the Collections.</summary>
    public static string? Count(ICatalogGridSource source, CatalogGridResults results, int collections = 0) => source switch
    {
        LibraryCatalogSource { IsPersonal: true } personal => results.HasLoaded && results.Error is null
            && personal.Total is > 0 and var total ? CountFormat.Noun(total, "item", "items") : null,
        LibraryCatalogSource { IsCollection: true } => results is { HasLoaded: true, IsLoading: false, HasMore: false,
            Error: null, LoadMoreError: null } && results.Items.Count > 0
            ? CountFormat.Noun(results.Items.Count, "item", "items") : null,
        LibraryCollectionsSource => LibraryCollectionsGrid.CountLabel(collections),
        // The library's total, once loaded (LibraryBrowseToolbar.UpdateCount).
        LibraryCatalogSource browse => results.HasLoaded && browse.Total is > 0 and var total
            ? CountFormat.Noun(total, "item", "items") : null,
        _ => null,
    };

    /// <summary>
    /// The pills on the title line: inline Favorites' Movies and TV Shows, then Sort, Filter and Clear filters on the
    /// saved lists, a Collection and a library's Browse (LibraryBrowseToolbar), and on Browse "Jump to letter".
    /// </summary>
    public static IReadOnlyList<RustGridControl> Controls(ICatalogGridSource source, bool inlineFavorites)
    {
        var controls = new List<RustGridControl>();
        if (source is not LibraryCatalogSource library) return controls;
        if (inlineFavorites)
        {
            controls.Add(new(RustGridControlKind.Movies, "Movies", null, RustGridGlyph.None, null,
                library.Query.MediaType == "movie", "Movies"));
            controls.Add(new(RustGridControlKind.TvShows, "TV Shows", null, RustGridGlyph.None, null,
                library.Query.MediaType == "series", "TV Shows"));
        }
        var filter = library.Query.Filter;
        var sort = $"Sort · {filter.Sort.Label}";
        var direction = filter.Sort.DirectionLabel(filter.Descending);
        controls.Add(new(RustGridControlKind.Sort, sort, direction, RustGridGlyph.Sort, null, false, $"{sort}, {direction}"));
        var active = filter.Facets.ActiveCount;
        controls.Add(new(RustGridControlKind.Filter, "Filter", null, RustGridGlyph.Filter,
            active > 0 ? active.ToString(System.Globalization.CultureInfo.CurrentCulture) : null, active > 0,
            active > 0 ? $"Filter, {active} active" : "Filter"));
        if (active > 0)
            controls.Add(new(RustGridControlKind.Clear, "Clear filters", null, RustGridGlyph.Clear, null, false, "Clear filters"));
        if (IsLibraryBrowse(source))
            controls.Add(new(RustGridControlKind.Jump, "Jump to letter", null, RustGridGlyph.None, null, false, "Jump to letter"));
        return controls;
    }

    /// <summary>
    /// A Collections list's shelves in the server's order, empty ones left out: each card's shelf (an index into the
    /// names; the cards come in the same order as LibraryCollectionsSource gives them), each shelf's name (null: the
    /// unnamed one), and the collection each card opens.
    /// </summary>
    public static (IReadOnlyList<int> Shelf, IReadOnlyList<string?> Names, IReadOnlyList<LibraryCollection> Collections) Shelves(
        IReadOnlyList<LibraryCollectionSection> sections)
    {
        var shelf = new List<int>();
        var names = new List<string?>();
        var collections = new List<LibraryCollection>();
        foreach (var section in sections)
        {
            if (section.Collections.Count == 0) continue;
            foreach (var collection in section.Collections)
            {
                shelf.Add(names.Count);
                collections.Add(collection);
            }
            names.Add(section.Name.Length > 0 ? section.Name : null);
        }
        return (shelf, names, collections);
    }

    /// <summary>bale_ui_grid_set_header's JSON.</summary>
    public static string HeaderJson(string? count, string? caption, IEnumerable<RustGridControl> controls,
        int? letter = null)
    {
        var list = controls.ToList();
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            if (count is null) json.WriteNull("count");
            else json.WriteString("count", count);
            if (caption is null) json.WriteNull("caption");
            else json.WriteString("caption", caption);
            json.WriteStartArray("controls");
            foreach (var control in list)
            {
                json.WriteStartObject();
                json.WriteString("label", control.Label);
                if (control.Detail is null) json.WriteNull("detail");
                else json.WriteString("detail", control.Detail);
                if (control.Glyph == RustGridGlyph.None) json.WriteNull("glyph");
                else json.WriteString("glyph", control.Glyph.ToString().ToLowerInvariant());
                if (control.Badge is null) json.WriteNull("badge");
                else json.WriteString("badge", control.Badge);
                json.WriteBoolean("active", control.Active);
                json.WriteString("name", control.Name);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            var jump = list.FindIndex(control => control.Kind == RustGridControlKind.Jump);
            if (letter is { } chosen && jump >= 0)
            {
                json.WriteStartObject("letters");
                json.WriteNumber("jump", jump);
                json.WriteNumber("chosen", chosen);
                json.WriteEndObject();
            }
            else json.WriteNull("letters");
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
