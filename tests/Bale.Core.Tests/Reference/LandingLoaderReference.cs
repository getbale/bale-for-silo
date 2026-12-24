// The C# originals of the landing pages' reads, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: BrowseFeed.LoadHomeAsync, LoadForYouAsync and LoadLibraryRecommendedAsync. The makers' names are left out:
// no landing shows a collection's caption.
using System.Runtime.CompilerServices;
using Bale.Core.Api;
using Bale.Core.Api.Api.V2.Catalog;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Settings;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests.Reference;

internal sealed class LandingLoaderReference(SiloApiClient api, BrowseFeed feed, PlaybackSettingsFeed? settings)
{
    private static readonly ConditionalWeakTable<SiloClient, LandingLoaderReference> Loaders = [];
    private HomeCapabilities? _capabilities;

    /// <summary>The client's loader: it reads the capabilities once, as the client's own feed did.</summary>
    public static LandingLoaderReference Of(SiloClient client) =>
        Loaders.GetValue(client, client => new(GeneratedClient.Of(client), client.Browse, client.Settings));

    public async Task<IReadOnlyList<LandingRow>> HomeAsync(ArtworkWidths widths, CancellationToken cancellationToken = default)
    {
        var itemLimit = await SectionItemLimitAsync(cancellationToken).ConfigureAwait(false);
        var response = await api.Api.V2.Home.Sections.GetAsync(config =>
        {
            config.QueryParameters.PosterWidth = widths.Poster;
            config.QueryParameters.BackdropWidth = widths.Backdrop;
            config.QueryParameters.LogoWidth = widths.Logo;
            config.QueryParameters.StillWidth = widths.Still;
            config.QueryParameters.ItemLimit = itemLimit;
        }, cancellationToken).ConfigureAwait(false);

        var sections = response?.Sections ?? [];
        // TvMainShell.kt: Home shows a server collection only once the libraries TV shows are known.
        var libraries = sections.Where(LandingRowsReference.IsCollectionRow).SelectMany(LandingRowsReference.OpenableCards)
            .Any(card => card.Source == SectionCollectionCard_source.Library)
            ? (await CollectionRowsReference.ShownLibrariesAsync(api, cancellationToken).ConfigureAwait(false))?.Keys.ToHashSet(StringComparer.Ordinal) : null;

        var showTitleArt = true;
        var episodeImages = EpisodeImagePreference.Unknown;
        var progress = sections.Where(section => !LandingRowsReference.IsCollectionRow(section) && section.Items is { Count: > 0 } items
            && LandingRowsReference.IsProgressRow(section, items.Take(MediaRow.CardsPerRow).ToList())).ToList();
        if (settings is not null && progress.Count > 0)
        {
            var titleArt = settings.RefreshTitleArtAsync();
            var spoilers = progress.Any(section => section.Items!.Take(MediaRow.CardsPerRow).Any(item => item.Type == "episode"))
                ? settings.RefreshEpisodeImagesAsync() : Task.FromResult(episodeImages);
            await Task.WhenAll(titleArt, spoilers).WaitAsync(cancellationToken).ConfigureAwait(false);
            showTitleArt = await titleArt.ConfigureAwait(false);
            episodeImages = await spoilers.ConfigureAwait(false);
        }
        return LandingRowsReference.ToRows(feed, sections, libraries, libraryId: null, showTitleArt, episodeImages);
    }

    /// <summary>For You: the server's recommendation rows (TvRecommendationsScreen, /recommendations/discover).</summary>
    public async Task<IReadOnlyList<LandingRow>> ForYouAsync(ArtworkWidths widths, CancellationToken cancellationToken = default)
    {
        var response = await api.Api.V2.Recommendations.Discover.GetAsync(config =>
        {
            config.QueryParameters.PosterWidth = widths.Poster;
            config.QueryParameters.BackdropWidth = widths.Backdrop;
            config.QueryParameters.LogoWidth = widths.Logo;
            config.QueryParameters.StillWidth = widths.Still;
        }, cancellationToken).ConfigureAwait(false);

        return (response?.Items ?? [])
            .Where(row => row.Items is { Count: > 0 })
            .Select(row => LandingRow.Of(new MediaRow(
                row.Key ?? string.Empty,
                row.Title ?? string.Empty,
                row.Kind ?? string.Empty,
                false,
                CardShape.Poster,
                // TvSkylineSectionFeed caps only section rows that can open their full grid.
                row.Items!.Where(item => BrowseFeed.IsVisibleTvType(item.Type, showAudiobooks: true)).Select(feed.ToCard).ToList())))
            // TvRecommendationsScreen.kt / TvMediaTypeFilters.kt: the Watchlist fallback is based
            // on VISIBLE sections, not raw server rows. Reading-only sections do not block it.
            .Where(row => row.Cards.Count > 0)
            .ToList();
    }

