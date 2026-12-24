using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// What browsing needs beside its rows and grids (<see cref="LandingFeed"/>, <see cref="GridFeed"/>): the top bar's
/// libraries, a Home dismissal, and the addresses of artwork.
/// </summary>
public sealed class BrowseFeed
{
    private readonly BaleCoreApi _native;
    private readonly Uri _server;

    internal BrowseFeed(BaleCoreApi native, Uri server)
    {
        _native = native;
        _server = server;
    }

    /// <summary>HomeSectionsV2Api.kt sends only the observed progress stamp or the Next Up series ID.</summary>
    public Task DismissFromHomeAsync(MediaCard card, CancellationToken cancellationToken = default)
    {
        var dismissal = HomeCardDismissal.For(card)
            ?? throw new ArgumentException("A Home dismissal needs its observed progress stamp or series ID.", nameof(card));
        if (string.IsNullOrWhiteSpace(card.ContentId))
        {
            throw new ArgumentException("A Home dismissal needs a content ID.", nameof(card));
        }

        return _native.RunAsync("landing.dismiss", cancellationToken, json =>
        {
            json.WriteString("surface", dismissal.Surface);
            json.WriteString("id", card.ContentId);
            json.WriteStartObject("body");
            if (card.ProgressUpdatedAt is { } stamp) json.WriteString("progress_updated_at", stamp);
            else json.WriteString("series_id", card.SeriesId);
            json.WriteEndObject();
        });
    }

    internal static bool IsVisibleTvType(string? type, bool showAudiobooks) => type?.Trim().ToLowerInvariant() switch
    {
        // TvMediaTypeFilters.kt / MediaMode.kt: TV has no ebook, comic or manga reader.
        "ebook" or "ebooks" or "book" or "books" or "comic" or "comics" or "manga" or "reading" => false,
        "audiobook" or "audiobooks" => showAudiobooks,
        _ => true,
    };

    /// <summary>The libraries this profile can see, grouped into the top bar's content-type tabs.</summary>
    public async Task<IReadOnlyList<LibraryTab>> LoadLibraryTabsAsync(CancellationToken cancellationToken = default)
    {
        var libraries = await _native.CallAsync("account.libraries", BaleCoreApiJson.Default.UserLibraryArray, cancellationToken).ConfigureAwait(false);
        return LibraryTabs.From(libraries ?? []);
    }

    /// <summary>Turns an artwork URL from the API (presigned, possibly relative) into one an image control can load.</summary>
    public Uri? Resolve(string? url)
    {
        if (string.IsNullOrEmpty(url))
        {
            return null;
        }

        if (Uri.TryCreate(url, UriKind.Absolute, out var absolute) && absolute.Scheme.StartsWith("http", StringComparison.Ordinal))
        {
            return absolute;
        }

        var root = new Uri(_server.ToString().TrimEnd('/') + "/");
        return new Uri(root, url!.TrimStart('/'));
    }
}
