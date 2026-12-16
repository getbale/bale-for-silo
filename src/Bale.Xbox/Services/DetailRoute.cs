using Bale.Core.Detail;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// Where a title's Detail opens: with the debug switch rust-detail, movies, series, episodes and seasons open on
/// RustDetailPage (episodes and seasons resolve their parent series in place, and standalone episodes render on the
/// movie path without supporting sections). Audiobooks (<c>audiobook</c>/<c>audiobooks</c>), unknown/null types, and
/// every build without the debug server stay on DetailPage. Collections open a Collection grid via <see cref="GridPages"/>.
/// </summary>
internal static class DetailRoute
{
    /// <summary>Whether <paramref name="type"/>'s Detail is the Rust page.</summary>
    internal static bool IsRust(string? type)
    {
#if DEBUG_SERVER
        return DetailRouting.UsesRustDetail(type, DebugRustDetail.Enabled);
#else
        return false;
#endif
    }

    /// <summary>The page and parameter that open <paramref name="contentId"/>; <paramref name="detail"/> is DetailPage's own.</summary>
    internal static (Type Page, object Parameter) Target(string contentId, string? type, object detail)
    {
#if DEBUG_SERVER
        if (IsRust(type)) return (typeof(RustDetailPage), new RustDetailEntry(contentId));
#endif
        return (typeof(DetailPage), detail);
    }

    /// <summary>A series opened on one episode (the Calendar): the Rust page rests its rail on that episode.</summary>
    internal static (Type Page, object Parameter) Target(SeriesDetailEntry entry)
    {
#if DEBUG_SERVER
        if (IsRust("series"))
            return (typeof(RustDetailPage), new RustDetailEntry(entry.SeriesId) { EpisodeId = entry.EpisodeId, EpisodeSeason = entry.SeasonNumber });
#endif
        return (typeof(DetailPage), entry);
    }

    /// <summary>Navigates <paramref name="frame"/> to <see cref="Target(string, string?, object)"/>.</summary>
    internal static bool Navigate(Frame frame, string contentId, string? type, object detail)
    {
        var (page, parameter) = Target(contentId, type, detail);
        return frame.Navigate(page, parameter);
    }
}
