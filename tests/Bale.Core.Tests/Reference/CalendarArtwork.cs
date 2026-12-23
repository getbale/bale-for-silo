// The C# originals of the Calendar's art before the Rust port (docs/rust-port.md, "Page data"), for differential tests
// only: CalendarArtwork and WideCardArtwork.
using System.Globalization;
using System.Web;
using Bale.Core.Api;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Settings;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests.Reference;

/// <summary>Artwork for one server and viewer session. Retain URLs and watch flags only.</summary>
internal sealed class CalendarArtwork
{
    /// <summary>A card's art. <see cref="ArtKind.BlurredWide"/>: the series' wide art blurred and dimmed with no logo (an
    /// episode without a still when title art is off; ui-components "Wide card art"), its Url the wide art.</summary>
    public enum ArtKind { Still, Wide, Poster, Logo, BlurredWide }

    public readonly record struct CardArt(Uri Url, ArtKind Kind, Uri? PosterUrl = null, Uri? WideBackgroundUrl = null);

    internal readonly record struct Lookup(string Id, int Width, bool Episode = false, int LogoWidth = 0);
    internal readonly record struct Result(Uri? Image, bool? Started = null, Uri? SeriesBackdrop = null, Uri? Logo = null);

    private readonly Func<Lookup, Task<Result>> _request;
    private readonly TimeProvider _time;
    private readonly int _capacity;
    private readonly object _gate = new();
    private readonly OrderedDictionary<Lookup, Result> _cache = new();
    private readonly Dictionary<Lookup, Task<Result>> _pending = new();

    internal CalendarArtwork(SiloApiClient api, BrowseFeed browse, TimeProvider time)
        : this(async key =>
        {
            var detail = await api.Api.V2.Catalog.Items[key.Id].GetAsync(config =>
            {
                config.QueryParameters.BackdropWidth = key.Width;
                if (key.Episode) config.QueryParameters.PosterWidth = key.Width;
                else config.QueryParameters.LogoWidth = key.LogoWidth;
            }).ConfigureAwait(false)
                ?? throw new InvalidOperationException("The server returned an empty catalog response.");

            if (!key.Episode) return new(browse.Resolve(detail.BackdropUrl), Logo: browse.Resolve(detail.LogoUrl));
            if (detail.Type != "episode") return default;

            // Silo catalogItemCardOf puts an episode detail's still in the poster slot.
            // Older episode details used that slot before explicit provenance was added.
            var still = (detail.BackdropIsEpisodeStill == true ? browse.Resolve(detail.BackdropUrl) : null)
                ?? (detail.PosterIsEpisodeStill != false ? browse.Resolve(detail.PosterUrl) : null);
            var seriesBackdrop = browse.Resolve(detail.SeriesBackdropUrl);
            var played = detail.UserData?.Played ?? detail.UserState?.Played;
            var position = detail.UserData?.PositionSeconds ?? detail.PositionSeconds;
            var started = Started(played, detail.UserData?.IsInProgress, position);
            return new(still, started, seriesBackdrop);
        }, time)
    {
    }

    internal CalendarArtwork(Func<Lookup, Task<Result>> request, TimeProvider time, int capacity = 256)
    {
        _request = request;
        _time = time;
        _capacity = capacity;
    }

    // Android EpisodeSpoilers.isUnwatched treats positive position or an explicit in-progress flag as started.
    // Preserve an omitted detail state so callers can fall back to the Calendar event's watched flag.
    internal static bool? Started(bool? played, bool? inProgress, double? position) =>
        played == true || inProgress == true || position > 0 ? true
        : played is null && inProgress is null && position is null ? null : false;

    /// <summary>False while a higher-priority artwork choice is still unresolved.</summary>
    public bool TryGetCachedImage(CalendarItem item, int width, EpisodeImagePreference? preference,
        bool? showTitleArt, int logoWidth, out CardArt? image)
    {
        lock (_gate)
        {
            image = null;
            if (item.IsEpisode)
            {
                if (preference is not { } resolved) return false;
                if (StillLookup(item, width, resolved) is { } episode)
                {
                    if (!TryGetCached(episode, out var detail)) return false;
                    image = ChooseEpisodeImage(detail, resolved);
                    if (image is not null) return true;
                }
            }

            if (TitleLookup(item, width, logoWidth) is { } title)
            {
                if (!TryGetCached(title, out var detail)) return false;
                if (detail.Image is null && detail.Logo is not null && showTitleArt is null) return false;
                image = ChooseTitleImage(item, detail, showTitleArt == true);
            }
            else image = Poster(item);
            return true;
        }
    }

    /// <summary>Resolve only this day's titles, applying the result in the caller's context.</summary>
    public Task LoadDayAsync(IReadOnlyList<CalendarItem> items, int width, Task<EpisodeImagePreference> preference,
        Func<bool> isCurrent, Action<int, CardArt?> apply, Task<bool>? showTitleArt = null, int? logoWidth = null) =>
        Task.WhenAll(items.Select(async (item, index) =>
        {
            if (!isCurrent()) return;
            CardArt? image = null;
            if (item.IsEpisode)
            {
                var resolved = await preference;
                if (!isCurrent()) return;
                if (StillLookup(item, width, resolved) is { } episode)
                    image = ChooseEpisodeImage(await GetAsync(episode), resolved);
            }

            if (image is null && isCurrent() && TitleLookup(item, width, logoWidth) is { } title)
            {
                var detail = await GetAsync(title);
                bool showLogo = detail.Image is null && detail.Logo is not null && isCurrent()
                    && showTitleArt is not null && await showTitleArt;
                image = ChooseTitleImage(item, detail, showLogo);
            }

            if (isCurrent()) apply(index, image ?? Poster(item));
        }));

