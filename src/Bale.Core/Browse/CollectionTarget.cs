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
