using System.Globalization;
using System.Web;
using Bale.Core.Api;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Browse;

/// <summary>Backdrop URLs for one server and viewer session. Store URLs only, never image data or detail payloads.</summary>
public sealed class CalendarArtwork
{
    private readonly Func<string, int, Task<Uri?>> _request;
    private readonly TimeProvider _time;
    private readonly int _capacity;
    private readonly object _gate = new();
    private readonly OrderedDictionary<(string Id, int Width), Uri?> _cache = new();
    private readonly Dictionary<(string Id, int Width), Task<Uri?>> _pending = new();

    internal CalendarArtwork(SiloApiClient api, BrowseFeed browse, TimeProvider time)
        : this(async (id, width) =>
        {
            var detail = await api.Api.V2.Catalog.Items[id].GetAsync(
                config => config.QueryParameters.BackdropWidth = width).ConfigureAwait(false)
                ?? throw new InvalidOperationException("The server returned an empty catalog response.");
            return browse.Resolve(detail.BackdropUrl);
        }, time)
    {
    }

    internal CalendarArtwork(Func<string, int, Task<Uri?>> request, TimeProvider time, int capacity = 256)
    {
        _request = request;
        _time = time;
        _capacity = capacity;
    }

    public Uri? CachedBackdrop(CalendarItem item, int width)
    {
        lock (_gate)
        {
            return TitleId(item) is { } id && TryGetCached((id, width), out var backdrop) ? backdrop : null;
        }
    }

    /// <summary>Resolve only this day's titles. Use the caller's context to check selection and update its cards.</summary>
    public Task LoadDayAsync(IReadOnlyList<CalendarItem> items, int width, Func<bool> isCurrent, Action<int, Uri> apply) =>
        Task.WhenAll(items.Select((item, index) => (Id: TitleId(item), Index: index))
            .Where(entry => entry.Id is not null)
            .GroupBy(entry => entry.Id!, StringComparer.Ordinal)
            .Select(async title =>
            {
                if (!isCurrent()) return;
                var backdrop = await GetAsync((title.Key, width));
                if (backdrop is null || !isCurrent()) return;

                foreach (var entry in title) apply(entry.Index, backdrop);
            }));

    private static string? TitleId(CalendarItem item) => item.Type switch
    {
        "episode" => item.SeriesId?.Trim() is { Length: > 0 } series ? series : null,
        "movie" => item.ContentId,
        _ => null,
    };

    private async Task<Uri?> GetAsync((string Id, int Width) key)
    {
        Task<Uri?> load;
        lock (_gate)
        {
            if (TryGetCached(key, out var cached)) return cached;
            if (!_pending.TryGetValue(key, out load!)) _pending[key] = load = RequestAsync(key);
        }

        try
        {
            var backdrop = await load.ConfigureAwait(false);
            lock (_gate)
            {
                if (_pending.TryGetValue(key, out var pending) && pending == load)
                {
                    if (_cache.Count == _capacity) _cache.RemoveAt(0);
                    _cache.Add(key, backdrop);
                    _pending.Remove(key);
                }
            }
            return backdrop;
        }
        catch (Exception ex) when (ex is ApiException or HttpRequestException or OperationCanceledException
            or InvalidOperationException or FormatException or System.Text.Json.JsonException)
        {
            lock (_gate)
            {
                if (_pending.TryGetValue(key, out var pending) && pending == load) _pending.Remove(key);
            }
            // Artwork is optional. Leave the poster in place and retry transient failures on another visit.
            return null;
        }
    }

    private async Task<Uri?> RequestAsync((string Id, int Width) key)
    {
        try
        {
            return await _request(key.Id, key.Width).ConfigureAwait(false);
        }
        catch (ApiException ex) when (ex.ResponseStatusCode == 404)
        {
            // A Calendar release may have no catalog item in the viewer's libraries.
            return null;
        }
    }

    private bool TryGetCached((string Id, int Width) key, out Uri? backdrop)
    {
        if (!_cache.Remove(key, out backdrop) || IsExpired(backdrop)) return false;
        _cache.Add(key, backdrop);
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