    private static Lookup? StillLookup(CalendarItem item, int width, EpisodeImagePreference preference) =>
        item.IsEpisode && (preference != EpisodeImagePreference.HideUnwatched || item.Watched)
            ? new Lookup(item.ContentId, width, Episode: true) : null;

    private static CardArt? ChooseEpisodeImage(Result detail, EpisodeImagePreference preference) =>
        (preference == EpisodeImagePreference.HideUnwatched && detail.Started == false ? null : detail.Image) is { } still
            ? new CardArt(still, ArtKind.Still)
            : detail.SeriesBackdrop is { } wide ? new CardArt(wide, ArtKind.Wide) : null;

    private static CardArt? ChooseTitleImage(CalendarItem item, Result detail, bool showLogo) =>
        WideCardArtwork.Title(null, detail.Image, detail.Logo, item.PosterUrl, showLogo);

    private static CardArt? Poster(CalendarItem item) =>
        WideCardArtwork.Title(null, null, null, item.PosterUrl, showLogo: false);

    private static Lookup? TitleLookup(CalendarItem item, int width, int? logoWidth)
    {
        var id = item.Type switch
        {
            "episode" or "season_premiere" => item.SeriesId?.Trim(),
            "movie" => item.ContentId,
            _ => null,
        };
        return id is { Length: > 0 }
            ? new Lookup(id, width, LogoWidth: logoWidth ?? (int)Math.Ceiling(width * LayoutTokens.CalendarLogoWidth))
            : null;
    }

    private async Task<Result> GetAsync(Lookup key)
    {
        Task<Result> load;
        lock (_gate)
        {
            if (TryGetCached(key, out var cached)) return cached;
            if (!_pending.TryGetValue(key, out load!)) _pending[key] = load = RequestAsync(key);
        }

        try
        {
            var result = await load.ConfigureAwait(false);
            lock (_gate)
            {
                if (_pending.TryGetValue(key, out var pending) && pending == load)
                {
                    if (_cache.Count == _capacity) _cache.RemoveAt(0);
                    _cache.Add(key, result);
                    _pending.Remove(key);
                }
            }
            return result;
        }
        catch (Exception ex) when (ex is ApiException or HttpRequestException or OperationCanceledException
            or InvalidOperationException or FormatException or System.Text.Json.JsonException)
        {
            lock (_gate)
            {
                if (_pending.TryGetValue(key, out var pending) && pending == load) _pending.Remove(key);
            }
            // Artwork is optional. Use the remaining fallbacks and retry transient failures on another visit.
            return default;
        }
    }

    private async Task<Result> RequestAsync(Lookup key)
    {
        try
        {
            return await _request(key).ConfigureAwait(false);
        }
        catch (ApiException ex) when (ex.ResponseStatusCode == 404)
        {
            // A Calendar release may have no catalog item in the viewer's libraries.
            return default;
        }
    }

    private bool TryGetCached(Lookup key, out Result result)
    {
        if (!_cache.Remove(key, out result) || IsExpired(result.Image) || IsExpired(result.SeriesBackdrop)
            || IsExpired(result.Logo)) return false;
        _cache.Add(key, result);
        return true;
    }

    private bool IsExpired(Uri? uri)
    {
        if (uri is null || string.IsNullOrEmpty(uri.Query)) return false;

        // Silo serves local artwork with exp, or storage artwork with a SigV4 expiry window.
        var query = HttpUtility.ParseQueryString(uri.Query);
        var now = _time.GetUtcNow();
        if (long.TryParse(query["exp"], CultureInfo.InvariantCulture, out var exp))
            return exp <= now.ToUnixTimeSeconds();

        return DateTimeOffset.TryParseExact(query["X-Amz-Date"], "yyyyMMdd'T'HHmmss'Z'", CultureInfo.InvariantCulture,
                DateTimeStyles.AssumeUniversal, out var signed)
            && long.TryParse(query["X-Amz-Expires"], CultureInfo.InvariantCulture, out var seconds)
            && seconds <= (now - signed).TotalSeconds;
    }
}

/// <summary>Artwork order shared by Calendar and wide title cards.</summary>
internal static class WideCardArtwork
{
    internal static CalendarArtwork.CardArt? Title(Uri? still, Uri? wide, Uri? logo, Uri? poster, bool showLogo) =>
        still is not null ? new CalendarArtwork.CardArt(still, CalendarArtwork.ArtKind.Still)
        : wide is not null ? new CalendarArtwork.CardArt(wide, CalendarArtwork.ArtKind.Wide)
        : showLogo && logo is not null ? new CalendarArtwork.CardArt(logo, CalendarArtwork.ArtKind.Logo, poster)
        : poster is not null ? new CalendarArtwork.CardArt(poster, CalendarArtwork.ArtKind.Poster) : null;
}
