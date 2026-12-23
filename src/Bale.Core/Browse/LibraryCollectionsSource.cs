namespace Bale.Core.Browse;

/// <summary>The library menu's Collections listing, loaded in one request in server shelf order.</summary>
public sealed record LibraryCollectionsSource(string LibraryId, string Title, string? MediaScope, LibraryBrowseFeed Library)
    : ICatalogGridSource
{
    public Task<GridPageResult> LoadPageAsync(GridFeed grids, ArtworkWidths widths, GridRequest request,
        CancellationToken cancellationToken = default) => grids.CollectionsAsync(LibraryId, request.Shown, cancellationToken);

    public LibraryCatalogSource OpenCollection(LibraryCollection collection) =>
        LibraryCatalogSource.Collection(LibraryId, MediaScope, collection, Library);
}
