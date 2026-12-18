using Bale.Core.Detail;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// Where a title's Detail opens: always RustDetailPage (ui-pages B.1 "Other item types", decisions #42), also for a title
/// opened without a known type, which loads and then takes its type's layout (<see cref="DetailRouting"/>). Episodes and
/// seasons resolve their parent series in place. Collections open a Collection grid via <see cref="GridPages"/>.
/// </summary>
internal static class DetailRoute
{
    /// <summary>The page and parameter that open <paramref name="contentId"/>; its type, when known, isn't needed to open it.</summary>
    internal static (Type Page, object Parameter) Target(string contentId) =>
        (typeof(RustDetailPage), new RustDetailEntry(contentId));

    /// <summary>A series opened on one episode (the Calendar): the Rust page rests its rail on that episode.</summary>
    internal static (Type Page, object Parameter) Target(SeriesDetailEntry entry) =>
        (typeof(RustDetailPage), new RustDetailEntry(entry.SeriesId) { EpisodeId = entry.EpisodeId, EpisodeSeason = entry.SeasonNumber });

    /// <summary>Navigates <paramref name="frame"/> to <see cref="Target(string)"/>.</summary>
    internal static bool Navigate(Frame frame, string contentId)
    {
        var (page, parameter) = Target(contentId);
        return frame.Navigate(page, parameter);
    }
}
