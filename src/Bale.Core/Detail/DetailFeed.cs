using System.Globalization;
using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core.Detail;

/// <summary>
/// Loads a title's detail page and its seasons and episodes, and changes the viewer's flags on it.
/// Rust reads the title and words it (native/bale-core/src/title_calls.rs).
/// </summary>
public sealed partial class DetailFeed
{
    /// <summary>180 dp stills in device pixels on a 1080p TV.</summary>
    private const int StillWidth = 360;

    /// <summary>TvArtworkLayout's SIMILAR surface, for the body's poster rails: 130dp posters at 1080p's 2x density.</summary>
    private const int RailPosterWidth = 260;

    private readonly BaleCoreApi _native;
    private readonly SiloApiClient _api;
    private readonly BrowseFeed _browse;

    private readonly int _backdropWidth;

    /// <param name="backdropWidth">The page's backdrop box in device pixels.</param>
    internal DetailFeed(BaleCoreApi native, SiloApiClient api, BrowseFeed browse, int backdropWidth = 1920)
    {
        _native = native;
        _api = api;
        _browse = browse;
        _backdropWidth = backdropWidth;
    }

    /// <summary>How long a preloaded or opened detail is reused before it's fetched again.</summary>
    private static readonly TimeSpan CacheLife = TimeSpan.FromMinutes(5);
    private const int CacheSize = 40;

    private readonly Dictionary<string, (DateTime At, Task<ItemDetail> Detail)> _cache = new();
    private readonly object _cacheLock = new();

    /// <summary>
    /// A title's detail, from the cache when it was preloaded or opened in the last few minutes, as
    /// the official TV feed does for the cards around focus (TvSkylineSectionFeed's fetchDetail), so
    /// the marquee's cast line and the detail page appear at once.
    /// </summary>
    public Task<ItemDetail> GetAsync(string contentId)
    {
        lock (_cacheLock)
        {
            if (_cache.TryGetValue(contentId, out var cached) && DateTime.UtcNow - cached.At < CacheLife && !cached.Detail.IsFaulted && !cached.Detail.IsCanceled)
            {
                return cached.Detail;
            }

            if (_cache.Count >= CacheSize)
            {
                var oldest = _cache.OrderBy(entry => entry.Value.At).First().Key;
                _cache.Remove(oldest);
            }

            var load = LoadAsync(contentId);
            _cache[contentId] = (DateTime.UtcNow, load);
            return load;
        }
    }

    /// <summary>Start loading a detail the user is likely to open; failures are left for the real open to retry.</summary>
    public void Preload(string contentId) => _ = GetAsync(contentId).ContinueWith(task => _ = task.Exception, TaskScheduler.Default);

    /// <summary>Drop a cached detail whose next read must be fresh (the player may have moved its position).</summary>
    public void Forget(string contentId)
    {
        lock (_cacheLock)
        {
            _cache.Remove(contentId);
        }
    }

    /// <summary>
    /// Drop every cached detail: a write to one title also changes what others answer (an episode's watched state counts in
    /// its series, a series' in its episodes), and a read already on its way may still carry the old state.
    /// </summary>
    public void ForgetAll()
    {
        lock (_cacheLock)
        {
            _cache.Clear();
        }
    }

    public async Task<ItemDetail> LoadAsync(string contentId, CancellationToken cancellationToken = default)
    {
        cancellationToken.ThrowIfCancellationRequested();
        var (detail, title) = await _native.CallForPageAsync("title.read", BaleCoreApiJson.Default.ItemDetail, cancellationToken, json =>
        {
            json.WriteString("id", contentId);
            json.WriteNumber("backdrop_width", _backdropWidth);
        }).ConfigureAwait(false);
        return detail with { Files = new TitleFiles(title!) };
    }

    /// <summary>
    /// A series' seasons in display order (CatalogModels.kt sortedForDisplay): Specials first as season
    /// zero, then numbered seasons ascending, matching the server, web and the other Silo clients.
    /// </summary>
    public async Task<IReadOnlyList<SeasonChoice>> SeasonsAsync(string seriesId, CancellationToken cancellationToken = default)
    {
        var seasons = await _api.Api.V2.Catalog.Series[seriesId].Seasons.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
        return (seasons?.Items ?? [])
            .Where(season => season.SeasonNumber is not null)
            .Select(season => new SeasonChoice(
                season.SeasonNumber!.Value,
                season.SeasonNumber == 0 ? "Specials" : $"Season {season.SeasonNumber}",
                season.EpisodeCount ?? 0)
            {
                ContentId = season.ContentId ?? string.Empty,
                Played = season.UserData?.Played == true,
                WatchedCount = season.UserData?.WatchedCount,
                UnplayedCount = season.UserData?.UnplayedCount,
                IsSpecials = season.IsSpecials == true || season.SeasonNumber == 0,
            })
            .OrderByDescending(season => season.IsSpecials)
            .ThenBy(season => season.Number)
            .ThenBy(season => season.Title, StringComparer.Ordinal)
            .ThenBy(season => season.ContentId, StringComparer.Ordinal)
            .ToList();
    }

