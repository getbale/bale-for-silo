using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox.Views;

/// <summary>
/// What the host knows of a title's page in the back stack: what it was opened with, what it shows, and what the player left for
/// it. The page itself keeps the rest (native/bale-app/src/title_page.rs).
/// </summary>
/// <param name="contentId">What the page was opened with: an episode's and a season's page shows their series.</param>
/// <param name="episode">The episode it was opened with.</param>
/// <param name="library">The library the title is opened from; null for a list of no one library.</param>
internal sealed class RustTitleEntry(string contentId, string? episode = null, string? library = null)
{
    public string ContentId => contentId;

    public string? Episode => episode;

    public string? LibraryId => library;

    /// <summary>The page was opened from the similar titles of the page below it.</summary>
    public bool IsSimilar { get; init; }

    /// <summary>The title that the page has drawn; null before it is here.</summary>
    public string? ShownId { get; set; }

    /// <summary>Where a series' page goes on. The page looks whether it is about its own series.</summary>
    public SeriesPlaybackReturn? Played { get; private set; }

    /// <summary>The choices of tracks that the player saved: the page's own picks of them are over, if they are of its title.</summary>
    public PlayerTrackChoiceReturn? SavedTracks { get; private set; }

    /// <summary>
    /// What a title chosen among this page's similar ones does to the back stack: however long a chain of them gets, it adds
    /// one page (behavior-spec PM-Movie-4).
    /// </summary>
    /// <param name="below">The title page that Back returns to, if it is one.</param>
    public SimilarTitle Choose(string similar, RustTitleEntry? below)
    {
        if (!IsSimilar) return SimilarTitle.OpensOnTop;
        var start = below?.ShownId ?? below?.ContentId;
        return start == similar ? SimilarTitle.IsBelow : SimilarTitle.TakesThePlace;
    }

    /// <summary>
    /// The page is about to be shown. Whichever title's page comes next takes what the player left, so that a later one doesn't
    /// find it.
    /// </summary>
    public void TakeReturn()
    {
        Played = SeriesReturn.Take();
        SavedTracks = TrackChoiceReturn.Take() ?? SavedTracks;
    }

    /// <summary>The page is on screen and has what the player left.</summary>
    public void GaveReturn()
    {
        Played = null;
        SavedTracks = null;
    }
}

/// <summary>Where the page of a title chosen among a page's similar ones goes.</summary>
internal enum SimilarTitle
{
    OpensOnTop,
    TakesThePlace,
    /// <summary>The chain started with it: its page is the one Back returns to.</summary>
    IsBelow,
}
