using Bale.Core.Native;

namespace Bale.Core.Detail;

/// <summary>
/// Loads a title's detail page and its seasons and episodes, and changes the viewer's flags on it.
/// Rust reads the title and words it (native/bale-core/src/title_calls.rs).
/// </summary>
public sealed partial class DetailFeed
{
    private readonly BaleCoreApi _native;

    private readonly int _backdropWidth;

    /// <param name="backdropWidth">The page's backdrop box in device pixels.</param>
    internal DetailFeed(BaleCoreApi native, int backdropWidth = 1920)
    {
        _native = native;
        _backdropWidth = backdropWidth;
    }

    /// <summary>How long a preloaded or opened detail is reused before it's fetched again.</summary>
    private static readonly TimeSpan CacheLife = TimeSpan.FromMinutes(5);
    private const int CacheSize = 40;

    private readonly Dictionary<(string Id, string? Library), (DateTime At, Task<ItemDetail> Detail)> _cache = new();
    private readonly object _cacheLock = new();
    // How often something was dropped from the cache because it may be old.
    private int _forgotten;

    /// <summary>
    /// A title's detail, from the cache when it was preloaded or opened in the last few minutes, as
    /// the official TV feed does for the cards around focus (TvSkylineSectionFeed's fetchDetail), so
    /// the marquee's cast line and the detail page appear at once.
    /// </summary>
    /// <param name="library">
    /// The library the title is opened from, whose files alone it then lists on a server set to do so; null anywhere else.
    /// </param>
    public Task<ItemDetail> GetAsync(string contentId, string? library = null)
    {
        lock (_cacheLock)
        {
            if (_cache.TryGetValue((contentId, library), out var cached) && DateTime.UtcNow - cached.At < CacheLife && !cached.Detail.IsFaulted && !cached.Detail.IsCanceled)
            {
                return cached.Detail;
            }

            var load = LoadAsync(contentId, library);
            Remember(contentId, library, load);
            return load;
        }
    }

    /// <summary>The caller holds the lock.</summary>
    private void Remember(string contentId, string? library, Task<ItemDetail> detail)
    {
        if (_cache.Count >= CacheSize)
        {
            var oldest = _cache.OrderBy(entry => entry.Value.At).First().Key;
            _cache.Remove(oldest);
        }
        _cache[(contentId, library)] = (DateTime.UtcNow, detail);
    }

    /// <summary>Start loading a detail the user is likely to open; failures are left for the real open to retry.</summary>
    public void Preload(string contentId, string? library = null) => _ = GetAsync(contentId, library).ContinueWith(task => _ = task.Exception, TaskScheduler.Default);

    /// <summary>
    /// Start loading what this title's page reads first: the title and, for an episode or a season, the series the page
    /// becomes. Failures are left for the real open to retry.
    /// </summary>
    public void PreloadPage(string contentId, string? library = null) => _ = PreloadPageAsync(contentId, library);

    internal async Task PreloadPageAsync(string contentId, string? library = null)
    {
        try
        {
            var detail = await GetAsync(contentId, library).ConfigureAwait(false);
            if (detail.SeriesEntry is { } entry) await GetAsync(entry.SeriesId, library).ConfigureAwait(false);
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
            foreach (var key in _cache.Keys.Where(key => key.Id == contentId).ToArray()) _cache.Remove(key);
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

    public async Task<ItemDetail> LoadAsync(string contentId, string? library = null, CancellationToken cancellationToken = default)
    {
        var (detail, title) = await _native.CallForPageAsync("title.read", BaleCoreApiJson.Default.ItemDetail, cancellationToken, json =>
        {
            json.WriteString("id", contentId);
            json.WriteString("library_id", library);
            json.WriteNumber("backdrop_width", _backdropWidth);
        }).ConfigureAwait(false);
        return detail with { Files = new TitleFiles(title!), LibraryId = library };
    }

    /// <summary>A series' seasons in display order: Specials first as season zero, then numbered seasons ascending.</summary>
    public async Task<IReadOnlyList<SeasonChoice>> SeasonsAsync(string seriesId, string? library = null, CancellationToken cancellationToken = default) =>
        await _native.CallAsync("title.seasons", BaleCoreApiJson.Default.SeasonChoiceArray, cancellationToken, json =>
        {
            json.WriteString("series_id", seriesId);
            json.WriteString("library_id", library);
        }).ConfigureAwait(false);

    public async Task<IReadOnlyList<EpisodeCard>> EpisodesAsync(string seriesId, long seasonNumber, string? library = null,
        CancellationToken cancellationToken = default) =>
        await _native.CallAsync("title.episodes", BaleCoreApiJson.Default.EpisodeCardArray, cancellationToken, json =>
        {
            json.WriteString("series_id", seriesId);
            json.WriteString("library_id", library);
            json.WriteNumber("season", seasonNumber);
        }).ConfigureAwait(false);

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
}
