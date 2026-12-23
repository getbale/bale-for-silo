namespace Bale.Core.Browse;

/// <summary>HistoryViewModel.kt: a chronological cursor log, without catalog sort/filter controls.</summary>
public sealed class HistoryCatalogSource : ICatalogGridSource
{
    public string Title => "Watch History";
    public MediaGridEmptyState EmptyState => MediaGridEmptyState.History;

    public Task<GridPageResult> LoadPageAsync(GridFeed grids, ArtworkWidths widths, GridRequest request,
        CancellationToken cancellationToken = default) => grids.HistoryAsync(widths, request.After, request.Shown, cancellationToken);
}
