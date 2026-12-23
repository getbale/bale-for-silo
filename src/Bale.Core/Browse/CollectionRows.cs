using Bale.Core.Api.Models;

namespace Bale.Core.Browse;

/// <summary>
/// What a card of a row of collections opens (shared SectionModels.kt SectionCollectionCard): a server
/// collection in its library, or a personal collection made by <see cref="CreatorProfileId"/>.
/// </summary>
public sealed record CollectionTarget(string Id, bool UserCollection, string? LibraryId, string? CreatorProfileId)
{
    /// <summary>The collection as the library Collections tab holds it, for the shared collection grid.</summary>
    public LibraryCollection ToLibraryCollection(string title, Uri? poster) => new(Id, title, poster, UserCollection);
}

/// <summary>
/// The profiles a personal collection card can name as its maker (TvCollectionRow.kt TvCollectionOwners):
/// the active profile, whose own collections get no byline, and the household's names by id.
/// </summary>
public sealed record CollectionOwners(string? ActiveProfileId, IReadOnlyDictionary<string, string> NamesById)
{
    public static CollectionOwners None { get; } = new(null, new Dictionary<string, string>());

    /// <summary>TvCollectionOwners.ownerName: another profile's personal collection whose maker has a known name.</summary>
    public string? OwnerName(CollectionTarget target)
    {
        if (!target.UserCollection || string.IsNullOrWhiteSpace(target.CreatorProfileId)) return null;
        if (ActiveProfileId is null || target.CreatorProfileId == ActiveProfileId) return null;
        return NamesById.TryGetValue(target.CreatorProfileId, out var name) && !string.IsNullOrWhiteSpace(name) ? name : null;
    }
}

/// <summary>Rows of collections (section type <c>collection_posters</c>); Rust makes their cards (native/bale-core/src/catalog).</summary>
public static class CollectionRows
{
    /// <summary>Whether any card is another profile's collection, so naming makers needs the profile list.</summary>
    public static bool NeedsOwners(IEnumerable<SectionCollectionCard> cards, string? activeProfileId) => activeProfileId is not null
        && cards.Any(card => card.Source == SectionCollectionCard_source.User
            && !string.IsNullOrWhiteSpace(card.CreatorProfileId) && card.CreatorProfileId != activeProfileId);
}
