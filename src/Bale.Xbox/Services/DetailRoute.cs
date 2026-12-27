using Bale.Core;
using Bale.Core.Detail;
using Bale.Xbox.Views;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// Where a title's page opens (ui-pages B.1 "Other item types", decisions #42): also a title opened without a known type has one,
/// which loads and then takes its type's layout. Episodes and seasons resolve their parent series in place. Collections open a
/// Collection grid.
/// </summary>
internal static class DetailRoute
{
    /// <param name="kind">Its type, when the caller has it: the page then loads in its type's shape.</param>
    /// <param name="library">The library it is opened from; null for a list of no one library.</param>
    internal static bool Navigate(Frame frame, SiloClient client, string contentId, string? kind = null, string? library = null) =>
        frame.Navigate(typeof(RustAppPage), RustAppEntry.OfTitle(contentId, client, kind, library: library));

    /// <summary>A series opened on one season, and on one episode of it: the page rests its rail there.</summary>
    internal static bool Navigate(Frame frame, SiloClient client, SeriesDetailEntry entry, string? library = null) =>
        frame.Navigate(typeof(RustAppPage), RustAppEntry.OfTitle(entry.SeriesId, client, "series", entry.SeasonNumber, entry.EpisodeId, library));

    /// <summary>
    /// Opens a title chosen among the similar ones of the page on screen, <paramref name="from"/> (PM-Movie-4): in no library,
    /// as they come from all of them (TvAppNavigation.kt navigateToTvRelatedItemDetail).
    /// </summary>
    internal static void NavigateSimilar(Frame frame, SiloClient client, RustTitleEntry from, string contentId, string? kind)
    {
        var way = from.Choose(contentId, (frame.BackStack.LastOrDefault()?.Parameter as RustAppEntry)?.Title);
        if (way == SimilarTitle.IsBelow)
        {
            frame.GoBack();
            return;
        }
        var opened = frame.Navigate(typeof(RustAppPage), RustAppEntry.OfTitle(contentId, client, kind, isSimilar: true));
        if (opened && way == SimilarTitle.TakesThePlace) frame.BackStack.RemoveAt(frame.BackStack.Count - 1);
    }
}
