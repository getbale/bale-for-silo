namespace Bale.Core.Browse;

/// <summary>The library menu's Collections listing, loaded in one request in server shelf order.</summary>
public sealed record LibraryCollectionsSource(string LibraryId, string Title, string? MediaScope, LibraryBrowseFeed Library)
    : ICatalogGridSource
{
    public async Task<SearchResultPage> LoadPageAsync(BrowseFeed feed, ArtworkWidths widths, SearchContinuation? continuation,
        CancellationToken cancellationToken = default)
    {
        var sections = await Library.CollectionsAsync(LibraryId, cancellationToken).ConfigureAwait(false);
        var cards = sections.SelectMany(section => section.Collections.Select(collection =>
            new MediaCard(collection.Id, "collection", collection.Title, null, collection.Poster,
                null, null, null, null, null, null, null, null, [], null, null, null))).ToList();
        return new SearchResultPage(cards, cards.Count, true, null) { CollectionSections = sections };
    }

    public LibraryCatalogSource OpenCollection(LibraryCollection collection) =>
        LibraryCatalogSource.Collection(LibraryId, MediaScope, collection, Library);
}