    /// <summary>TvLibraryDetailViewModel.kt: refill scoped Recommended shelves, three at a time in server order.</summary>
    public async Task<(IReadOnlyList<LandingRow> Rows, bool Incomplete)> LibraryRecommendedAsync(string libraryId, ArtworkWidths widths,
        string? mediaScope = null, CancellationToken cancellationToken = default)
    {
        var itemLimit = await SectionItemLimitAsync(cancellationToken).ConfigureAwait(false);
        var response = await api.Api.V2.Library[libraryId].Sections.GetAsync(config =>
        {
            config.QueryParameters.PosterWidth = widths.Poster;
            config.QueryParameters.BackdropWidth = widths.Backdrop;
            config.QueryParameters.LogoWidth = widths.Logo;
            config.QueryParameters.StillWidth = widths.Still;
            config.QueryParameters.ItemLimit = itemLimit;
        }, cancellationToken).ConfigureAwait(false);
        var sections = response?.Sections ?? [];

        using var permits = new SemaphoreSlim(3);
        // TvLibraryDetailViewModel.kt: a row of collections is never a hero, so a featured flag on one is ignored.
        var scoped = await Task.WhenAll(sections.Where(section => section.Featured != true || LandingRowsReference.IsCollectionRow(section)).Select(async section =>
        {
            await permits.WaitAsync(cancellationToken).ConfigureAwait(false);
            try
            {
                return await ScopeLibrarySectionAsync(section, libraryId, mediaScope, widths, cancellationToken).ConfigureAwait(false);
            }
            finally
            {
                permits.Release();
            }
        })).ConfigureAwait(false);
        cancellationToken.ThrowIfCancellationRequested();

        return (LandingRowsReference.Recommended(LandingRowsReference.ToRows(feed, scoped.Select(result => result.Section).ToList(),
            shownLibraryIds: null, libraryId), mediaScope), scoped.Any(result => result.Incomplete));
    }

    private async Task<(Section Section, bool Incomplete)> ScopeLibrarySectionAsync(Section section, string libraryId,
        string? mediaScope, ArtworkWidths widths, CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();
        // LibraryMediaScope.kt: a row of collections has no titles to scope.
        if (mediaScope is null || LandingRowsReference.IsCollectionRow(section)) return (section, false);
        var source = new SectionBrowseSource(section.Id ?? string.Empty, section.Title ?? string.Empty, libraryId, mediaScope);
        var items = section.Items ?? [];
        var initial = items.Where(item => SectionBrowseSourceReference.MatchesMediaScope(source.MediaScope, item.Type)).ToList();
        // shared/catalog/LibraryMediaScope.kt: a full inline window cannot prove the source is exhausted.
        var target = (int)Math.Min(section.ItemLimit is > 0 ? section.ItemLimit.Value : Math.Max(items.Count, 20), 100);
        (Section, bool) Result(IEnumerable<CatalogItem> cards, bool incomplete = false) => (new Section
        {
            Id = section.Id, Title = section.Title, SectionType = section.SectionType, Featured = section.Featured,
            Items = cards.Take(target).ToList(),
        }, incomplete);
        if (initial.Count >= target) return Result(initial);
        if ((section.TotalCount ?? 0) <= items.Count && section.ItemLimit is > 0 && items.Count < section.ItemLimit)
        {
            return Result(initial);
        }
        // LibraryMediaScope.kt: catalog sections use the admin definition, not profile overrides.
        if (section.Customized == true || section.IsCustom == true) return Result(initial, true);

        var merged = initial.DistinctBy(item => item.ContentId).ToList();
        var ids = merged.Select(item => item.ContentId).ToHashSet(StringComparer.Ordinal);
        var seen = new HashSet<string>(StringComparer.Ordinal);
        string? cursor = null;
        try
        {
            // LibraryMediaScope.kt bounds each refill to eight sequential catalog pages (SectionApi.kt: 50 items).
            for (var pageIndex = 0; pageIndex < 8; pageIndex++)
            {
                cancellationToken.ThrowIfCancellationRequested();
                var page = await api.Api.V2.Catalog.GetAsync(config =>
                {
                    config.QueryParameters.Source = GetSourceQueryParameterType.Section;
                    config.QueryParameters.Scope = GetScopeQueryParameterType.Library;
                    config.QueryParameters.LibraryId = libraryId;
                    config.QueryParameters.SectionId = source.SectionId;
                    config.QueryParameters.Cursor = cursor;
                    config.QueryParameters.Limit = 50;
                    config.QueryParameters.PosterWidth = widths.Poster;
                    config.QueryParameters.BackdropWidth = widths.Backdrop;
                    config.QueryParameters.LogoWidth = widths.Logo;
                    config.QueryParameters.StillWidth = widths.Still;
                }, cancellationToken).ConfigureAwait(false);
                cancellationToken.ThrowIfCancellationRequested();
                if (page is null) return Result(merged, true);
                var pageItems = page.Items ?? [];
                foreach (var item in pageItems.Where(item => SectionBrowseSourceReference.MatchesMediaScope(source.MediaScope, item.Type)))
                {
                    // LibraryMediaScope.kt: inline items lead, deduplicate by ID, and keep their richer progress payload.
                    if (ids.Add(item.ContentId)) merged.Add(item);
                }
                if (merged.Count >= target || page.Page?.HasMore != true) return Result(merged);
                var next = page.Page.NextCursor;
                if (pageItems.Count == 0 || string.IsNullOrWhiteSpace(next) || !seen.Add(next)) return Result(merged, true);
                cursor = next;
            }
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
            // TvLibraryDetailViewModel.kt keeps partial shelves usable and offers Retry / Browse on refill failure.
            return Result(merged, true);
        }
        return Result(merged, true);
    }

    private async Task<int?> SectionItemLimitAsync(CancellationToken cancellationToken)
    {
        // SectionApi.kt / SectionRowLimits.kt: Home and library rows share the advertised cap.
        // Older servers reject an unknown item_limit parameter, so null must omit it entirely.
        _capabilities ??= await api.Api.V2.Home.Capabilities.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
        var maximum = _capabilities?.SectionItemLimitMax;
        return maximum is > 0 ? (int)Math.Min(MediaRow.CardsPerRow, maximum.Value) : null;
    }
}
