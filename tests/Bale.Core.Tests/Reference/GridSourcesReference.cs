// The C# originals of what the grid pages' sources made of their loaders' answers, before the Rust port (docs/rust-port.md,
// "Page data"), for differential tests only: HistoryCatalogSource and LibraryCollectionsSource.LoadPageAsync, LibraryFacets.Options
// on the server's own answer, and RustGridPages.Shelves.
using System.Runtime.CompilerServices;
using Bale.Core.Api.Models;
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

internal sealed class HistoryCatalogSourceReference
{
    private sealed record Request(GridLoaderReference Loader, ArtworkWidths Widths, IReadOnlyCollection<string> ContentIds);
    private readonly ConditionalWeakTable<SearchContinuation, Request> _continuations = new();

    public async Task<SearchResultPage> LoadPageAsync(GridLoaderReference loader, ArtworkWidths widths, SearchContinuation? continuation,
        CancellationToken cancellationToken = default)
    {
        Request? request = null;
        if (continuation is not null && (!_continuations.TryGetValue(continuation, out request)
            || !ReferenceEquals(request.Loader, loader) || request.Widths != widths))
        {
            throw new InvalidOperationException("This continuation belongs to another history request.");
        }

        var seen = new HashSet<string>(request?.ContentIds ?? [], StringComparer.Ordinal);
        var page = await loader.HistoryPageAsync(widths, continuation, seen, cancellationToken).ConfigureAwait(false);
        if (page.Continuation is { } next) _continuations.Add(next, new Request(loader, widths, seen));
        return page;
    }
}

/// <summary>A Collections list as today's grid had it: every shelf's cards after another, and the shelves beside them.</summary>
internal sealed record CollectionsPageReference(IReadOnlyList<MediaCard> Cards, IReadOnlyList<LibraryCollectionSection> Sections)
{
    public static async Task<CollectionsPageReference> LoadAsync(LibraryLoaderReference library, string libraryId, CancellationToken cancellationToken = default)
    {
        var sections = await library.CollectionsAsync(libraryId, cancellationToken).ConfigureAwait(false);
        return new(sections.SelectMany(section => section.Collections.Select(collection =>
            new MediaCard(collection.Id, "collection", collection.Title, null, collection.Poster,
                null, null, null, null, null, null, null, null, [], null, null, null))).ToList(), sections);
    }

    /// <summary>
    /// The shelves in the server's order, empty ones left out: each card's shelf (an index into the names), each shelf's name
    /// (null: the unnamed one), and the collection each card opens.
    /// </summary>
    public (IReadOnlyList<int> Shelf, IReadOnlyList<string?> Names, IReadOnlyList<LibraryCollection> Collections) Shelves()
    {
        var shelf = new List<int>();
        var names = new List<string?>();
        var collections = new List<LibraryCollection>();
        foreach (var section in Sections)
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
}

internal static class LibraryFacetsReference
{
    /// <summary>The values each facet of the Filter panel offers.</summary>
    public static LibraryFacetValues Values(CatalogFilters? options)
    {
        return new(Of(options?.Genres), Of(options?.ContentRatings), Of(options?.Technical?.Resolutions), Of(options?.Studios), Of(options?.Networks),
            Of(options?.Countries), Of(options?.Technical?.AudioLanguages), Of(options?.Technical?.SubtitleLanguages), Of(options?.OriginalLanguages),
            Of(options?.Authors), Of(options?.Narrators), Of(options?.Series));

        static string[] Of(List<string>? values) => values?.ToArray() ?? [];
    }
}
