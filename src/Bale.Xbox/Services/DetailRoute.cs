using Bale.Core.Detail;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// Where a title's Detail opens: always RustDetailPage (ui-pages B.1 "Other item types", decisions #42), also for a title
/// opened without a known type, which loads and then takes its type's layout (<see cref="TitlePage"/>). Episodes and
/// seasons resolve their parent series in place. Collections open a Collection grid via <see cref="GridPages"/>.
/// </summary>
internal static class DetailRoute
{
    /// <summary>The page and parameter that open <paramref name="contentId"/>.</summary>
    /// <param name="kind">Its type, when the caller has it: the page then loads in its type's shape.</param>
    internal static (Type Page, object Parameter) Target(string contentId, string? kind = null) =>
        (typeof(RustDetailPage), new RustDetailEntry(contentId, kind));

    /// <summary>A series opened on one season, and on one episode of it (the Calendar): the page rests its rail there.</summary>
    internal static (Type Page, object Parameter) Target(SeriesDetailEntry entry) =>
        (typeof(RustDetailPage), new RustDetailEntry(entry.SeriesId, "series", entry.SeasonNumber, entry.EpisodeId));

    /// <summary>Navigates <paramref name="frame"/> to <see cref="Target(string, string?)"/>.</summary>
    internal static bool Navigate(Frame frame, string contentId, string? kind = null)
    {
        var (page, parameter) = Target(contentId, kind);
        return frame.Navigate(page, parameter);
    }

    /// <summary>Opens a title chosen among the similar ones of the page on screen, <paramref name="from"/> (PM-Movie-4).</summary>
    internal static void NavigateSimilar(Frame frame, RustDetailEntry from, string contentId, string? kind)
    {
        var way = from.Choose(contentId, frame.BackStack.LastOrDefault()?.Parameter as RustDetailEntry);
        if (way == SimilarTitle.IsBelow)
        {
            frame.GoBack();
            return;
        }
        var opened = frame.Navigate(typeof(RustDetailPage), new RustDetailEntry(contentId, kind) { IsSimilar = true });
        if (opened && way == SimilarTitle.TakesThePlace) frame.BackStack.RemoveAt(frame.BackStack.Count - 1);
    }
}
