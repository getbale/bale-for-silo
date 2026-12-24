// The C# originals of a library's reads, before the Rust port (docs/rust-port.md, "Page data"), for differential tests only:
// LibraryBrowseFeed.LoadAsync, FiltersAsync and CollectionsAsync, and LibraryFacetSelection.ToQueryGroups.
using System.Globalization;
using Bale.Core.Api;
using Bale.Core.Api.Api.V2.Catalog;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Microsoft.Kiota.Abstractions.Serialization;
using FilterSource = Bale.Core.Api.Api.V2.Catalog.Filters.GetSourceQueryParameterType;

namespace Bale.Core.Tests.Reference;

/// <summary>A library cursor belongs to exactly the query and artwork widths that produced it.</summary>
internal sealed class LibraryBrowseContinuation
{
    public LibraryBrowseContinuation(string cursor, string key, IEnumerable<string> seen)
    {
        Cursor = cursor;
        Key = key;
        Seen = new HashSet<string>(seen, StringComparer.Ordinal);
    }

    public string Cursor { get; }
    public string Key { get; }
    public IReadOnlyCollection<string> Seen { get; }
}

internal sealed record LibraryBrowseResult(IReadOnlyList<MediaCard> Cards, LibraryBrowseContinuation? Continuation, bool? LibraryHasItems = null, long? Total = null);

internal sealed record LibraryCollectionSection(string Name, IReadOnlyList<LibraryCollection> Collections);

/// <summary>TvLibraryDetailViewModel's bounded catalog grid, facets and grouped collections.</summary>
internal sealed class LibraryLoaderReference(SiloApiClient api, BrowseFeed browse)
{
    private const int PageSize = 100;

    public static LibraryLoaderReference Of(SiloClient client) => new(GeneratedClient.Of(client), client.Browse);

