// The C# originals of the grid pages' reads, before the Rust port (docs/rust-port.md, "Page data"), for differential tests
// only: BrowseFeed.SearchPageAsync, PersonWorksPageAsync, SectionPageAsync and HistoryPageAsync.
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
    public IReadOnlyList<LibraryCollectionSection>? CollectionSections { get; init; }
}

internal sealed class GridLoaderReference(SiloApiClient api, BrowseFeed browse)
{
    private static readonly ConditionalWeakTable<SiloClient, GridLoaderReference> Loaders = [];

    /// <summary>The client's loader: a history cursor belongs to the loader that read it.</summary>
    public static GridLoaderReference Of(SiloClient client) => Loaders.GetValue(client, client => new(client.Api, client.Browse));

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

    /// <summary>SectionApi.kt: source=section, explicit home/library scope, opaque cursors, fifty-item pages.</summary>
    public Task<SearchResultPage> SectionPageAsync(SectionBrowseSource section, ArtworkWidths widths,
        SearchContinuation? continuation = null, CancellationToken cancellationToken = default)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(section.SectionId);
        if (section.LibraryId is { } libraryId && (!long.TryParse(libraryId, out var id) || id <= 0))
        {
            throw new ArgumentException("Invalid section library.", nameof(section));
        }

        // SectionBrowseViewModel applies mediaScope locally; changing the catalog query's type would change the row.
        // The TV section page hides reading media, but unlike Search it does not hide audiobooks.
        return CatalogPageAsync(GetSourceQueryParameterType.Section, null, null, widths, null, continuation,
            showAudiobooks: true, 50, cancellationToken, section);
    }

    private async Task<SearchResultPage> CatalogPageAsync(GetSourceQueryParameterType source, string? query, string? personId,
        ArtworkWidths widths, string? type, SearchContinuation? continuation, bool showAudiobooks, int limit, CancellationToken cancellationToken,
        SectionBrowseSource? section = null)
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
                if (section is not null)
                {
                    config.QueryParameters.SectionId = section.SectionId;
                    config.QueryParameters.Scope = section.LibraryId is null ? GetScopeQueryParameterType.Home : GetScopeQueryParameterType.Library;
                    config.QueryParameters.LibraryId = section.LibraryId;
                }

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

            var cards = items.Where(item => BrowseFeed.IsVisibleTvType(item.Type, showAudiobooks)
                    && SectionBrowseSourceReference.MatchesMediaScope(section?.MediaScope, item.Type))
                .Select(item => browse.ToCard(item) is var card && item.Type == "episode" && !string.IsNullOrWhiteSpace(item.Title)
                    ? card with { Title = item.Title!, Subtitle = item.Year is > 0 ? item.Year.Value.ToString(CultureInfo.InvariantCulture) : null }
                    : card)
                .ToList();
            if (cards.Count == 0 && next is not null)
            {
                cursor = next.Cursor;
                continue;
            }

            return new SearchResultPage(cards, response?.Total ?? cards.Count, response?.TotalExact == true, next);
        }
    }

    /// <summary>HistoryV2Api.kt: forty entries, most-recent watch first, including empty cursor pages.</summary>
    public async Task<SearchResultPage> HistoryPageAsync(ArtworkWidths widths, SearchContinuation? continuation,
        HashSet<string> contentIds, CancellationToken cancellationToken)
    {
        var cursor = continuation?.Cursor;
        var seen = new HashSet<string>(continuation?.Seen ?? [], StringComparer.Ordinal);
        while (true)
        {
            cancellationToken.ThrowIfCancellationRequested();
            var response = await api.Api.V2.History.GetAsync(config =>
            {
                config.QueryParameters.Limit = 40;
                config.QueryParameters.Cursor = cursor;
                config.QueryParameters.PosterWidth = widths.Poster;
                config.QueryParameters.BackdropWidth = widths.Backdrop;
                config.QueryParameters.LogoWidth = widths.Logo;
                config.QueryParameters.StillWidth = widths.Still;
            }, cancellationToken).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();

            SearchContinuation? next = null;
            var nextCursor = response?.Page?.NextCursor;
            if (response?.Page?.HasMore == true)
            {
                if (string.IsNullOrWhiteSpace(nextCursor) || !seen.Add(nextCursor))
                {
                    throw new InvalidDataException("Invalid history continuation.");
                }
                next = new SearchContinuation(nextCursor, seen);
            }
            else if (!string.IsNullOrWhiteSpace(nextCursor))
            {
                throw new InvalidDataException("Invalid history continuation.");
            }

            var cards = (response?.Items ?? []).Where(item => BrowseFeed.IsVisibleTvType(item.Type, false)
                    && !string.IsNullOrWhiteSpace(item.ContentId) && contentIds.Add(item.ContentId))
                .Select(item => browse.ToCard(HistoryItem(item))).ToList();
            if (cards.Count == 0 && next is not null)
            {
                // History pages may be genuinely empty or contain only already-seen/hidden cards.
                // Like TvHistoryScreen, keep loading until there is a focusable card or the log ends.
                cursor = next.Cursor;
                continue;
            }
            return new SearchResultPage(cards, cards.Count, false, next);
        }
    }

    // HistoryV2Models.kt flattens the ordinary catalog card beside its watch witness. Kiota emits
    // a separate type; map the card fields explicitly instead of reflection/JSON roundtrips on AOT.
    private static CatalogItem HistoryItem(HistoryCard item) => new()
    {
        ContentId = item.ContentId,
        Type = item.Type,
        Title = item.Title,
        Year = item.Year,
        // The series years line (CardYears, Apple 9718f17b).
        ShowStatus = item.ShowStatus,
        LastAirDate = item.LastAirDate,
        Overview = item.Overview,
        PosterUrl = item.PosterUrl,
        BackdropUrl = item.BackdropUrl,
        LogoUrl = item.LogoUrl,
        SeriesPosterUrl = item.SeriesPosterUrl,
        SeriesBackdropUrl = item.SeriesBackdropUrl,
        SeriesTitle = item.SeriesTitle,
        SeriesId = item.SeriesId,
        SeasonNumber = item.SeasonNumber,
        EpisodeNumber = item.EpisodeNumber,
        PlayContentId = item.PlayContentId,
        Runtime = item.Runtime,
        DurationSeconds = item.DurationSeconds,
        PositionSeconds = item.PositionSeconds,
        ProgressUpdatedAt = item.ProgressUpdatedAt,
        UserState = item.UserState,
        ContentRating = item.ContentRating,
        Genres = item.Genres,
        RatingImdb = item.RatingImdb,
        RatingTmdb = item.RatingTmdb,
        OverlaySummary = item.OverlaySummary,
    };
}
