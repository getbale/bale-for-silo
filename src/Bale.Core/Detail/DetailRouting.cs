namespace Bale.Core.Detail;

/// <summary>
/// Routing rules for the Rust Detail surface (<c>rust-detail</c>): movies, series, episodes and seasons open on
/// <c>RustDetailPage</c> (episodes and seasons resolve their parent series in place, and standalone episodes render on
/// the movie path without supporting sections). Audiobooks and unknown types stay on the C# <c>DetailPage</c>;
/// collections open a Collection grid rather than Detail.
/// </summary>
public static class DetailRouting
{
    /// <summary>Whether <paramref name="type"/> opens on <c>RustDetailPage</c> when <paramref name="rustDetailEnabled"/> is set.</summary>
    public static bool UsesRustDetail(string? type, bool rustDetailEnabled)
    {
        if (!rustDetailEnabled || string.IsNullOrWhiteSpace(type)) return false;
        return type.Trim().ToLowerInvariant() is "movie" or "series" or "episode" or "season";
    }

    /// <summary>
    /// Whether a Detail item shows supporting sections (cast, trailers, collections, related, details).
    /// Matches C# DetailPage: audiobooks and standalone episodes omit them.
    /// </summary>
    public static bool ShowsDetailSupportingSections(ItemDetail detail) =>
        detail.ShowsSupportingSections && !string.Equals(detail.Type, "episode", StringComparison.OrdinalIgnoreCase);
}