    public async Task<LibraryBrowseResult> LoadAsync(LibraryBrowseQuery query, ArtworkWidths widths,
        LibraryBrowseContinuation? continuation = null, CancellationToken cancellationToken = default)
    {
        var filter = query.Filter;
        var key = string.Join('\n', query.LibraryId, query.MediaType, query.CollectionId, query.UserCollection, query.PersonalList,
            widths, LibraryBrowsePreferences.Serialize(filter), filter.NamePrefix);
        var source = Source(query);
        // screens/library/TvLibraryCollectionDetailViewModel.kt uses sixty-member collection pages.
        var pageSize = query.PersonalList is not null ? 40 : query.CollectionId is not null ? 60 : PageSize;
        if (continuation is not null && continuation.Key != key)
        {
            throw new InvalidOperationException("The query changed. Reload from the first page.");
        }

        var cursor = continuation?.Cursor;
        var seen = new HashSet<string>(continuation?.Seen ?? [], StringComparer.Ordinal);
        var groups = QueryGroups(filter.Facets);
        while (true)
        {
            cancellationToken.ThrowIfCancellationRequested();
            CatalogBrowseCollection? response;
            if (groups.Count > 0)
            {
                // CatalogV2Api.kt uses POST for structured facets; only artwork remains in the URL.
                response = await api.Api.V2.Catalog.Query.PostAsync(new CatalogQuery
                {
                    Source = source switch
                    {
                        GetSourceQueryParameterType.Favorites => CatalogQuery_source.Favorites,
                        GetSourceQueryParameterType.Watchlist => CatalogQuery_source.Watchlist,
                        GetSourceQueryParameterType.User_collection => CatalogQuery_source.User_collection,
                        GetSourceQueryParameterType.Library_collection => CatalogQuery_source.Library_collection,
                        _ => CatalogQuery_source.Query,
                    },
                    LibraryId = query.LibraryId,
                    CollectionId = query.CollectionId,
                    Type = query.MediaType,
                    NamePrefix = filter.NamePrefix,
                    Groups = groups,
                    Match = filter.Facets.MatchAll ? CatalogQuery_match.All : CatalogQuery_match.Any,
                    Sort = filter.Sort.Field.Length == 0 ? null : filter.Sort.Field,
                    Order = filter.Sort.Field.Length == 0 ? null : filter.Descending ? CatalogQuery_order.Desc : CatalogQuery_order.Asc,
                    Limit = pageSize,
                    Cursor = cursor,
                }, config =>
                {
                    config.QueryParameters.PosterWidth = widths.Poster;
                    config.QueryParameters.BackdropWidth = widths.Backdrop;
                    config.QueryParameters.LogoWidth = widths.Logo;
                    config.QueryParameters.StillWidth = widths.Still;
                }, cancellationToken).ConfigureAwait(false);
            }
            else
            {
                response = await api.Api.V2.Catalog.GetAsync(config =>
                {
                    config.QueryParameters.Source = source;
                    config.QueryParameters.LibraryId = query.LibraryId;
                    config.QueryParameters.CollectionId = query.CollectionId;
                    config.QueryParameters.Type = query.MediaType;
                    config.QueryParameters.NamePrefix = filter.NamePrefix;
                    config.QueryParameters.Sort = filter.Sort.Field.Length == 0 ? null : (filter.Descending ? "-" : string.Empty) + filter.Sort.Field;
                    config.QueryParameters.Cursor = cursor;
                    config.QueryParameters.Limit = pageSize;
                    config.QueryParameters.PosterWidth = widths.Poster;
                    config.QueryParameters.BackdropWidth = widths.Backdrop;
                    config.QueryParameters.LogoWidth = widths.Logo;
                    config.QueryParameters.StillWidth = widths.Still;
                }, cancellationToken).ConfigureAwait(false);
            }

            cancellationToken.ThrowIfCancellationRequested();
            var items = response?.Items ?? [];
            LibraryBrowseContinuation? next = null;
            if (response?.Page?.HasMore == true && items.Count > 0)
            {
                var nextCursor = response.Page.NextCursor;
                if (string.IsNullOrWhiteSpace(nextCursor) || !seen.Add(nextCursor))
                {
                    throw new InvalidDataException("Invalid catalog continuation.");
                }

                next = new LibraryBrowseContinuation(nextCursor, key, seen);
            }

            // screens/library/TvLibraryCollectionDetailViewModel.kt uses visibleOnTv: keep audiobook
            // members even in an unscoped personal collection, but never show ebook-only members.
            var cards = items.Where(item => BrowseFeed.IsVisibleTvType(item.Type, query.MediaType == "audiobook" || query.CollectionId is not null))
                .Select(item => browse.ToCard(item)).ToList();
            if (cards.Count == 0 && next is not null)
            {
                // An all-hidden page cannot trigger its own load-more. Never advance by a visible count.
                cursor = next.Cursor;
                continue;
            }

            bool? libraryHasItems = null;
            if (continuation is null && cards.Count == 0)
            {
                libraryHasItems = items.Count > 0 || (query.PersonalList is null && (filter.NamePrefix is not null || filter.Facets.ActiveCount > 0)
                    ? await HasItemsAsync(query, cancellationToken).ConfigureAwait(false)
                    : false);
            }

            return new LibraryBrowseResult(cards, next, libraryHasItems, response?.Total);
        }
    }

    private async Task<bool> HasItemsAsync(LibraryBrowseQuery query, CancellationToken cancellationToken)
    {
        var page = await api.Api.V2.Catalog.GetAsync(config =>
        {
            config.QueryParameters.Source = query.CollectionId is null ? GetSourceQueryParameterType.Query
                : query.UserCollection ? GetSourceQueryParameterType.User_collection : GetSourceQueryParameterType.Library_collection;
            config.QueryParameters.LibraryId = query.LibraryId;
            config.QueryParameters.CollectionId = query.CollectionId;
            config.QueryParameters.Type = query.MediaType;
            config.QueryParameters.Limit = 1;
        }, cancellationToken).ConfigureAwait(false);
        return page?.Items is { Count: > 0 };
    }

