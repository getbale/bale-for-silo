// What a Trailers & More card starts, as C# decided it before native/bale-core/src/catalog/title/trailers.rs did
// (docs/rust-port.md), for differential tests only.
using Bale.Core.Detail;

namespace Bale.Core.Tests.Reference;

internal static class TrailerLaunchReference
{
    // contentid.go mints [a-z0-9-] ids, one URL path segment each; the cap only bounds what a card can carry.
    private const int MaxContentIdLength = 256;

    /// <summary>A video on YouTube opens its watch page.</summary>
    public static readonly TrailerLaunch Link = new(null, null);

    /// <summary>A scanned extras file plays in Bale's own player; null for an id that is none of the server's.</summary>
    public static TrailerLaunch? Extra(string? contentId, long? fileId) => ServerContentId(contentId) is { } id
        ? new(id, fileId is > 0 ? fileId.Value.ToString(System.Globalization.CultureInfo.InvariantCulture) : null) : null;

    /// <summary>
    /// A single path segment of RFC 3986 unreserved characters (plus ':') with a letter or digit, so it names no scheme, host,
    /// path or query.
    /// </summary>
    private static string? ServerContentId(string? contentId)
    {
        var id = contentId?.Trim();
        if (string.IsNullOrEmpty(id) || id.Length > MaxContentIdLength || !id.Any(char.IsAsciiLetterOrDigit)) return null;
        return id.All(c => char.IsAsciiLetterOrDigit(c) || c is '-' or '.' or '_' or '~' or ':') ? id : null;
    }
}
