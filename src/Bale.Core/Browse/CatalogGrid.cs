using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// A paged grid's item source, separate from its presentation (no sort/filter UI assumptions).
/// The page retains one source per navigation entry. A source may own mutable query state; changing
/// it must restart the grid, never reuse a continuation from the previous query.
/// </summary>
public interface ICatalogGridSource
{
    string Title { get; }

    /// <summary>
    /// Null continuation starts a query; later calls receive only this source's opaque continuation.
    /// Return poster cards in server order and drain filtered-only pages until a card or the end.
    /// Honor cancellation; the page also fences late responses, so an old query cannot replace a new one.
    /// </summary>
    Task<SearchResultPage> LoadPageAsync(BrowseFeed feed, ArtworkWidths widths, SearchContinuation? continuation,
        CancellationToken cancellationToken = default);
}

/// <summary>SectionBrowseArgs / SectionApi.kt: a Home row, or a row on a particular library page.</summary>
public sealed record SectionBrowseSource(string SectionId, string Title, string? LibraryId = null, string? MediaScope = null) : ICatalogGridSource
{
    public Task<SearchResultPage> LoadPageAsync(BrowseFeed feed, ArtworkWidths widths, SearchContinuation? continuation,
        CancellationToken cancellationToken = default) => feed.SectionPageAsync(this, widths, continuation, cancellationToken);

    // LibraryMediaScope.kt: section sources forbid type overlays; scope is applied after each page.
    internal bool MatchesMediaScope(string? type) => BaleCoreCatalogBrowse.MatchesMediaScope(MediaScope, type);
}

public sealed record CatalogGridRequest(int Generation, SearchContinuation? Continuation, bool Append);

/// <summary>SectionBrowseViewModel.kt's retained, deduplicated pages, retry and removed-row state.</summary>
public sealed class CatalogGridResults
{
    // Ids, generation and paging flags live in Rust (catalog_browse.rs CatalogGrid); the cards,
    // continuation, Collections shelves and error text stay here, shown while Rust's flags say so.
    private readonly CatalogGridHandle _handle = BaleCoreCatalogBrowse.CreateGrid();
    private readonly List<MediaCard> _items = [];
    private NativeCatalogGridSnapshot _state;
    private SearchContinuation? _continuation;
    private IReadOnlyList<LibraryCollectionSection>? _collectionSections;
    private string? _error;

    public IReadOnlyList<MediaCard> Items => _items;

    public unsafe void Replace(int index, MediaCard card)
    {
        if (index < 0 || index >= _items.Count) return;
        _items[index] = card;
        fixed (char* id = card.ContentId)
        {
            BaleCoreCatalogBrowse.bale_core_catalog_grid_replace(_handle, index, (ushort*)id, (nuint)card.ContentId.Length);
        }
    }
    public IReadOnlyList<LibraryCollectionSection>? CollectionSections => _state.HasCollectionSections != 0 ? _collectionSections : null;
    public SearchContinuation? Continuation => _state.HasContinuation != 0 ? _continuation : null;
    public bool HasMore => _state.HasContinuation != 0 && _state.Unavailable == 0;
    public bool HasLoaded => _state.HasLoaded != 0;
    public bool IsLoading => _state.IsLoading != 0;
    public bool Unavailable => _state.Unavailable != 0;
    public string? Error => _state.Error != 0 ? _error : null;
    public string? LoadMoreError => _state.LoadMoreError != 0 ? "Couldn't load more" : null;

    public unsafe CatalogGridRequest Begin()
    {
        fixed (NativeCatalogGridSnapshot* state = &_state) BaleCoreCatalogBrowse.bale_core_catalog_grid_begin(_handle, state);
        _items.Clear();
        _continuation = null;
        _collectionSections = null;
        _error = null;
        return new CatalogGridRequest(_state.Generation, null, false);
    }

    public unsafe CatalogGridRequest? BeginMore(bool retry = false)
    {
        byte ok;
        fixed (NativeCatalogGridSnapshot* state = &_state) ok = BaleCoreCatalogBrowse.bale_core_catalog_grid_begin_more(_handle, Convert.ToByte(retry), state);
        return ok != 0 ? new CatalogGridRequest(_state.Generation, Continuation, true) : null;
    }

