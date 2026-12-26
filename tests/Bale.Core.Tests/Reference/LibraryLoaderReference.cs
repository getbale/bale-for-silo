// The C# original of how a library's collections were read, before the Rust port (docs/rust-port.md, "Page data"), for
// differential tests only.
using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

internal sealed record LibraryCollection(string Id, string Title, Uri? Poster, bool UserCollection);

internal sealed record LibraryCollectionSection(string Name, IReadOnlyList<LibraryCollection> Collections);

/// <summary>TvLibraryDetailViewModel's grouped collections.</summary>
internal sealed class LibraryLoaderReference(SiloApiClient api, BrowseFeed browse)
{
    public static LibraryLoaderReference Of(SiloClient client) => new(GeneratedClient.Of(client), client.Browse);

    public async Task<IReadOnlyList<LibraryCollectionSection>> CollectionsAsync(string libraryId, CancellationToken cancellationToken = default)
    {
        var response = await api.Api.V2.Library[libraryId].Collections.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
        return CollectionSections(response ?? new LibraryCollectionTab());
    }

    /// <summary>TvLibraryDetailViewModel.buildCollectionSections: weave the ungrouped bucket into sort_order.</summary>
    private IReadOnlyList<LibraryCollectionSection> CollectionSections(LibraryCollectionTab response)
    {
        if (response.Groups is not { Count: > 0 } && response.Ungrouped is null)
        {
            var flat = (response.Collections ?? []).Select(item => new LibraryCollection(item.Id ?? string.Empty,
                item.Title ?? string.Empty, browse.Resolve(item.PosterUrl), false)).ToList();
            return flat.Count == 0 ? [] : [new LibraryCollectionSection(string.Empty, flat)];
        }

        var sections = (response.Groups ?? []).Where(group => group.Collections is { Count: > 0 })
            .Select(group => (Order: group.SortOrder ?? 0, Section: new LibraryCollectionSection(group.Name ?? string.Empty,
                group.Collections!.Select(item => Collection(item, group.Kind == "user_collections")).ToList()))).ToList();
        if (response.Ungrouped is { Collections.Count: > 0 } ungrouped)
        {
            sections.Add((ungrouped.SortOrder ?? 0, new LibraryCollectionSection(string.Empty, ungrouped.Collections.Select(item => Collection(item, false)).ToList())));
        }

        return sections.OrderBy(slot => slot.Order).Select(slot => slot.Section).ToList();
    }

    private LibraryCollection Collection(LibraryCollectionCard item, bool userCollection) =>
        new(item.Id ?? string.Empty, item.Title ?? string.Empty, browse.Resolve(item.PosterUrl), userCollection);
}
