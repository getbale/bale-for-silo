using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// A paged grid's item source, separate from its presentation (no sort/filter UI assumptions).
/// The page retains one source per navigation entry. A source may own mutable query state; changing
/// it must restart the grid: Rust refuses a continuation from the previous query.
/// </summary>
public interface ICatalogGridSource
{
    string Title { get; }

    /// <summary>The library its titles open in (<see cref="Detail.DetailFeed.GetAsync"/>); null for a list of no one library.</summary>
    string? OpensIn => null;

    /// <summary>
    /// Reads the page a list asked for, in server order, which the caller disposes.
    /// Honor cancellation; the list also fences late responses, so an old query cannot replace a new one.
    /// </summary>
    Task<GridPageResult> LoadPageAsync(GridFeed grids, ArtworkWidths widths, GridRequest request, CancellationToken cancellationToken = default);
}

/// <summary>SectionBrowseArgs / SectionApi.kt: a Home row, or a row on a particular library page.</summary>
public sealed record SectionBrowseSource(string SectionId, string Title, string? LibraryId = null, string? MediaScope = null) : ICatalogGridSource
{
    /// <summary>A row of Home can be about one library too, which <see cref="LibraryId"/> doesn't say: that is where the row is.</summary>
    public string? OpensIn { get; init; } = LibraryId;

    public Task<GridPageResult> LoadPageAsync(GridFeed grids, ArtworkWidths widths, GridRequest request,
        CancellationToken cancellationToken = default) =>
        grids.SectionAsync(this, widths, request.After, request.Shown, cancellationToken);
}

/// <summary>SectionBrowseViewModel.kt's retained, deduplicated pages, retry and removed-row state.</summary>
public sealed class CatalogGridResults : GridList
{
    private string? _error;

    public CatalogGridResults() : base(BaleCoreGridList.Open()) { }

    private CatalogGridResults(BaleCoreGridList list) : base(list) { }

    /// <summary>The row is gone from the server.</summary>
    public bool Unavailable => State.Unavailable;

    /// <summary>The first page failed.</summary>
    public string? Error => State.Failed == GridListState.First ? _error : null;

    /// <summary>A later page failed, or added nothing although more follow (TvCatalogGrid.kt pauses the paging then).</summary>
    public string? LoadMoreError => State.Failed == GridListState.More ? "Couldn't load more" : null;

    public GridRequest Begin() => ReadFirst(keep: false);

    public GridRequest? BeginMore(bool retry = false) => ReadNext(retry);

    /// <summary>
    /// A second list with these cards, to read their pages again with <see cref="ReadOn"/> while this one stays on screen. It
    /// takes this one's place if a page has changed; else, while it is the <see cref="Same"/>, it has nothing new to show.
    /// </summary>
    public CatalogGridResults Refresh() => new(OpenAgain());

    /// <summary>Every page a second list has read is as on screen.</summary>
    public bool Same => State.Same;

    /// <summary>
    /// Asks for a second list's next page, up to the one with the title to come back to (only the first when there is none).
    /// Once a page has changed, a title that isn't found ends it at as many cards as were on screen.
    /// </summary>
    public GridRequest? ReadOn(string? title) => ReadAgain(title);

    public bool Apply(GridRequest request, GridPageResult page) => Accept(request, page);

    public bool Fail(GridRequest request, bool notFound = false, string? errorMessage = null)
    {
        if (!AcceptFailure(request, notFound)) return false;
        _error = errorMessage ?? "Couldn't load this row.";
        return true;
    }
}

public enum GridDirection { Left, Right, Up, Down }
