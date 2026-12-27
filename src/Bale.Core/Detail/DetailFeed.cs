using System.Text.Json;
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

    /// <summary>
    /// A title's detail, from Rust's memory when it was preloaded or opened in the last few minutes
    /// (native/bale-core/src/title_calls/memory.rs), as the official TV feed does for the cards around focus
    /// (TvSkylineSectionFeed's fetchDetail), so the marquee's cast line and the detail page appear at once.
    /// </summary>
    /// <param name="library">
    /// The library the title is opened from, whose files alone it then lists on a server set to do so; null anywhere else.
    /// </param>
    public Task<ItemDetail> GetAsync(string contentId, string? library = null) => ReadAsync("title.kept", contentId, library);

    /// <summary>
    /// Start loading what this title's page reads first: the title and, for an episode or a season, the series the page
    /// becomes. Failures are left for the real open to retry.
    /// </summary>
    public void PreloadPage(string contentId, string? library = null) => _ = PreloadPageAsync(contentId, library);

    internal async Task PreloadPageAsync(string contentId, string? library = null)
    {
        try
        {
            await _native.RunAsync("title.page_ahead", CancellationToken.None, Title(contentId, library)).ConfigureAwait(false);
        }
        catch (Exception)
        {
            // The page's own read shows what went wrong.
        }
    }

    /// <summary>Drop a kept detail whose next read must be fresh (the player may have moved its position).</summary>
    public void Forget(string contentId) => _native.ForgetTitle(contentId);

    /// <summary>
    /// Drop every kept detail: a write to one title also changes what others answer (an episode's watched state counts in
    /// its series, a series' in its episodes), and a read already on its way may still carry the old state.
    /// </summary>
    public void ForgetAll() => _native.ForgetTitle(null);

    /// <summary>The title as the server has it now, past the memory.</summary>
    public Task<ItemDetail> LoadAsync(string contentId, string? library = null, CancellationToken cancellationToken = default) =>
        ReadAsync("title.read", contentId, library, cancellationToken);

    private async Task<ItemDetail> ReadAsync(string call, string contentId, string? library, CancellationToken cancellationToken = default)
    {
        var (detail, title) = await _native.CallForPageAsync(call, BaleCoreApiJson.Default.ItemDetail, cancellationToken, Title(contentId, library))
            .ConfigureAwait(false);
        return detail with { Files = new TitleFiles(title!), LibraryId = library };
    }

    private Action<Utf8JsonWriter> Title(string contentId, string? library) => json =>
    {
        json.WriteString("id", contentId);
        json.WriteString("library_id", library);
        json.WriteNumber("backdrop_width", _backdropWidth);
    };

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

    /// <summary>A flag's write; the server may have taken one that failed too, so Rust forgets its titles either way.</summary>
    /// <param name="flag">"watchlist", "favorite" or "watched".</param>
    internal Task WriteFlagAsync(string contentId, string flag, bool on, CancellationToken cancellationToken = default) =>
        _native.RunAtOnceAsync("title.flag", json =>
        {
            json.WriteString("id", contentId);
            json.WriteString("flag", flag);
            json.WriteBoolean("on", on);
        }, cancellationToken);
}
