// The C# originals of the rows under a title that lead away from it, before the Rust port (docs/rust-port.md, "Page data"), for
// differential tests only: DetailFeed.SimilarAsync and CollectionsAsync, ItemCollections and ItemCollectionsRow.
using Bale.Core.Api.Models;
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// The collections holding a movie or series, as listCatalogItemCollections (server faa406d) answers, in the two forms a
/// title page shows (Android TV cb2c32d8a: shared viewmodel/ItemCollectionsRow.kt, TvMediaTypeFilters.kt).
/// </summary>
internal abstract record ItemCollections
{
    /// <summary>ITEM_COLLECTION_PREVIEW_LIMIT: the titles one collection's preview shows, as the web does.</summary>
    private const int PreviewLimit = 6;

    /// <summary>One collection holds the title: some of its other titles under its name, with Explore all opening it.</summary>
    public sealed record Preview(SectionCollectionCard Collection, IReadOnlyList<CatalogItem> Items) : ItemCollections;

    /// <summary>An "Also in" row with a card for every collection holding the title, never capped.</summary>
    public sealed record AlsoIn(IReadOnlyList<SectionCollectionCard> Cards) : ItemCollections;

    /// <summary>loadItemCollectionsRow: only a movie or series page asks, so other pages never send the read.</summary>
    public static bool Asks(string? type) => type?.Trim().ToLowerInvariant() is "movie" or "series";

    /// <summary>
    /// decodeItemCollectionsV2 and itemCollectionsRow: both members are required; a card this client can't open is left
    /// out and a repeat dropped, as on Home, and a preview title needs a content id. Null when no collection holds the
    /// title. One collection with other titles previews up to <see cref="PreviewLimit"/> of them; otherwise every card shows.
    /// </summary>
    public static ItemCollections? From(CatalogItemCollections body)
    {
        var cards = (body.Items ?? throw new InvalidOperationException("The collections read has no items."))
            .Where(CollectionRowsReference.IsOpenable).DistinctBy(CollectionRowsReference.RowKey).ToList();
        var preview = (body.PreviewItems ?? throw new InvalidOperationException("The collections read has no preview items."))
            .Where(item => !string.IsNullOrWhiteSpace(item.ContentId)).ToList();
        if (cards.Count == 0) return null;
        return cards.Count == 1 && preview.Count > 0
            ? new Preview(cards[0], preview.Take(PreviewLimit).ToList())
            : new AlsoIn(cards);
    }

    /// <summary>The cards this row can open: the preview's collection, or every "Also in" card.</summary>
    public IReadOnlyList<SectionCollectionCard> Collections => this switch
    {
        Preview preview => [preview.Collection],
        AlsoIn alsoIn => alsoIn.Cards,
        _ => [],
    };

    /// <summary>Whether a server collection is among them, so TV needs the libraries it shows before showing the row.</summary>
    public bool HasServerCollection => Collections.Any(card => card.Source != SectionCollectionCard_source.User);

    /// <summary>
    /// withTvShownCollections: only the server collections whose library TV shows (never an ebook library), as Home keeps
    /// them; personal collections always stay. Null when none is left.
    /// </summary>
    public ItemCollections? WithTvShownCollections(IReadOnlySet<string> shownLibraryIds)
    {
        bool Shown(SectionCollectionCard card) => card.Source == SectionCollectionCard_source.User
            || (CollectionRowsReference.LibraryId(card) is { } library && shownLibraryIds.Contains(library));
        return this switch
        {
            Preview preview => Shown(preview.Collection) ? preview : null,
            AlsoIn alsoIn => alsoIn.Cards.Where(Shown).ToList() is { Count: > 0 } shown ? new AlsoIn(shown) : null,
            _ => null,
        };
    }

    /// <summary>
    /// visibleOnTv: a preview without reading titles, as in every other TV row. A preview left with nothing shows its
    /// collection's card under "Also in", so the collection can still be opened.
    /// </summary>
    public ItemCollections VisibleOnTv() => this switch
    {
        Preview preview => preview.Items.Where(item => BrowseFeed.IsVisibleTvType(item.Type, showAudiobooks: true)).ToList() is { Count: > 0 } shown
            ? preview with { Items = shown }
            : new AlsoIn([preview.Collection]),
        _ => this,
    };
}

