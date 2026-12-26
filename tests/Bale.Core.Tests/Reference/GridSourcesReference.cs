// The C# original of a library's Collections list, before the Rust port (docs/rust-port.md, "Page data"), for differential tests only.
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

/// <summary>A Collections list as today's grid had it: every shelf's cards after another, and the shelves beside them.</summary>
internal sealed record CollectionsPageReference(IReadOnlyList<MediaCard> Cards, IReadOnlyList<LibraryCollectionSection> Sections)
{
    public static async Task<CollectionsPageReference> LoadAsync(LibraryLoaderReference library, string libraryId, CancellationToken cancellationToken = default)
    {
        var sections = await library.CollectionsAsync(libraryId, cancellationToken).ConfigureAwait(false);
        return new(sections.SelectMany(section => section.Collections.Select(collection =>
            new MediaCard(collection.Id, "collection", collection.Title, ImageUrl: collection.Poster))).ToList(), sections);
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
