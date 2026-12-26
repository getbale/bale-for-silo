// The C# originals of the reads of Search and the Person page, before the Rust port (docs/rust-port.md, "Page data"), for
// differential tests only: BrowseFeed.SearchPageAsync and PersonWorksPageAsync.
using System.Globalization;
using System.Runtime.CompilerServices;
using Bale.Core.Api;
using Bale.Core.Api.Api.V2.Catalog;
using Bale.Core.Api.Models;
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

/// <summary>An opaque catalog cursor plus its history, so a looping server cannot spin forever.</summary>
internal sealed class SearchContinuation
{
    public SearchContinuation(string cursor, IEnumerable<string> seen)
    {
        Cursor = cursor;
        Seen = new HashSet<string>(seen, StringComparer.Ordinal);
    }

    public string Cursor { get; }

    public IReadOnlyCollection<string> Seen { get; }
}

internal sealed record SearchResultPage(IReadOnlyList<MediaCard> Cards, long Total, bool TotalExact, SearchContinuation? Continuation)
{
    public bool HasMore => Continuation is not null;
}

internal sealed class GridLoaderReference(SiloApiClient api, BrowseFeed browse)
{
    private static readonly ConditionalWeakTable<SiloClient, GridLoaderReference> Loaders = [];

    /// <summary>The client's loader: a history cursor belongs to the loader that read it.</summary>
    public static GridLoaderReference Of(SiloClient client) => Loaders.GetValue(client, client => new(GeneratedClient.Of(client), client.Browse));

    /// <summary>
    /// TvSearchViewModel.kt pages source=query in batches of 40 using the opaque page.next_cursor,
    /// never an offset/seek. Drain hidden-only pages: an empty grid cannot trigger its own load-more.
    /// </summary>
    public Task<SearchResultPage> SearchPageAsync(string query, ArtworkWidths widths, string? type = null,
        SearchContinuation? continuation = null, bool showAudiobooks = false, int limit = 40, CancellationToken cancellationToken = default) =>
        CatalogPageAsync(GetSourceQueryParameterType.Query, query.Trim(), null, widths, type, continuation, showAudiobooks, limit, cancellationToken);

    /// <summary>TvPersonDetailViewModel uses the same opaque catalog pagination, with source=person and sixty-card pages.</summary>
    public Task<SearchResultPage> PersonWorksPageAsync(string personId, ArtworkWidths widths, string? type,
        SearchContinuation? continuation, bool showAudiobooks, CancellationToken cancellationToken) =>
        CatalogPageAsync(GetSourceQueryParameterType.Person, null, personId, widths, type, continuation, showAudiobooks, 60, cancellationToken);

    private async Task<SearchResultPage> CatalogPageAsync(GetSourceQueryParameterType source, string? query, string? personId,
        ArtworkWidths widths, string? type, SearchContinuation? continuation, bool showAudiobooks, int limit, CancellationToken cancellationToken)
    {
        var cursor = continuation?.Cursor;
        var seen = new HashSet<string>(continuation?.Seen ?? [], StringComparer.Ordinal);
        while (true)
        {
            cancellationToken.ThrowIfCancellationRequested();
            var response = await api.Api.V2.Catalog.GetAsync(config =>
            {
                config.QueryParameters.Source = source;
                config.QueryParameters.Q = query;
                config.QueryParameters.PersonId = personId;
                config.QueryParameters.Type = type;
                config.QueryParameters.Cursor = cursor;
                config.QueryParameters.Limit = limit;
                config.QueryParameters.PosterWidth = widths.Poster;
                config.QueryParameters.BackdropWidth = widths.Backdrop;
                config.QueryParameters.LogoWidth = widths.Logo;
                config.QueryParameters.StillWidth = widths.Still;
            }, cancellationToken).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();

            var items = response?.Items ?? [];
            SearchContinuation? next = null;
            if (response?.Page?.HasMore == true && items.Count > 0)
            {
                var nextCursor = response.Page.NextCursor;
                // CatalogV2Api.kt rejects missing/repeated cursors, rather than looping the console.
                if (string.IsNullOrWhiteSpace(nextCursor) || !seen.Add(nextCursor))
                {
                    throw new InvalidDataException("Invalid catalog continuation.");
                }

                next = new SearchContinuation(nextCursor, seen);
            }

            var cards = items.Where(item => BrowseFeed.IsVisibleTvType(item.Type, showAudiobooks))
                .Select(item => browse.ToCard(item) is var card && item.Type == "episode" && !string.IsNullOrWhiteSpace(item.Title)
                    ? card with { Title = item.Title! } : card)
                .ToList();
            if (cards.Count == 0 && next is not null)
            {
                cursor = next.Cursor;
                continue;
            }

            return new SearchResultPage(cards, response?.Total ?? cards.Count, response?.TotalExact == true, next);
        }
    }
}
