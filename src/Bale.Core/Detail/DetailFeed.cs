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
    // How often something was dropped from the cache because it may be old.
    private int _forgotten;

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

            var load = LoadAsync(contentId);
            Remember(contentId, load);
            return load;
        }
    }

    /// <summary>The caller holds the lock.</summary>
    private void Remember(string contentId, Task<ItemDetail> detail)
    {
        if (_cache.Count >= CacheSize)
        {
            var oldest = _cache.OrderBy(entry => entry.Value.At).First().Key;
            _cache.Remove(oldest);
        }
        _cache[contentId] = (DateTime.UtcNow, detail);
    }

    /// <summary>Start loading a detail the user is likely to open; failures are left for the real open to retry.</summary>
    public void Preload(string contentId) => _ = GetAsync(contentId).ContinueWith(task => _ = task.Exception, TaskScheduler.Default);

    /// <summary>
    /// Start loading what this title's page reads first: the title and, for an episode or a season, the series the page
    /// becomes. Failures are left for the real open to retry.
    /// </summary>
    public void PreloadPage(string contentId) => _ = PreloadPageAsync(contentId);

    internal async Task PreloadPageAsync(string contentId)
    {
        try
        {
            var detail = await GetAsync(contentId).ConfigureAwait(false);
            if (detail.SeriesEntry is { } entry) await GetAsync(entry.SeriesId).ConfigureAwait(false);
        }
        catch (Exception)
        {
            // The page's own read shows what went wrong.
        }
    }

    /// <summary>Drop a cached detail whose next read must be fresh (the player may have moved its position).</summary>
    public void Forget(string contentId)
    {
        lock (_cacheLock)
        {
            _cache.Remove(contentId);
            _forgotten++;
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
            _forgotten++;
        }
    }

    public async Task<ItemDetail> LoadAsync(string contentId, CancellationToken cancellationToken = default)
    {
        var (detail, title) = await _native.CallForPageAsync("title.read", BaleCoreApiJson.Default.ItemDetail, cancellationToken, json =>
        {
            json.WriteString("id", contentId);
            json.WriteNumber("backdrop_width", _backdropWidth);
        }).ConfigureAwait(false);
        return detail with { Files = new TitleFiles(title!) };
    }

    /// <summary>A series' seasons in display order: Specials first as season zero, then numbered seasons ascending.</summary>
    public async Task<IReadOnlyList<SeasonChoice>> SeasonsAsync(string seriesId, CancellationToken cancellationToken = default) =>
        await _native.CallAsync("title.seasons", BaleCoreApiJson.Default.SeasonChoiceArray, cancellationToken,
            json => json.WriteString("series_id", seriesId)).ConfigureAwait(false);

    public async Task<IReadOnlyList<EpisodeCard>> EpisodesAsync(string seriesId, long seasonNumber, CancellationToken cancellationToken = default) =>
        await _native.CallAsync("title.episodes", BaleCoreApiJson.Default.EpisodeCardArray, cancellationToken, json =>
        {
            json.WriteString("series_id", seriesId);
            json.WriteNumber("season", seasonNumber);
        }).ConfigureAwait(false);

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
        WriteFlagAsync(contentId, "watchlist", on, cancellationToken);

    /// <summary>Episode lists have no membership flags; this one is read before opening their menu.</summary>
    public Task<bool> IsFavoriteAsync(string contentId, CancellationToken cancellationToken = default) =>
        _native.CallAsync("title.favorite", BaleCoreApiJson.Default.Boolean, cancellationToken, json => json.WriteString("id", contentId));

    public Task SetFavoriteAsync(string contentId, bool on, CancellationToken cancellationToken = default) =>
        WriteFlagAsync(contentId, "favorite", on, cancellationToken);

    /// <summary>The server expands season and series IDs to their episodes.</summary>
    public Task SetPlayedAsync(string contentId, bool on, CancellationToken cancellationToken = default) =>
        WriteFlagAsync(contentId, "watched", on, cancellationToken);

    /// <summary>A flag's write; the server may have taken one that failed too, so the cache goes either way.</summary>
    /// <param name="flag">"watchlist", "favorite" or "watched".</param>
    internal Task WriteFlagAsync(string contentId, string flag, bool on, CancellationToken cancellationToken = default)
    {
        NoteChange();
        var write = SendFlagAsync(contentId, flag, on, cancellationToken);
        KeepFlagWrite(write);
        return write;
    }

    private async Task SendFlagAsync(string contentId, string flag, bool on, CancellationToken cancellationToken)
    {
        try
        {
            await _native.RunAsync("title.flag", cancellationToken, json =>
            {
                json.WriteString("id", contentId);
                json.WriteString("flag", flag);
                json.WriteBoolean("on", on);
            }).ConfigureAwait(false);
        }
        finally
        {
            ForgetAll();
            NoteChange();
        }
    }

    internal static DisplayRating? OutOfTen(string source, string name, double? value) =>
        value is > 0 and <= 10 && double.IsFinite(value.Value)
            ? new DisplayRating(source, name, (Math.Round(value.Value * 10, MidpointRounding.AwayFromZero) / 10).ToString("0.0", CultureInfo.InvariantCulture))
            : null;
}