    public unsafe bool Apply(CatalogGridRequest request, SearchResultPage page)
    {
        var cards = page.Cards;
        var ids = new string[cards.Count];
        for (var i = 0; i < ids.Length; i++) ids[i] = cards[i].ContentId;
        var (units, lengths) = BaleCoreCatalogBrowse.Pack(ids);
        var added = new byte[ids.Length];
        byte accepted;
        // The complete Collections listing preserves the server's card slots and shelf membership.
        fixed (char* unitPointer = units)
        fixed (uint* lengthPointer = lengths)
        fixed (byte* addedPointer = added)
        fixed (NativeCatalogGridSnapshot* state = &_state)
        {
            accepted = BaleCoreCatalogBrowse.bale_core_catalog_grid_apply(_handle, request.Generation, Convert.ToByte(request.Append),
                (ushort*)unitPointer, (nuint)units.Length, lengthPointer, (nuint)ids.Length,
                Convert.ToByte(page.CollectionSections is not null), Convert.ToByte(page.HasMore), addedPointer, state);
        }
        if (accepted == 0) return false;
        for (var i = 0; i < added.Length; i++)
        {
            if (added[i] != 0) _items.Add(cards[i]);
        }
        _collectionSections = page.CollectionSections;
        _continuation = page.Continuation;
        // TvCatalogGrid.kt pauses automatic paging if a successful page adds nothing; Retry re-arms it (Rust decides).
        return true;
    }

    public unsafe bool Fail(CatalogGridRequest request, bool notFound = false, string? errorMessage = null)
    {
        byte outcome;
        fixed (NativeCatalogGridSnapshot* state = &_state)
        {
            outcome = BaleCoreCatalogBrowse.bale_core_catalog_grid_fail(_handle, request.Generation, Convert.ToByte(request.Append),
                Convert.ToByte(notFound), state);
        }
        if (outcome == BaleCoreCatalogBrowse.FailStale) return false;
        if (outcome == BaleCoreCatalogBrowse.FailErrorSet) _error = errorMessage ?? "Couldn't load this row.";
        return true;
    }

    public unsafe void UpdateCard(MediaCard card)
    {
        int index;
        fixed (char* id = card.ContentId)
        {
            index = BaleCoreCatalogBrowse.bale_core_catalog_grid_index_of(_handle, (ushort*)id, (nuint)card.ContentId.Length);
        }
        if (index >= 0 && index < _items.Count) _items[index] = card;
    }

    /// <summary>Navigation cancels transport and fences late responses, but retains pages for Back.</summary>
    public unsafe void StopLoading()
    {
        fixed (NativeCatalogGridSnapshot* state = &_state) BaleCoreCatalogBrowse.bale_core_catalog_grid_stop_loading(_handle, state);
    }
}

/// <summary>TvLibraryDetailScreen.kt / TvSectionBrowseScreen.kt: equal slots, including each item's trailing gap.</summary>
public readonly record struct CatalogGridLayout(double ItemWidth, double CardWidth)
{
    /// <summary>Keep a focused card in one of the two resting rows using the nearest whole-pitch offset.</summary>
    public static double RestingOffset(int index, int count, int columns, double pitch, double lead, double current,
        double? destination = null) =>
        // An in-flight row move already owns its resting line (catalog_browse.rs resting_offset).
        BaleCoreCatalogBrowse.RestingOffset(index, count, columns, pitch, lead, current, destination);

    public static CatalogGridLayout Measure(double availableWidth, int columns, double itemMargin)
    {
        if (columns <= 0) throw new ArgumentOutOfRangeException(nameof(columns));
        // Auto-sized fractional slots can round up during XAML layout and wrap the sixth card, so
        // Rust rounds the whole slot down, not just the art.
        var (itemWidth, cardWidth) = BaleCoreCatalogBrowse.Measure(availableWidth, columns, itemMargin)
            ?? throw new ArgumentOutOfRangeException(nameof(columns));
        return new CatalogGridLayout(itemWidth, cardWidth);
    }
}

public enum GridDirection { Left, Right, Up, Down }

/// <summary>Exact column steps; an absent cell is never replaced by a sideways neighbour.</summary>
public static class CatalogGridNavigation
{
    public static int Move(int index, int count, int columns, GridDirection direction) =>
        BaleCoreCatalogBrowse.Move(index, count, columns, (int)direction);
}
