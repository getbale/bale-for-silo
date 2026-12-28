// The C# original of which picture an address names (native/bale-core/src/catalog/address.rs). For differential tests only.
namespace Bale.Core.Tests.Reference;

internal static class ArtworkIdentity
{
    /// <summary>
    /// Host and path. DiceBear avatars are generated from the query (?seed=), so it stays in theirs, or every preset
    /// of a style would share one image (ThumbhashImage.kt keys by URL by default).
    /// </summary>
    internal static string Of(Uri uri)
    {
        // Artwork URLs are absolute (BrowseFeed.Resolve); anything else compares as written instead of throwing.
        if (!uri.IsAbsoluteUri) return uri.OriginalString;
        var identity = uri.Host + uri.AbsolutePath;
        if (uri.Host.EndsWith("dicebear.com", StringComparison.OrdinalIgnoreCase)) identity += uri.Query;
        return identity;
    }
}
