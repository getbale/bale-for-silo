// The C# originals of the landing pages' reads, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: BrowseFeed.LoadHomeAsync and LoadForYouAsync. The makers' names are left out:
// no landing shows a collection's caption.
using System.Runtime.CompilerServices;
using Bale.Core.Api;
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

    private async Task<int?> SectionItemLimitAsync(CancellationToken cancellationToken)
    {
        // SectionApi.kt / SectionRowLimits.kt: Home and library rows share the advertised cap.
        // Older servers reject an unknown item_limit parameter, so null must omit it entirely.
        _capabilities ??= await api.Api.V2.Home.Capabilities.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
        var maximum = _capabilities?.SectionItemLimitMax;
        return maximum is > 0 ? (int)Math.Min(MediaRow.CardsPerRow, maximum.Value) : null;
    }
}