    public async Task<IReadOnlyList<EpisodeCard>> EpisodesAsync(string seriesId, long seasonNumber, CancellationToken cancellationToken = default)
    {
        var episodes = await _api.Api.V2.Catalog.Series[seriesId].Seasons[seasonNumber].Episodes.GetAsync(config =>
        {
            config.QueryParameters.StillWidth = StillWidth;
        }, cancellationToken).ConfigureAwait(false);
        return (episodes?.Items ?? []).Select(episode => ToEpisode(episode, seasonNumber)).ToList();
    }

    /// <summary>TvItemDetailViewModel loads twelve ranked cards independently of the hero, excluding the source and TV-hidden types.</summary>
    public async Task<IReadOnlyList<MediaCard>> SimilarAsync(string contentId, CancellationToken cancellationToken = default)
    {
        var response = await _api.Api.V2.Recommendations.Similar[contentId].GetAsync(config =>
        {
            config.QueryParameters.Limit = 12;
            config.QueryParameters.PosterWidth = RailPosterWidth;
        }, cancellationToken).ConfigureAwait(false);
        return (response?.Items ?? [])
            .Where(item => !string.IsNullOrWhiteSpace(item.ContentId) && item.ContentId != contentId && BrowseFeed.IsVisibleTvType(item.Type, showAudiobooks: true))
            .DistinctBy(item => item.ContentId)
            .Select(item => _browse.ToCard(item)).ToList();
    }

    public Task SetWatchlistAsync(string contentId, bool on, CancellationToken cancellationToken = default) =>
        WriteFlagAsync(on ? _api.Api.V2.Watchlist[contentId].PutAsync(cancellationToken: cancellationToken)
           : _api.Api.V2.Watchlist[contentId].DeleteAsync(cancellationToken: cancellationToken));

    /// <summary>Episode lists have no membership flags; read the existing favorite endpoint before opening their menu.</summary>
    public async Task<bool> IsFavoriteAsync(string contentId, CancellationToken cancellationToken = default)
    {
        try
        {
            return await _api.Api.V2.Favorites[contentId].GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false) is not null;
        }
        catch (Microsoft.Kiota.Abstractions.ApiException ex) when (ex.ResponseStatusCode == 404)
        {
            return false;
        }
    }

    public Task SetFavoriteAsync(string contentId, bool on, CancellationToken cancellationToken = default) =>
        WriteFlagAsync(on ? _api.Api.V2.Favorites[contentId].PutAsync(cancellationToken: cancellationToken)
           : _api.Api.V2.Favorites[contentId].DeleteAsync(cancellationToken: cancellationToken));

    /// <summary>The generated watched/{id} endpoint expands season and series IDs to their episodes.</summary>
    public Task SetPlayedAsync(string contentId, bool on, CancellationToken cancellationToken = default) =>
        WriteFlagAsync(on ? _api.Api.V2.Watched[contentId].PostAsync(cancellationToken: cancellationToken)
           : _api.Api.V2.Watched[contentId].DeleteAsync(cancellationToken: cancellationToken));

    /// <summary>A flag's write; the server may have taken one that failed too, so the cache goes either way.</summary>
    private async Task WriteFlagAsync(Task write)
    {
        try
        {
            await write.ConfigureAwait(false);
        }
        finally
        {
            ForgetAll();
        }
    }

    internal static DisplayRating? OutOfTen(string source, string name, double? value) =>
        value is > 0 and <= 10 && double.IsFinite(value.Value)
            ? new DisplayRating(source, name, (Math.Round(value.Value * 10, MidpointRounding.AwayFromZero) / 10).ToString("0.0", CultureInfo.InvariantCulture))
            : null;

    internal EpisodeCard ToEpisode(Episode episode, long seasonNumber)
    {
        var number = episode.EpisodeNumber ?? 0;
        var data = episode.UserData;
        var progress = data?.PositionSeconds is > 0 && data.DurationSeconds is > 0
            ? Math.Min(1, data.PositionSeconds.Value / data.DurationSeconds.Value)
            : (double?)null;

        return new EpisodeCard(
            episode.ContentId ?? string.Empty,
            seasonNumber,
            number,
            episode.Title ?? string.Empty,
            episode.Overview,
            _browse.Resolve(episode.StillUrl),
            episode.AirDate is { } aired ? new DateOnly(aired.Year, aired.Month, aired.Day) : null,
            episode.Runtime is > 0 ? episode.Runtime : null,
            progress,
            data?.Played == true)
        {
            DurationSeconds = data?.DurationSeconds,
            ResumeSeconds = PlayLabel.ResumePosition(data?.PositionSeconds, data?.DurationSeconds),
            IsInProgress = data?.IsInProgress == true,
            PositionSeconds = data?.PositionSeconds,
            EpisodeNumberEnd = episode.EpisodeNumberEnd is { } end && end > number ? end : null,
            SpannedEpisodes = (episode.SpannedEpisodes ?? [])
                .Where(spanned => !string.IsNullOrWhiteSpace(spanned.ContentId))
                .Select(spanned => new SpannedEpisodeInfo(spanned.ContentId!, spanned.EpisodeNumber ?? 0,
                    spanned.Title ?? string.Empty, spanned.Overview))
                .ToArray(),
        };
    }
}