/// <summary>
/// The collections row as a title page shows it (TvItemCollectionsRow.kt): a preview's titles under its collection's
/// name, ended by an Explore all card that opens <see cref="Collection"/>; or "Also in" with a card per collection.
/// <see cref="LibraryTypes"/> holds the type of each library a server collection card opens in.
/// </summary>
internal sealed record ItemCollectionsRow(string Title, IReadOnlyList<MediaCard> Cards, MediaCard? Collection,
    IReadOnlyDictionary<string, string> LibraryTypes)
{
    /// <summary>TvCollectionsExploreAllReturnKey: NUL never appears in a content id or a collection card's key.</summary>
    public const string ExploreAllKey = "\0collections-explore-all";

    /// <summary>A preview of one collection's titles, which Explore all follows.</summary>
    public bool IsPreview => Collection is not null;

    /// <summary>
    /// The row's cards: a preview's titles as TvMediaRow posters (one per content id), or the collection posters of
    /// TvCollectionRow.
    /// </summary>
    public static ItemCollectionsRow Create(ItemCollections collections, BrowseFeed browse, IReadOnlyDictionary<string, string> shownLibraries)
    {
        MediaCard Card(SectionCollectionCard card) => CollectionRowsReference.ToCard(card, browse.Resolve);
        var types = collections.Collections.Select(CollectionRowsReference.LibraryId).OfType<string>().Distinct(StringComparer.Ordinal)
            .Where(shownLibraries.ContainsKey).ToDictionary(id => id, id => shownLibraries[id], StringComparer.Ordinal);
        return collections switch
        {
            ItemCollections.Preview preview => new(preview.Collection.Title ?? string.Empty,
                preview.Items.Select(item => browse.ToCard(item)).DistinctBy(card => card.ContentId).ToList(),
                Card(preview.Collection), types),
            // detail.alsoIn.
            ItemCollections.AlsoIn alsoIn => new("Also in", alsoIn.Cards.Select(Card).ToList(), null, types),
            _ => throw new ArgumentOutOfRangeException(nameof(collections)),
        };
    }
}

internal sealed partial class TitleLoaderReference
{
    /// <summary>TvArtworkLayout's SIMILAR surface, for the body's poster rails: 130dp posters at 1080p's 2x density.</summary>
    private const int RailPosterWidth = 260;

    /// <summary>TvItemDetailViewModel loads twelve ranked cards independently of the hero, excluding the source and TV-hidden types.</summary>
    public async Task<IReadOnlyList<MediaCard>> SimilarAsync(string contentId, CancellationToken cancellationToken = default)
    {
        var response = await api.Api.V2.Recommendations.Similar[contentId].GetAsync(config =>
        {
            config.QueryParameters.Limit = 12;
            config.QueryParameters.PosterWidth = RailPosterWidth;
        }, cancellationToken).ConfigureAwait(false);
        return (response?.Items ?? [])
            .Where(item => !string.IsNullOrWhiteSpace(item.ContentId) && item.ContentId != contentId && BrowseFeed.IsVisibleTvType(item.Type, showAudiobooks: true))
            .DistinctBy(item => item.ContentId)
            .Select(item => browse.ToCard(item)).ToList();
    }

    /// <summary>
    /// The collections row of a movie or series page, or null for none (loadItemCollectionsRow and
    /// TvItemDetailViewModel.loadCollections, Android cb2c32d8a). Only a movie or series asks, and only a server whose
    /// search capabilities advertise item_collections, read on each load since they belong to the current server and
    /// profile. Server collections show only from libraries TV shows, as on Home, and book titles stay off TV.
    /// Throws when a read fails, the library list a server collection needs included, so the page keeps the row it
    /// shows (none on a first load). No library id is sent: Bale's title page has none, and no box set row.
    /// </summary>
    public async Task<ItemCollectionsRow?> CollectionsAsync(string contentId, string type, CancellationToken cancellationToken = default)
    {
        if (!ItemCollections.Asks(type) || string.IsNullOrWhiteSpace(contentId)) return null;
        var capabilities = await api.Api.V2.Catalog.Search.Capabilities.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
        if (capabilities?.ItemCollections != true) return null;
        var body = await api.Api.V2.Catalog.Items[contentId].Collections.GetAsync(config =>
        {
            // CatalogRepository.getItemCollections sizes the cards as a poster rail (ArtworkSurface.SIMILAR).
            config.QueryParameters.PosterWidth = RailPosterWidth;
        }, cancellationToken).ConfigureAwait(false)
            ?? throw new InvalidOperationException($"The server returned no collections for {contentId}.");
        if (ItemCollections.From(body) is not { } loaded) return null;

        // Unverified cards could be an ebook library's: a failed library read keeps the row already shown.
        var libraries = loaded.HasServerCollection
            ? await CollectionRowsReference.ShownLibrariesAsync(api, cancellationToken).ConfigureAwait(false)
                ?? throw new InvalidOperationException("The libraries TV shows could not be read.")
            : new Dictionary<string, string>();
        return loaded.WithTvShownCollections(libraries.Keys.ToHashSet(StringComparer.Ordinal))?.VisibleOnTv() is { } row
            ? ItemCollectionsRow.Create(row, browse, libraries) : null;
    }
}
