// The C# originals of a row of collections' cards, before the Rust port (docs/rust-port.md, "Page data"), for differential tests
// only: CollectionRows and BrowseFeed.ShownLibrariesAsync. Left out: a card's line ("by Name", "3 items"), which no page draws and
// Rust doesn't make.
using System.Globalization;
using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// Rows of collections (section type <c>collection_posters</c>, server 4a0ab33b/217ff25a): their cards come in
/// <c>collections</c>, not <c>items</c>. Ported from Android TV's first version (db87f835f): SectionModels.kt,
/// HomeSectionsV2Api.decodeSectionV2, TvHomeSections.withTvShownCollections and TvCollectionRow.kt.
/// </summary>
internal static class CollectionRowsReference
{
    public const string SectionType = "collection_posters";

    /// <summary>A collection card's id prefix: content ids never contain it, so no title request can name a collection.</summary>
    private const string CardIdPrefix = "collection:";

    /// <summary>SectionCollectionCard.isOpenable.</summary>
    public static bool IsOpenable(SectionCollectionCard card) => !string.IsNullOrWhiteSpace(card.Id) && card.Source switch
    {
        SectionCollectionCard_source.Library => LibraryId(card) is not null,
        SectionCollectionCard_source.User => true,
        _ => false,
    };

    /// <summary>SectionCollectionCard.rowKey: a server and a personal collection may share an id.</summary>
    public static string RowKey(SectionCollectionCard card) =>
        (card.Source == SectionCollectionCard_source.User ? "user" : "library") + ":" + card.Id;

    /// <summary>libraryIdInt: the client's numeric library id, null for a personal collection or a malformed one.</summary>
    public static string? LibraryId(SectionCollectionCard card) =>
        card.Source == SectionCollectionCard_source.Library && long.TryParse(card.LibraryId, NumberStyles.None, CultureInfo.InvariantCulture, out var id) && id > 0
            ? id.ToString(CultureInfo.InvariantCulture) : null;

    /// <summary>
    /// A collection as a poster card. The marquee previews its title and its backdrop as the hero, the poster
    /// when it has none (SectionCollectionCard.tvMarqueeItem); nothing else.
    /// </summary>
    public static MediaCard ToCard(SectionCollectionCard card, Func<string?, Uri?> resolve)
    {
        var target = new CollectionTarget(card.Id!, card.Source == SectionCollectionCard_source.User, LibraryId(card),
            string.IsNullOrWhiteSpace(card.CreatorProfileId) ? null : card.CreatorProfileId);
        var poster = resolve(card.PosterUrl);
        return new MediaCard(CardIdPrefix + RowKey(card), "collection", card.Title ?? string.Empty, null, poster, resolve(card.BackdropUrl) ?? poster,
            null, null, null, null, null, null, null, [], null, null, null)
        {
            Collection = target,
        };
    }

    /// <summary>
    /// The libraries TV shows the profile, by id with their type (TvMediaTypeFilters.kt UserLibrary.visibleOnTv: never an
    /// ebook library); null when the list can't be read.
    /// </summary>
    public static async Task<IReadOnlyDictionary<string, string>?> ShownLibrariesAsync(SiloApiClient api, CancellationToken cancellationToken)
    {
        try
        {
            var response = await api.Api.V2.User.Libraries.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
            var shown = new Dictionary<string, string>(StringComparer.Ordinal);
            foreach (var library in response?.Items ?? [])
            {
                if (!string.IsNullOrWhiteSpace(library.Id) && BrowseFeed.IsVisibleTvType(library.Type, showAudiobooks: true))
                {
                    shown.TryAdd(library.Id, library.Type ?? string.Empty);
                }
            }

            return shown;
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            throw;
        }
        catch (ApiException ex) when (ex.ResponseStatusCode == 401)
        {
            throw;
        }
        catch
        {
            return null;
        }
    }
}
