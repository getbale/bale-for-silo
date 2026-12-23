using Bale.Core;
using Bale.Core.Detail;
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
internal sealed partial class RustDetailEntry(string contentId, string? kind = null, long? season = null, string? episode = null) : IDisposable
{
    private TitlePage? _page;
    // What the player left, from the navigation until the page is on screen.
    private SeriesPlaybackReturn? _played;
    private string? _started;

    public string ContentId => contentId;

    /// <summary>The page was opened from the similar titles of the page below it.</summary>
    public bool IsSimilar { get; init; }

    /// <summary>What the page shows; null before its title is here.</summary>
    public TitlePageLine? Line => _page?.Line();

    /// <summary>The episode Play plays, or the one the page was opened with.</summary>
    public string? Episode => Line?.Play ?? episode;

    /// <summary>The viewer's picks in "…".</summary>
    public PlaybackSelectionState Picks { get; } = new();

    /// <summary>Counts the picks of a track: what the server says about an earlier one is of no interest any more.</summary>
    public int TrackPicks { get; set; }

    /// <summary>Keeps the details line's values while those of the next episode are still to come.</summary>
    public PlaybackSummaryState Summary { get; } = new();

    /// <summary>What Auto goes by; null until it is known.</summary>
    public AutoTracks? Auto { get; set; }

    /// <summary>
    /// What a title chosen among this page's similar ones does to the back stack: however long a chain of them gets, it adds
    /// one page (behavior-spec PM-Movie-4).
    /// </summary>
    /// <param name="below">The title page that Back returns to, if it is one.</param>
    public SimilarTitle Choose(string similar, RustDetailEntry? below)
    {
        if (!IsSimilar) return SimilarTitle.OpensOnTop;
        var start = below?.Line?.Title.ContentId ?? below?.ContentId;
        return start == similar ? SimilarTitle.IsBelow : SimilarTitle.TakesThePlace;
    }

    /// <summary>The page starts the player with this title.</summary>
    public void Starts(string id) => _started = id;

    /// <summary>
    /// The page is about to be shown. Whichever page comes next takes what the player left, so that a later one doesn't find it.
    /// </summary>
    public void TakeReturn()
    {
        var title = Line?.Title;
        // The server has these now, or something newer picked in the player.
        if (TrackChoiceReturn.Take(title is null ? contentId : PlaybackTrackChoices.OwnerId(title)) is { } saved)
            Picks.ForgetTrackPicks(saved);
        _played = SeriesReturn.Take(title?.ContentId ?? contentId);
    }

    /// <summary>The page is on screen: it opens, or is drawn as it was left.</summary>
    public TitlePage Show(SiloClient client, ITitlePageView view)
    {
        var page = _page ??= new TitlePage(client, contentId, kind, Log.Error, season, episode);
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

/// <summary>What decides the tracks nobody picked: the viewer's settings, and what the console can play.</summary>
internal sealed record AutoTracks(string? AudioLanguage, SubtitleAutoContext? Subtitles, ClientAudioCapabilities Audio);
