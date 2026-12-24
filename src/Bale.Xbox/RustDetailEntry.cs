using Bale.Core;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// A title's page in the back stack. <c>RustDetailPage</c> is only its view, built anew on every visit: what the page shows and
/// what the viewer picked stay here, so that Back finds them as they were left. <c>PageFrame</c> ends it.
/// </summary>
/// <param name="contentId">What the page was opened with: an episode's and a season's page shows their series.</param>
/// <param name="kind">Its type, when what opened the page knows it.</param>
/// <param name="season">The season a series opens on; null for the one of its play target.</param>
/// <param name="episode">The episode of that season.</param>
/// <param name="library">The library the title is opened from; null for a list of no one library.</param>
internal sealed partial class RustDetailEntry(string contentId, string? kind = null, long? season = null, string? episode = null,
    string? library = null) : IDisposable
{
    private TitlePage? _page;
    // What the player left, from the navigation until the page is on screen.
    private SeriesPlaybackReturn? _played;
    private string? _started;

    public string ContentId => contentId;

    /// <summary>Its seasons and its series open in it too.</summary>
    public string? LibraryId => library;

    /// <summary>The page was opened from the similar titles of the page below it.</summary>
    public bool IsSimilar { get; init; }

    /// <summary>Null until the page is shown for the first time.</summary>
    public TitlePage? Page => _page;

    /// <summary>What the page is about; null before its title is here.</summary>
    public TitlePageIds? Ids => _page?.Ids();

    /// <summary>The episode Play plays, or the one the page was opened with.</summary>
    public string? Episode => Ids?.Play ?? episode;

    /// <summary>
    /// What a title chosen among this page's similar ones does to the back stack: however long a chain of them gets, it adds
    /// one page (behavior-spec PM-Movie-4).
    /// </summary>
    /// <param name="below">The title page that Back returns to, if it is one.</param>
    public SimilarTitle Choose(string similar, RustDetailEntry? below)
    {
        if (!IsSimilar) return SimilarTitle.OpensOnTop;
        var start = below?.Ids?.Title ?? below?.ContentId;
        return start == similar ? SimilarTitle.IsBelow : SimilarTitle.TakesThePlace;
    }

    /// <summary>The page starts the player with this title.</summary>
    public void Starts(string id) => _started = id;

    /// <summary>
    /// The page is about to be shown. Whichever page comes next takes what the player left, so that a later one doesn't find it.
    /// </summary>
    public void TakeReturn()
    {
        var ids = Ids;
        // The server has these now, or something newer picked in the player: the page's own picks of them are over.
        if (TrackChoiceReturn.Take(ids?.Owner ?? contentId) is { } saved)
            _page?.Tell(new TitlePageEvent.Saved(saved.Audio, saved.Subtitle));
        _played = SeriesReturn.Take(ids?.Title ?? contentId);
    }

    /// <summary>The page is on screen: it opens, or is drawn as it was left.</summary>
    public TitlePage Show(SiloClient client, ITitlePageView view)
    {
        var page = _page ??= new TitlePage(client, contentId, kind, Log.Error, season, episode, library);
        var (played, started) = (_played, _started);
        (_played, _started) = (null, null);
        page.Attach(view, changed: started is not null, played, started);
        return page;
    }

    public void Dispose() => _page?.Dispose();
}

/// <summary>Where the page of a title chosen among a page's similar ones goes.</summary>
internal enum SimilarTitle
{
    OpensOnTop,
    TakesThePlace,
    /// <summary>The chain started with it: its page is the one Back returns to.</summary>
    IsBelow,
}