    private static GetSourceQueryParameterType Source(LibraryBrowseQuery query) => query.PersonalList switch
    {
        "favorites" => GetSourceQueryParameterType.Favorites,
        "watchlist" => GetSourceQueryParameterType.Watchlist,
        null => query.CollectionId is null ? GetSourceQueryParameterType.Query
            : query.UserCollection ? GetSourceQueryParameterType.User_collection : GetSourceQueryParameterType.Library_collection,
        _ => throw new ArgumentException("Unknown personal list.", nameof(query)),
    };

    public Task<CatalogFilters?> FiltersAsync(string? libraryId, string? collectionId = null, bool userCollection = false,
        CancellationToken cancellationToken = default, string? personalList = null) => api.Api.V2.Catalog.Filters.GetAsync(config =>
        {
            config.QueryParameters.LibraryId = libraryId;
            config.QueryParameters.CollectionId = collectionId;
            config.QueryParameters.Source = personalList switch
            {
                "favorites" => FilterSource.Favorites,
                "watchlist" => FilterSource.Watchlist,
                _ => collectionId is null ? null : userCollection
                    ? FilterSource.User_collection
                    : FilterSource.Library_collection,
            };
            config.QueryParameters.SkipTechnical = false;
        }, cancellationToken);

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

    /// <summary>Canonical v2 groups use typed scalar/array values (CatalogQueryBuilder), never legacy comma lists.</summary>
    private static List<CatalogQueryGroup> QueryGroups(LibraryFacetSelection facets)
    {
        var groups = new List<CatalogQueryGroup>();
        foreach (var (facet, field, op) in new (LibraryFacet, string, string)[]
        {
            (LibraryFacet.Genre, "genre", "contains"), (LibraryFacet.Studio, "studio", "is"),
            (LibraryFacet.Network, "network", "is"), (LibraryFacet.Country, "country", "is"),
            (LibraryFacet.ContentRating, "content_rating", "is"), (LibraryFacet.Resolution, "resolution", "is"),
            (LibraryFacet.AudioLanguage, "audio_language", "is"), (LibraryFacet.SubtitleLanguage, "subtitle_language", "is"),
            (LibraryFacet.OriginalLanguage, "original_language", "is"), (LibraryFacet.Author, "author", "is"),
            (LibraryFacet.Narrator, "narrator", "is"), (LibraryFacet.Series, "series", "is"),
        })
        {
            Add(facets.Selected(facet).Order(StringComparer.Ordinal).Select(value => Rule(field, op, new UntypedString(value))).ToList());
        }

        Add(facets.Selected(LibraryFacet.Decade).Order(StringComparer.Ordinal).Select(value => int.TryParse(value, CultureInfo.InvariantCulture, out var year)
            ? Rule("year", "between", new UntypedArray([new UntypedString(value), new UntypedString((year + 9).ToString(CultureInfo.InvariantCulture))]))
            : null).OfType<CatalogQueryRule>().ToList());
        Add(facets.Selected(LibraryFacet.DynamicRange).Where(value => value is "hdr" or "dolby_vision")
            .Order(StringComparer.Ordinal).Select(value => Rule(value, "is", new UntypedBoolean(true))).ToList());
        if (facets.Selected(LibraryFacet.WatchStatus).FirstOrDefault() is { } status)
        {
            var field = status switch { "in_progress" => "in_progress", "favorited" => "favorited", "watchlist" => "in_watchlist", _ => "watched" };
            groups.Add(new CatalogQueryGroup { Match = CatalogQueryGroup_match.All, Rules = [Rule(field, "is", new UntypedBoolean(status != "unwatched"))] });
        }

        return groups;

        void Add(List<CatalogQueryRule> rules)
        {
            if (rules.Count > 0) groups.Add(new CatalogQueryGroup { Match = CatalogQueryGroup_match.Any, Rules = rules });
        }
    }

    private static CatalogQueryRule Rule(string field, string op, UntypedNode value) => new() { Field = field, Op = op, Value = value };
}
